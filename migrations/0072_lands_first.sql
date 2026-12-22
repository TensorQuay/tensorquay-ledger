-- Where a command lands is asked before it runs, and a task is found only by its people (milestone M8, after 0071): a
-- command that names a location could be refused with what the location holds before anyone asked whether the actor may
-- go there. The gate now asks first where the inputs alone say the command lands, and asks again after it, as before.

-- The unit an entry lands in, from what it names: the unit given; else the lowest unit over every location among its
-- accounts; else the root. Nothing when the unit or an account does not exist: the command itself says so. The gate
-- asks it before an entry is written and kernel.unit_for_entry while one is, so the two cannot disagree.
create function kernel.entry_lands(unit text, accounts text[]) returns uuid
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with named as (
    select a.id, u.path
      from pg_catalog.unnest($2) n(code)
      left join kernel.account a on a.business_id = foundation.current_business()
                                and pg_catalog.upper(a.code) = pg_catalog.upper(n.code)
      left join foundation.org_unit u on u.business_id = a.business_id and u.id = a.org_unit_id
  )
  select u.id from foundation.org_unit u
   where u.business_id = foundation.current_business()
     and not exists (select 1 from named n where n.id is null)
     and case when $1 is not null then u.code = pg_catalog.upper($1)
              when exists (select 1 from named n where n.path is not null)
                then not exists (select 1 from named n where not pg_catalog.starts_with(n.path, u.path))
              else u.parent_id is null end
   order by pg_catalog.length(u.path) desc
   limit 1
$$;
revoke all on function kernel.entry_lands(text, text[]) from public;
grant execute on function kernel.entry_lands(text, text[]) to ledger_app;

-- 0011's, its choice of the unit made by kernel.entry_lands.
create or replace function kernel.unit_for_entry(entry jsonb) returns uuid
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  chosen record;
  loc record;
  line jsonb;
  n integer := 0;
begin
  select u.id, u.code, u.path into chosen from foundation.org_unit u
   where u.business_id = b
     and u.id = kernel.entry_lands(entry ->> 'unit', (select pg_catalog.array_agg(distinct l.account_code)
                                                       from pg_temp.entry_lines_m2 l));
  if not found then
    perform kernel.invalid(pg_catalog.format('the unit %s does not exist', entry ->> 'unit'));
  end if;

  for loc in
    select distinct a.code, lu.code as unit_code, lu.path, lu.status
      from pg_temp.entry_lines_m2 l
      join kernel.account a on a.business_id = b and a.id = l.account_id
      join foundation.org_unit lu on lu.business_id = b and lu.id = a.org_unit_id
  loop
    if not pg_catalog.starts_with(loc.path, chosen.path) then
      perform kernel.invalid(pg_catalog.format('the location %s is in %s, which is not in the unit %s',
        loc.code, loc.unit_code, chosen.code));
    end if;
    if loc.status = 'closed' then
      perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', loc.unit_code, 'account', loc.code),
        pg_catalog.format('the unit %s is closed: its location %s takes no new document', loc.unit_code, loc.code));
    end if;
  end loop;

  for line in select * from pg_catalog.jsonb_array_elements(entry -> 'lines') loop
    n := n + 1;
    if line ->> 'unit' is not null and pg_catalog.upper(line ->> 'unit') <> chosen.code then
      perform kernel.invalid(pg_catalog.format('line %s: a line is in its document''s unit, %s, not in %s',
        n, chosen.code, line ->> 'unit'));
    end if;
  end loop;
  return chosen.id;
end;
$$;

-- Whether a task is in reach: the locations it names are in units the session sees, and so is the event that caused it
-- (a refused follow-up's). The locations: the one it is about (a reorder's, a balance's that does not reconcile) and
-- those among the inputs of the follow-up refused. A document it names is in reach too, and so is the posting of the
-- calculation it asks to look at again. One that names none of these belongs to the whole business: a customer's
-- contact, the chain of history.
create function control.task_in_reach(t control.task) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select not exists (
           select 1 from kernel.account a
            where a.business_id = t.business_id and a.org_unit_id is not null
              and pg_catalog.upper(a.code) in (
                    pg_catalog.upper(t.subject ->> 'location'), pg_catalog.upper(t.subject ->> 'account'),
                    pg_catalog.upper(t.subject -> 'inputs' ->> 'location'),
                    pg_catalog.upper(t.subject -> 'inputs' ->> 'from'), pg_catalog.upper(t.subject -> 'inputs' ->> 'to'))
              and not coalesce(foundation.sees_unit(a.org_unit_id), false))
     and (t.subject ->> 'cause_event' is null
          or coalesce(kernel.event_in_reach((t.subject ->> 'cause_event')::uuid), false))
     and not exists (select 1 from kernel.document d
                      where d.business_id = t.business_id and d.number = t.subject ->> 'document' and not kernel.in_reach(d))
     and not exists (select 1 from control.derivation x
                      where x.business_id = t.business_id and x.id::text = t.subject ->> 'derivation'
                        and not coalesce(kernel.event_in_reach(x.created_event_id), false))
$$;
revoke all on function control.task_in_reach(control.task) from public;
grant execute on function control.task_in_reach(control.task) to ledger_app;

-- task.close (0029's): the task named, in reach.
create or replace function control.close_task(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  t control.task;
begin
  select x.* into t from control.task x where x.business_id = b and x.id::text = d ->> 'task' for update;
  if not found or not control.task_in_reach(t) then
    perform kernel.invalid(pg_catalog.format('there is no task %s', d ->> 'task'));
  end if;
  if t.status <> 'open' then
    perform kernel.invalid(pg_catalog.format('the task %s is closed already', t.id));
  end if;
  update control.task x set status = 'closed', closed_event_id = ev, note = d ->> 'note'
   where x.business_id = b and x.id = t.id;
  return pg_catalog.jsonb_build_object('task', t.id, 'status', 'closed');
end;
$$;

-- variant.close (0005's): of the locations that still hold the variant, it names one the session sees, or none.
create or replace function kernel.close_variant(sku text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  vid uuid;
  vsku text;
  held record;
begin
  select v.id, v.sku into vid, vsku from kernel.item_variant v
   where v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(sku)
   for update;
  if vid is null then
    perform kernel.invalid(pg_catalog.format('the variant %s does not exist', sku));
  end if;
  select a.code, bal.quantity_posted,
         a.org_unit_id is null or coalesce(foundation.sees_unit(a.org_unit_id), false) as seen into held
    from kernel.balance bal join kernel.account a on a.business_id = bal.business_id and a.id = bal.account_id
   where bal.business_id = b and bal.variant_id = vid and a.kind <> 'boundary' and bal.quantity_posted <> 0
   order by seen desc, a.code limit 1;
  if held.seen is false then
    perform kernel.refuse('variant.close-empty', pg_catalog.jsonb_build_object('sku', vsku),
      pg_catalog.format('%s is still held at a location you do not see', vsku));
  elsif held.seen then
    perform kernel.refuse('variant.close-empty',
      pg_catalog.jsonb_build_object('sku', vsku, 'account', held.code, 'holds', held.quantity_posted::numeric(28, 4)::text),
      pg_catalog.format('%s still holds %s of %s', held.code, held.quantity_posted::numeric(28, 4), vsku));
  end if;
  update kernel.item_variant v set status = 'closed' where v.business_id = b and v.id = vid;
  return pg_catalog.jsonb_build_object('kind', 'variant', 'id', vid, 'sku', vsku, 'status', 'closed');
end;
$$;
