-- M6, task 2: the nightly jobs (design m6-foundation-exit.md, sections 6.2 and 6.3, "Task 2 in detail"; decision
-- 0010). Every balance is reconciled with the entry lines it summarises, and a difference becomes a task for a
-- person; the chain is verified and the verification recorded by an event. Both are the job's commands only.

alter table control.job_run drop constraint job_run_kind_check;
alter table control.job_run add constraint job_run_kind_check
  check (kind in ('expire', 'follow-up', 'reconcile', 'verify'));
alter table control.task drop constraint task_kind_check;
alter table control.task add constraint task_kind_check check (kind in ('follow-up', 'flag', 'reconcile', 'chain'));

-- An amount of money or a quantity, as a person reads it.
create function kernel.figure_words(currency text, amount numeric, quantity numeric) returns text
language sql
immutable
set search_path = pg_catalog, pg_temp
as $$
  select case when currency is not null
              then pg_catalog.to_char(coalesce(amount, 0)::numeric / 100, 'FM999999999999990.00')
              else pg_catalog.to_char(coalesce(quantity, 0), 'FM999999999999990.####') end
$$;

-- Every balance against its lines: the posted figures against the lines of every posted entry, and the pending-out
-- figures against the outgoing lines of every open hold. A key on one side only differs too. Read-only; the caller
-- runs it at REPEATABLE READ, so the balances and the lines are seen at one moment.
create function kernel.reconcile(b uuid) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with posted as (
    select l.account_id, l.variant_id, l.currency, l.party_id,
           pg_catalog.sum(l.quantity) as q, pg_catalog.sum(l.amount_minor) as m
      from kernel.entry_line l
      join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
     where l.business_id = b and e.phase = 'posted'
     group by 1, 2, 3, 4),
  pending as (
    select l.account_id, l.variant_id, l.currency, l.party_id,
           pg_catalog.sum(case when l.quantity < 0 then -l.quantity end) as q,
           pg_catalog.sum(case when l.amount_minor < 0 then -l.amount_minor end) as m
      from kernel.entry_line l
      join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
     where l.business_id = b and e.phase = 'pending'
       and not exists (select 1 from kernel.entry r where r.business_id = e.business_id and r.resolves_entry_id = e.id)
     group by 1, 2, 3, 4),
  keys as (
    select k.account_id, k.variant_id, k.currency, k.party_id from kernel.balance k where k.business_id = b
    union select p.account_id, p.variant_id, p.currency, p.party_id from posted p
    union select h.account_id, h.variant_id, h.currency, h.party_id from pending h),
  compared as (
    select x.*, k.quantity_posted, k.amount_posted_minor, k.quantity_pending_out, k.amount_pending_out_minor,
           p.q as posted_q, p.m as posted_m, h.q as pending_q, h.m as pending_m
      from keys x
      left join kernel.balance k on k.business_id = b and k.account_id = x.account_id
           and k.variant_id is not distinct from x.variant_id and k.currency is not distinct from x.currency
           and k.party_id is not distinct from x.party_id
      left join posted p on p.account_id = x.account_id and p.variant_id is not distinct from x.variant_id
           and p.currency is not distinct from x.currency and p.party_id is not distinct from x.party_id
      left join pending h on h.account_id = x.account_id and h.variant_id is not distinct from x.variant_id
           and h.currency is not distinct from x.currency and h.party_id is not distinct from x.party_id),
  differences as (
    select c.*, 'posted' as figure,
           case when c.currency is not null then pg_catalog.to_jsonb(coalesce(c.amount_posted_minor, 0)::text)
                else pg_catalog.to_jsonb(coalesce(c.quantity_posted, 0)::text) end as said,
           case when c.currency is not null then pg_catalog.to_jsonb(coalesce(c.posted_m, 0)::text)
                else pg_catalog.to_jsonb(coalesce(c.posted_q, 0)::text) end as summed,
           kernel.figure_words(c.currency, c.amount_posted_minor, c.quantity_posted) as said_words,
           kernel.figure_words(c.currency, c.posted_m, c.posted_q) as summed_words
      from compared c
     where coalesce(c.quantity_posted, 0) <> coalesce(c.posted_q, 0)
        or coalesce(c.amount_posted_minor, 0) <> coalesce(c.posted_m, 0)
    union all
    select c.*, 'pending_out',
           case when c.currency is not null then pg_catalog.to_jsonb(coalesce(c.amount_pending_out_minor, 0)::text)
                else pg_catalog.to_jsonb(coalesce(c.quantity_pending_out, 0)::text) end,
           case when c.currency is not null then pg_catalog.to_jsonb(coalesce(c.pending_m, 0)::text)
                else pg_catalog.to_jsonb(coalesce(c.pending_q, 0)::text) end,
           kernel.figure_words(c.currency, c.amount_pending_out_minor, c.quantity_pending_out),
           kernel.figure_words(c.currency, c.pending_m, c.pending_q)
      from compared c
     where coalesce(c.quantity_pending_out, 0) <> coalesce(c.pending_q, 0)
        or coalesce(c.amount_pending_out_minor, 0) <> coalesce(c.pending_m, 0))
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
           'account', a.code, 'sku', v.sku, 'currency', d.currency, 'party', p.code, 'figure', d.figure,
           'balance', d.said, 'lines', d.summed, 'balance_words', d.said_words, 'lines_words', d.summed_words))
           order by a.code, v.sku, d.currency, p.code, d.figure), '[]'::jsonb)
    from differences d
    join kernel.account a on a.business_id = b and a.id = d.account_id
    left join kernel.item_variant v on v.business_id = b and v.id = d.variant_id
    left join kernel.party p on p.business_id = b and p.id = d.party_id
