-- A follow-up's chain (milestone M8, after 0072). A rule whose follow-up is a command the rule itself matches asked for the
-- next one at every round of the job, for ever: with journal.post it posted money every fifteen seconds. A follow-up now
-- carries the rules that led to it, and no rule is asked twice in one chain.

-- The codes of the rules that led to this follow-up, its own last. Empty on a row of before: its own rule alone.
alter table control.follow_up add column chain text[] not null default '{}';

-- The chain that the command now running belongs to: the gate names the follow-up it runs in ledger.follow_up. Empty for
-- every command that is no follow-up's.
create function control.follow_up_chain() returns text[]
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce((select case when f.chain = '{}' then array[f.rule_code] else f.chain end
                     from control.follow_up f
                    where f.business_id = foundation.current_business()
                      and f.key = pg_catalog.current_setting('ledger.follow_up', true)), '{}')
$$;
revoke all on function control.follow_up_chain() from public;

-- 0027's: a rule already in the chain is not asked again.
create or replace function control.add_follow_up(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  follow jsonb;
  filled jsonb := '{}'::jsonb;
  name text;
  written jsonb;
  key text;
  so_far text[] := control.follow_up_chain();
begin
  select x.follow_up into follow from control.rule x
   where x.business_id = b and x.code = d ->> 'rule' and x.retired_event_id is null and x.effect = 'follow-up';
  if follow is null then
    perform kernel.invalid(pg_catalog.format('there is no live follow-up rule %s', d ->> 'rule'));
  end if;
  if d ->> 'rule' = any (so_far) then
    return pg_catalog.jsonb_build_object('skipped', true);
  end if;
  for name, written in select * from pg_catalog.jsonb_each(follow -> 'inputs') loop
    if pg_catalog.jsonb_typeof(written) = 'string' and (written #>> '{}') ~ '^\{[a-z_]+\}$' then
      if d -> 'inputs' ? pg_catalog.btrim(written #>> '{}', '{}') then
        filled := filled || pg_catalog.jsonb_build_object(name, d -> 'inputs' -> pg_catalog.btrim(written #>> '{}', '{}'));
      end if;
    else
      filled := filled || pg_catalog.jsonb_build_object(name, written);
    end if;
  end loop;
  key := 'follow:' || ev || ':' || (d ->> 'rule');
  insert into control.follow_up (business_id, rule_code, cause_event_id, command, inputs, key, chain)
  values (b, d ->> 'rule', ev, follow ->> 'command', filled, key, so_far || (d ->> 'rule'));
  return pg_catalog.jsonb_build_object('follow_up', key, 'command', follow ->> 'command');
end;
$$;

-- 0029's: a recheck is always due, as a derived value must be right; it hands the chain on, so that a rule cannot come
-- back through it.
create or replace function control.add_recheck(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.follow_up (business_id, rule_code, cause_event_id, command, inputs, key, chain)
  values (b, 'calculation.recheck', kernel.current_event_id(), 'calculation.recheck',
          pg_catalog.jsonb_build_object('cause', kernel.current_event_id()), 'recheck:' || kernel.current_event_id(),
          control.follow_up_chain() || 'calculation.recheck'::text)
  on conflict (business_id, key) do nothing
$$;

-- 0027's: to close a refused follow-up belongs to its chain too: a rule on every command would else begin again here.
create or replace function control.close_follow_up(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  f control.follow_up;
  task_id uuid;
begin
  select x.* into f from control.follow_up x
   where x.business_id = b and x.id::text = d ->> 'follow_up' for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no follow-up %s', d ->> 'follow_up'));
  end if;
  if f.status <> 'waiting' then
    perform kernel.invalid(pg_catalog.format('the follow-up %s is %s already', f.id, f.status));
  end if;
  perform pg_catalog.set_config('ledger.follow_up', f.key, true);
  update control.follow_up x set status = 'refused', refused_event_id = ev, reason = d ->> 'why'
   where x.business_id = b and x.id = f.id;
  insert into control.task (business_id, kind, subject, sentence, created_event_id)
  values (b, 'follow-up',
          pg_catalog.jsonb_build_object('follow_up', f.id, 'rule', f.rule_code, 'command', f.command,
                                        'inputs', f.inputs, 'cause_event', f.cause_event_id),
          pg_catalog.format('The follow-up of rule %s, %s, was refused: %s. A person decides what to do.',
                            f.rule_code, f.command, coalesce(d ->> 'why', 'no reason given')),
          ev)
  returning id into task_id;
  return pg_catalog.jsonb_build_object('follow_up', f.id, 'status', 'refused', 'task', task_id);
end;
$$;

-- A follow-up that a rule holds waits with its request: held, then done or refused as the request ends. It was closed as
-- refused when it was held, and what was approved after belonged to no chain.
alter table control.follow_up drop constraint follow_up_status_check;
alter table control.follow_up add constraint follow_up_status_check
  check (status in ('waiting', 'held', 'done', 'refused'));

create function control.follow_up_held(key text) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  update control.follow_up f set status = 'held'
   where f.business_id = foundation.current_business() and f.key = $1 and f.status = 'waiting'
$$;
revoke all on function control.follow_up_held(text) from public;
grant execute on function control.follow_up_held(text) to ledger_app;

-- The held follow-up whose command a request is: the request was asked under the follow-up's own key. Nothing for any
-- other request.
create function control.follow_up_of_request(number text) returns text
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select f.key
    from control.pending_command p
    join kernel.event e on e.business_id = p.business_id and e.id = p.request_event_id
    join foundation.actor a on a.business_id = p.business_id and a.id = p.proposed_by and a.kind = 'job'
    join control.follow_up f on f.business_id = p.business_id and f.key = e.idempotency_key
   where p.business_id = foundation.current_business() and p.number = $1 and f.status = 'held'
$$;
revoke all on function control.follow_up_of_request(text) from public;
grant execute on function control.follow_up_of_request(text) to ledger_app;

create function control.request_ends_follow_up() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  if old.status = 'pending' and new.status <> 'pending' then
    update control.follow_up f
       set status = case when new.status = 'committed' then 'done' else 'refused' end,
           done_event_id = case when new.status = 'committed' then new.decided_event_id end,
           refused_event_id = case when new.status <> 'committed' then new.decided_event_id end,
           reason = case when new.status <> 'committed' then coalesce(new.reason, 'its request ' || new.status) end
      from kernel.event e
     where e.business_id = new.business_id and e.id = new.request_event_id
       and f.business_id = new.business_id and f.key = e.idempotency_key and f.status = 'held';
  end if;
  return null;
end;
$$;
revoke all on function control.request_ends_follow_up() from public;
create trigger request_ends_follow_up after update on control.pending_command
  for each row execute function control.request_ends_follow_up();
