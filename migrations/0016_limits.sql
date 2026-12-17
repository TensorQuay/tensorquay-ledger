-- 0016: limits (milestone M3, task 6; docs/design/m3-access-structure.md, sections 5.2 and 6.1).
--
-- A permission may carry limits: the most one command may move (amount_minor with its currency, or quantity) and how
-- many commands of that permission an actor may commit in the business's day (per_day). The gate counts from the
-- committed events, under a lock per actor and permission, so the same history gives the same answer and two commands
-- at once cannot both be the last one allowed. Here, permission.set learns which limits there are (set_permission of
-- 0014, with the check of its limits).

create or replace function control.set_permission(p jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  the_role record;
begin
  select x.* into the_role from control.role x where x.business_id = b and x.code = p ->> 'role' for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no role %s', p ->> 'role'));
  end if;
  if the_role.code in ('owner', 'job') then
    perform kernel.refuse('role.built-in', pg_catalog.jsonb_build_object('role', the_role.code),
      pg_catalog.format('the role %s is built in: its permissions do not change', the_role.code));
  end if;
  -- a limit names only what the gate counts: the most one command may move (amount_minor with its currency, or quantity)
  -- and how many commands a day (per_day); each a number, written as text by tql (M3, task 6)
  if p -> 'limits' is not null then
    if pg_catalog.jsonb_typeof(p -> 'limits') <> 'object'
       or exists (select 1 from pg_catalog.jsonb_object_keys(p -> 'limits') k
                   where k not in ('amount_minor', 'currency', 'quantity', 'per_day'))
       or coalesce(p -> 'limits' ->> 'amount_minor', '0') !~ '^[0-9]{1,15}$'
       or coalesce(p -> 'limits' ->> 'per_day', '0') !~ '^[0-9]{1,9}$'
       or coalesce(p -> 'limits' ->> 'quantity', '0') !~ '^[0-9]{1,18}(\.[0-9]{1,4})?$'
       or coalesce(p -> 'limits' ->> 'currency', 'SGD') !~ '^[A-Z]{3}$'
       or ((p -> 'limits' ? 'amount_minor') <> (p -> 'limits' ? 'currency')) then
      perform kernel.invalid(pg_catalog.format(
        'permission %s: a limit is amount_minor with its currency, quantity, or per_day, each a whole or decimal number',
        p ->> 'resource'));
    end if;
  end if;
  if coalesce((p ->> 'remove')::boolean, false) then
    delete from control.permission x where x.business_id = b and x.role_code = the_role.code and x.resource = p ->> 'resource';
  else
    begin
      insert into control.permission (business_id, role_code, resource, scope_kind, limits, allowed_inputs, created_event_id)
      values (b, the_role.code, p ->> 'resource', coalesce(p ->> 'scope', 'all'), p -> 'limits', p -> 'allowed_inputs', ev)
      on conflict (business_id, role_code, resource) do update
        set scope_kind = excluded.scope_kind, limits = excluded.limits, allowed_inputs = excluded.allowed_inputs,
            created_event_id = excluded.created_event_id;
    exception when check_violation then
      perform kernel.invalid(pg_catalog.format(
        'permission %s: a resource is command:<name>, read:<name>, group:<name> or group:*; a scope is all, unit, location or own',
        p ->> 'resource'));
    end;
  end if;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_build_object('kind', 'permission', 'role', the_role.code, 'resource', p ->> 'resource');
end;
$$;
