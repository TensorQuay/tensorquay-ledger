-- M4, task 6: requests expire, and permissions may only propose (design: docs/design/m4-gate-tql.md, sections 7.2,
-- 7.4 and 11; GAT-013, ACC-015).
--
-- A request past its time is closed as expired by the job worker's command approval.expire (key expire:<request>),
-- and is never decided after its time, even before the job's round: the trigger refuses it as the gate does.
-- A permission may only propose: a command allowed only by such permissions is held as a request (rule propose-only)
-- for a person who may run it. The approvers of a request count only permissions that run.

alter table control.permission add column propose boolean not null default false;

-- the gate refuses a decision past the request's time; the table refuses it too, whatever calls it
create or replace function control.pending_command_moves() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if old.status <> 'pending' then
    perform kernel.refuse('approval.not-pending', pg_catalog.jsonb_build_object('request', old.number, 'status', old.status),
      pg_catalog.format('the request %s is already %s', old.number, old.status));
  end if;
  if new.status <> 'expired' and old.expires_at <= pg_catalog.clock_timestamp() then
    perform kernel.refuse('approval.not-pending', pg_catalog.jsonb_build_object('request', old.number, 'status', 'expired'),
      pg_catalog.format('the request %s is past its time: it expires', old.number));
  end if;
  if new.number <> old.number or new.command <> old.command or new.inputs <> old.inputs or new.proposed_by <> old.proposed_by then
    perform kernel.invalid('a request keeps what it asks');
  end if;
  return new;
end;
$$;

