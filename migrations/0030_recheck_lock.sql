-- A fix to M5, task 9 (found 5 December 2026 while drafting task 10): a recheck locks each value it rechecks.
--
-- The gate's transactions run at read committed, and a command locks only the balances its handler says it reads;
-- `calculation.recheck` names none. Two rechecks of one value at once (the job's and a person's) could each read what
-- was posted so far before the other committed, each find the same difference, and each post it. Now a recheck takes
-- the value's own row (its first derivation) for update first, and reads what was posted for it after the lock: the
-- second waits for the first, then finds no difference.

create function control.lock_value(first jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
begin
  perform 1 from control.derivation x where x.business_id = b and x.id = (first #>> '{}')::uuid for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no value %s', first #>> '{}'));
  end if;
  -- a new statement: it sees what a recheck that held the lock before this one committed
  return pg_catalog.jsonb_build_object('posted', (
    select coalesce(pg_catalog.jsonb_agg(a.value order by a.created_event_id), '[]'::jsonb) from control.derivation a
     where a.business_id = b and (a.id = (first #>> '{}')::uuid or a.adjusts_id = (first #>> '{}')::uuid)));
end;
$$;

grant execute on function control.lock_value(jsonb) to ledger_app;