$$;

-- `reconcile.report`: one task for each difference not already open (by its account, item or currency, party and
-- figure). The job never corrects a balance: a difference means a write went round the kernel.
create function control.report_differences(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  x jsonb;
  who jsonb;
  opened integer := 0;
  found integer := 0;
begin
  for x in select * from pg_catalog.jsonb_array_elements(coalesce(d -> 'differences', '[]'::jsonb)) loop
    found := found + 1;
    who := pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('account', x -> 'account', 'sku', x -> 'sku',
             'currency', x -> 'currency', 'party', x -> 'party', 'figure', x -> 'figure'));
    if not exists (select 1 from control.task t where t.business_id = b and t.kind = 'reconcile'
                      and t.status = 'open' and t.subject @> who) then
      insert into control.task (business_id, kind, subject, sentence, created_event_id)
      values (b, 'reconcile', x - 'balance_words' - 'lines_words',
              pg_catalog.format('The %s balance of %s in %s%s says %s, but its entries add up to %s. A person finds out why.',
                                replace(x ->> 'figure', '_', '-'), x ->> 'account',
                                coalesce(x ->> 'sku', x ->> 'currency'),
                                coalesce(' for ' || (x ->> 'party'), ''),
                                x ->> 'balance_words', x ->> 'lines_words'),
              ev);
      opened := opened + 1;
    end if;
  end loop;
  return pg_catalog.jsonb_build_object('differences', found, 'opened', opened);
end;
$$;

-- `audit.checkpoint`: what the nightly verification found, recorded by its event; a break opens a task.
create function control.record_checkpoint(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  task_id uuid;
begin
  if (d ->> 'ok')::boolean then
    return d;
  end if;
  insert into control.task (business_id, kind, subject, sentence, created_event_id)
  values (b, 'chain', pg_catalog.jsonb_build_object('at', d -> 'at', 'problem', d -> 'problem'),
          pg_catalog.format('The chain of history breaks: %s. A person finds out why.', d ->> 'problem'),
          kernel.current_event_id())
  returning id into task_id;
  return d || pg_catalog.jsonb_build_object('task', task_id);
end;
$$;

-- Whether a nightly kind is due at `now`: from today's `at_local` in the business's time zone until four hours after
-- it, with no run of the kind done since then. A service down for a while at night catches up; one started in the day
-- does not run last night's work (it would write a checkpoint into whatever it serves first).
create function control.nightly_due(kind text, at_local time, now timestamptz) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with zone as (select f.time_zone as tz from foundation.business f where f.id = foundation.current_business()),
  due as (select ((((now at time zone z.tz)::date) + at_local) at time zone z.tz) as at from zone z)
  select now >= due.at and now < due.at + interval '4 hours'
     and not exists (select 1 from control.job_run r
                      where r.business_id = foundation.current_business() and r.kind = nightly_due.kind
                        and r.status = 'done' and r.finished_at >= due.at)
    from due
$$;

-- The job may write the report and the checkpoint: now, for every business, and for a new one.
create function control.ship_nightly_rights(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.permission (business_id, role_code, resource, scope_kind)
  select b, 'job', r, 'all'
    from pg_catalog.unnest(array['command:reconcile.report', 'command:audit.checkpoint']) r
   where exists (select 1 from control.role x where x.business_id = b and x.code = 'job')
$$;

create function control.business_gets_nightly_rights() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  perform control.ship_nightly_rights(new.id);
  return null;
end;
$$;
-- after business_ships_job_rights (triggers of one event fire in the order of their names)
create trigger business_ships_nightly_rights after insert on foundation.business
  for each row execute function control.business_gets_nightly_rights();
select control.ship_nightly_rights(f.id) from foundation.business f;

grant execute on function kernel.reconcile(uuid) to ledger_app;
grant execute on function control.report_differences(jsonb) to ledger_app;
grant execute on function control.record_checkpoint(jsonb) to ledger_app;
grant execute on function control.nightly_due(text, time, timestamptz) to ledger_app;