-- approval.expire {request}: the job closes a pending request past its time
create function control.expire_request(e jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  asked record;
begin
  select p.* into asked from control.pending_command p
   where p.business_id = b and p.number = e ->> 'request'
     for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no request %s', e ->> 'request'));
  end if;
  if asked.status <> 'pending' then
    perform kernel.refuse('approval.not-pending', pg_catalog.jsonb_build_object('request', asked.number, 'status', asked.status),
      pg_catalog.format('the request %s is already %s', asked.number, asked.status));
  end if;
  if asked.expires_at > pg_catalog.clock_timestamp() then
    perform kernel.refuse('approval.not-due', pg_catalog.jsonb_build_object('request', asked.number),
      pg_catalog.format('the request %s waits until its time', asked.number));
  end if;
  update control.pending_command p
     set status = 'expired', decided_by = (select a.id from foundation.actor a where a.business_id = b and a.code = 'job'),
         decided_event_id = ev, decided_at = pg_catalog.clock_timestamp(), reason = 'expired'
   where p.business_id = b and p.id = asked.id;
  return pg_catalog.jsonb_build_object('request', asked.number, 'status', 'expired');
end;
$$;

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
  -- a permission that only proposes (M4, task 6): true or false
  if p -> 'propose' is not null and pg_catalog.jsonb_typeof(p -> 'propose') <> 'boolean' then
    perform kernel.invalid(pg_catalog.format('permission %s: propose is true or false', p ->> 'resource'));
  end if;
  if coalesce((p ->> 'remove')::boolean, false) then
    delete from control.permission x where x.business_id = b and x.role_code = the_role.code and x.resource = p ->> 'resource';
  else
    begin
      insert into control.permission (business_id, role_code, resource, scope_kind, limits, allowed_inputs, propose,
                                      created_event_id)
      values (b, the_role.code, p ->> 'resource', coalesce(p ->> 'scope', 'all'), p -> 'limits', p -> 'allowed_inputs',
              coalesce((p ->> 'propose')::boolean, false), ev)
      on conflict (business_id, role_code, resource) do update
        set scope_kind = excluded.scope_kind, limits = excluded.limits, allowed_inputs = excluded.allowed_inputs,
            propose = excluded.propose, created_event_id = excluded.created_event_id;
    exception when check_violation then
      perform kernel.invalid(pg_catalog.format(
        'permission %s: a resource is command:<name>, read:<name>, group:<name> or group:*; a scope is all, unit, location or own',
        p ->> 'resource'));
    end;
  end if;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_build_object('kind', 'permission', 'role', the_role.code, 'resource', p ->> 'resource',
    'propose', coalesce((p ->> 'propose')::boolean, false));
end;
$$;

create or replace function control.approvers(a jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(distinct who.code order by who.code), '[]'::jsonb)
    from foundation.actor who
   where who.business_id = foundation.current_business() and who.kind = 'person' and who.status = 'active'
     and who.code not in (coalesce(a ->> 'proposer', ''), coalesce(a ->> 'person', ''))
     and not exists (
       select 1 from pg_catalog.jsonb_array_elements_text(coalesce(a -> 'units', '[]'::jsonb)) unit
        where not exists (
          select 1 from control.role_grant g
            join control.permission p on p.business_id = g.business_id and p.role_code = g.role_code
           where g.business_id = who.business_id and g.actor_id = who.id and g.revoked_at is null
             and (g.valid_from is null or g.valid_from <= pg_catalog.clock_timestamp())
             and (g.valid_to is null or g.valid_to > pg_catalog.clock_timestamp())
             and p.resource in ('group:*', 'group:approval', 'command:approval.approve')
             and not p.propose
             and (p.scope_kind in ('all', 'own') or exists (
                   select 1 from control.role_grant_unit gu
                     join foundation.org_unit gun on gun.business_id = gu.business_id and gun.id = gu.org_unit_id
                     join foundation.org_unit u on u.business_id = gun.business_id and u.id::text = unit
                    where gu.business_id = g.business_id and gu.grant_id = g.id and starts_with(u.path, gun.path)))))
$$;

create or replace function control.ship_roles(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.role (business_id, code, name, for_kind, origin) values
    (b, 'owner', 'Owner', 'person', 'core'),
    (b, 'manager', 'Manager', 'person', 'core'),
    (b, 'staff', 'Staff', 'person', 'core'),
    (b, 'accountant', 'Accountant', 'person', 'core'),
    (b, 'assistant-agent', 'Assistant agent', 'agent', 'core'),
    (b, 'back-office-agent', 'Back-office agent', 'agent', 'core'),
    (b, 'job', 'The job worker', 'job', 'core');
  insert into control.permission (business_id, role_code, resource, scope_kind, allowed_inputs) values
    (b, 'owner', 'group:*', 'all', null),
    (b, 'manager', 'group:master-data', 'unit', null),
    (b, 'manager', 'group:master-data-read', 'unit', null),
    (b, 'manager', 'group:journal', 'unit', null),
    (b, 'manager', 'group:journal-read', 'unit', null),
    (b, 'manager', 'group:self', 'all', null),
    -- deciding held commands (M4, task 5): the manager where its grants reach, within its own limits; the owner
    -- through group:*; agents never
    (b, 'manager', 'group:approval', 'unit', null),
    (b, 'staff', 'group:master-data-read', 'unit', null),
    (b, 'staff', 'command:party.add', 'unit', '{"roles": ["customer"]}'),
    (b, 'staff', 'group:self', 'all', null),
    (b, 'accountant', 'group:master-data-read', 'all', null),
    (b, 'accountant', 'group:journal-read', 'all', null),
    (b, 'accountant', 'group:audit', 'all', null),
    (b, 'accountant', 'group:self', 'all', null),
    (b, 'assistant-agent', 'group:master-data-read', 'unit', null),
    (b, 'assistant-agent', 'command:party.add', 'unit', '{"roles": ["customer"]}'),
    (b, 'assistant-agent', 'group:self', 'all', null),
    (b, 'back-office-agent', 'group:master-data', 'unit', null),
    (b, 'back-office-agent', 'group:master-data-read', 'unit', null),
    (b, 'back-office-agent', 'group:journal', 'unit', null),
    (b, 'back-office-agent', 'group:journal-read', 'unit', null),
    (b, 'back-office-agent', 'group:self', 'all', null),
    (b, 'job', 'command:hold.void', 'all', null),
    -- closing requests past their time (M4, task 6)
    (b, 'job', 'command:approval.expire', 'all', null),
    -- field classes (M3, task 7): who sees a personal field or a cost; the owner holds every class through group:*
    (b, 'manager', 'class:personal', 'all', null),
    (b, 'manager', 'class:cost', 'all', null),
    (b, 'staff', 'class:personal', 'all', null),
    (b, 'accountant', 'class:cost', 'all', null),
    (b, 'assistant-agent', 'class:personal', 'all', null),
    (b, 'back-office-agent', 'class:personal', 'all', null),
    (b, 'back-office-agent', 'class:cost', 'all', null);
$$;

insert into control.permission (business_id, role_code, resource, scope_kind)
select r.business_id, 'job', 'command:approval.expire', 'all' from control.role r where r.code = 'job' and r.origin = 'core'
on conflict do nothing;

-- the requests past their time, for the job's round: numbers only
create function control.due_requests() returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(p.number order by p.expires_at, p.number), '[]'::jsonb)
    from control.pending_command p
   where p.business_id = foundation.current_business() and p.status = 'pending'
     and p.expires_at <= pg_catalog.clock_timestamp()
$$;

revoke all on function control.due_requests() from public;
grant execute on function control.due_requests() to ledger_app;
revoke all on function control.expire_request(jsonb) from public;
grant execute on function control.expire_request(jsonb) to ledger_app;
