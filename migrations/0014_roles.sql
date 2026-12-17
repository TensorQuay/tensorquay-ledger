-- 0014: roles, permissions and grants (milestone M3, task 4; docs/design/m3-access-structure.md, sections 6.1 and 10).
--
-- A role is a set of permissions; a permission names a command, a group of commands or a read, with a scope and,
-- where it narrows what may be asked, the inputs allowed. A grant gives a role to an actor, at units, between dates.
-- Six starter roles and `job` ship with every business, as data; the built-in owner holds `owner` at the root and the
-- job worker holds `job`. An event names the agent that acted and, in `on_behalf_of`, the person it acted for; the
-- hash chain covers both, and is unchanged for every event without a person. Every change raises the access epoch.
-- Who may see which rows (scope) is task 5; limits are task 6.

create table control.role (
  business_id       uuid not null references foundation.business (id),
  code              text not null check (code ~ '^[a-z][a-z0-9-]{0,30}$'),
  name              text not null check (length(btrim(name)) > 0),
  -- who may hold it: a person, an agent, either, or only the job worker
  for_kind          text not null default 'any' check (for_kind in ('person', 'agent', 'any', 'job')),
  origin            text not null default 'business' check (origin in ('core', 'pack', 'business')),
  created_event_id  uuid,
  primary key (business_id, code),
  check (origin = 'core' or created_event_id is not null)
);

create table control.permission (
  business_id       uuid not null,
  role_code         text not null,
  resource          text not null check (resource ~ '^((command|read):[a-z]+(\.[a-z_]+)+|group:([a-z-]+|\*))$'),
  scope_kind        text not null default 'all' check (scope_kind in ('all', 'unit', 'location', 'own')),
  limits            jsonb,
  allowed_inputs    jsonb check (allowed_inputs is null or pg_catalog.jsonb_typeof(allowed_inputs) = 'object'),
  created_event_id  uuid,
  primary key (business_id, role_code, resource),
  foreign key (business_id, role_code) references control.role (business_id, code)
);

create table control.role_grant (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  actor_id          uuid not null,
  role_code         text not null,
  valid_from        timestamptz,
  valid_to          timestamptz,
  revoked_at        timestamptz,
  created_event_id  uuid,
  primary key (business_id, id),
  foreign key (business_id, actor_id) references foundation.actor (business_id, id),
  foreign key (business_id, role_code) references control.role (business_id, code),
  check (valid_from is null or valid_to is null or valid_from < valid_to)
);

create table control.role_grant_unit (
  business_id  uuid not null,
  grant_id     uuid not null,
  org_unit_id  uuid not null,
  primary key (business_id, grant_id, org_unit_id),
  foreign key (business_id, grant_id) references control.role_grant (business_id, id),
  foreign key (business_id, org_unit_id) references foundation.org_unit (business_id, id)
);

-- The starter roles (design, section 10), as data a business may change, except owner and job.
create function control.ship_roles(b uuid) returns void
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
    (b, 'job', 'command:hold.void', 'all', null);
$$;

create function control.business_ships_roles() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  perform control.ship_roles(new.id);
  return null;
end;
$$;
-- triggers of one table fire in the order of their names: the roles come before the job worker is made, and its grant
-- with it (business_ships_job_actor, M2)
create trigger business_ships_access_roles after insert on foundation.business
  for each row execute function control.business_ships_roles();

-- The built-in actors hold their roles from the start: the owner `owner` at the root, the job worker `job`.
create function control.built_in_grants() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  grant_id uuid := uuidv7();
begin
  if new.code = 'owner' and new.kind = 'person' then
    insert into control.role_grant (business_id, id, actor_id, role_code) values (new.business_id, grant_id, new.id, 'owner');
    insert into control.role_grant_unit (business_id, grant_id, org_unit_id)
    select new.business_id, grant_id, u.id from foundation.org_unit u where u.business_id = new.business_id and u.parent_id is null;
  elsif new.kind = 'job' then
    insert into control.role_grant (business_id, id, actor_id, role_code) values (new.business_id, grant_id, new.id, 'job');
  end if;
  return null;
end;
$$;
create trigger actor_built_in_grants after insert on foundation.actor
  for each row execute function control.built_in_grants();

-- the businesses and built-in actors that exist already
select control.ship_roles(b.id) from foundation.business b;
insert into control.role_grant (business_id, actor_id, role_code)
select a.business_id, a.id, case when a.kind = 'job' then 'job' else 'owner' end
  from foundation.actor a where (a.code = 'owner' and a.kind = 'person') or a.kind = 'job';
insert into control.role_grant_unit (business_id, grant_id, org_unit_id)
select g.business_id, g.id, u.id from control.role_grant g
  join foundation.org_unit u on u.business_id = g.business_id and u.parent_id is null
 where g.role_code = 'owner';

-- The person an agent acted for, in the event and its hash.
alter table kernel.event add column on_behalf_of uuid,
  add foreign key (business_id, on_behalf_of) references foundation.actor (business_id, id);

create or replace function kernel.verify_chain(b uuid) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  e record;
  expected bigint := 0;
  prev bytea;
  h bytea;
  n bigint := 0;
begin
  for e in select * from kernel.event x where x.business_id = b order by x.seq loop
    expected := expected + 1;
    if e.seq <> expected then
      return pg_catalog.jsonb_build_object('ok', false, 'at', expected,
        'problem', pg_catalog.format('event %s is missing: the next one is %s', expected, e.seq));
    end if;
    if e.prev_hash is distinct from prev then
      return pg_catalog.jsonb_build_object('ok', false, 'at', e.seq,
        'problem', pg_catalog.format('event %s does not point to the hash of the event before it', e.seq));
    end if;
    h := pg_catalog.sha256(pg_catalog.convert_to(
           coalesce(pg_catalog.encode(prev, 'hex'), '') || '|' || e.seq || '|' || e.id || '|' || e.command || '|'
           || e.inputs::text || '|' || e.result::text || '|' || e.actor_id || '|' || e.idempotency_key
           || coalesce('|' || e.on_behalf_of, ''), 'UTF8'));
    if h is distinct from e.hash then
      return pg_catalog.jsonb_build_object('ok', false, 'at', e.seq,
        'problem', pg_catalog.format('event %s is not what was recorded: its hash does not match', e.seq));
    end if;
    prev := e.hash;
    n := n + 1;
  end loop;
  return pg_catalog.jsonb_build_object('ok', true, 'events', n, 'latest_hash', pg_catalog.encode(prev, 'hex'));
end;
$$;

create or replace function kernel.append_event(event jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  actor uuid;
  for_whom uuid;
  key text := event ->> 'idempotency_key';
  next_seq bigint;
  prev bytea;
  h bytea;
begin
  if pg_catalog.current_setting('ledger.event_written', true) = 'yes' then
    perform kernel.refuse('event.one-per-transaction', pg_catalog.jsonb_build_object('event_id', ev),
      'a transaction writes one event');
  end if;
  if key is null or event ->> 'command' is null or event ->> 'correlation_id' is null then
    perform kernel.invalid('an event needs a command, an idempotency key and a correlation id');
  end if;
  select a.id into actor from foundation.actor a where a.business_id = b and a.code = event ->> 'actor';
  if not found then
    perform kernel.invalid(pg_catalog.format('the actor %s does not exist', coalesce(event ->> 'actor', '(none)')));
  end if;
  -- the person an agent acted for (M3, task 4)
  if event ->> 'on_behalf_of' is not null then
    select a.id into for_whom from foundation.actor a where a.business_id = b and a.code = event ->> 'on_behalf_of';
    if not found then
      perform kernel.invalid(pg_catalog.format('the actor %s does not exist', event ->> 'on_behalf_of'));
    end if;
  end if;
  if exists (select 1 from kernel.event e where e.business_id = b and e.idempotency_key = key) then
    perform kernel.refuse('event.key-unique', pg_catalog.jsonb_build_object('idempotency_key', key),
      pg_catalog.format('the key %s is already used', key));
  end if;

  -- one writer at a time per business takes the next number, so the numbers have no gaps and the chain no fork
  perform pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended(b::text, 726500118));
  select e.seq, e.hash into next_seq, prev
    from kernel.event e where e.business_id = b order by e.seq desc limit 1;
  next_seq := coalesce(next_seq, 0) + 1;
  h := pg_catalog.sha256(pg_catalog.convert_to(
         coalesce(pg_catalog.encode(prev, 'hex'), '') || '|' || next_seq || '|' || ev || '|' || (event ->> 'command') || '|'
         || coalesce(event -> 'inputs', 'null'::jsonb)::text || '|' || coalesce(event -> 'result', 'null'::jsonb)::text || '|'
         || actor || '|' || key || coalesce('|' || for_whom, ''), 'UTF8'));

  begin
    insert into kernel.event (business_id, seq, id, command, inputs, result, actor_id, reason, source,
                              idempotency_key, correlation_id, prev_hash, hash, inputs_digest, reverses_event_id, on_behalf_of)
    values (b, next_seq, ev, event ->> 'command', coalesce(event -> 'inputs', '{}'::jsonb), coalesce(event -> 'result', '{}'::jsonb),
            actor, event ->> 'reason', event -> 'source', key, event ->> 'correlation_id', prev, h,
            event ->> 'inputs_digest', nullif(pg_catalog.current_setting('ledger.reverses_event_id', true), '')::uuid, for_whom);
  exception when check_violation then
    perform kernel.invalid('the event is not well formed');
  end;
  perform pg_catalog.set_config('ledger.event_written', 'yes', true);
  return pg_catalog.jsonb_build_object('id', ev, 'seq', next_seq, 'hash', pg_catalog.encode(h, 'hex'));
end;
$$;

-- The four doors of access. Built-in roles (owner, job) and the built-in grants cannot be changed.
create function control.add_role(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
begin
  if code is null or r ->> 'name' is null then
    perform kernel.invalid('a role needs a code and a name');
  end if;
  if exists (select 1 from control.role x where x.business_id = b and x.code = code) then
    perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'role', 'code', code),
      pg_catalog.format('the code %s is already used by a role', code));
  end if;
  if coalesce(r ->> 'for_kind', 'any') not in ('person', 'agent', 'any') then
    perform kernel.invalid(pg_catalog.format('role %s: it is for a person, an agent, or any', code));
  end if;
  begin
    insert into control.role (business_id, code, name, for_kind, created_event_id)
    values (b, code, r ->> 'name', coalesce(r ->> 'for_kind', 'any'), ev);
  exception when check_violation then
    perform kernel.invalid(pg_catalog.format('role %s is not well formed: a code is lower-case letters, digits and dashes', code));
  end;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_build_object('kind', 'role', 'code', code);
end;
$$;

create function control.set_permission(p jsonb) returns jsonb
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

create function control.grant_role(g jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  holder record;
  the_role record;
  new_id uuid := uuidv7();
  vfrom timestamptz;
  vto timestamptz;
  word text;
  unit_id uuid;
begin
  select a.* into holder from foundation.actor a where a.business_id = b and a.code = g ->> 'actor';
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no actor %s', g ->> 'actor'));
  end if;
  select x.* into the_role from control.role x where x.business_id = b and x.code = g ->> 'role';
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no role %s', g ->> 'role'));
  end if;
  if the_role.for_kind <> 'any' and the_role.for_kind <> holder.kind then
    perform kernel.invalid(pg_catalog.format('the role %s is for a %s, and %s is a %s',
      the_role.code, the_role.for_kind, holder.code, holder.kind));
  end if;
  begin
    vfrom := (g ->> 'valid_from')::timestamptz;
    vto := (g ->> 'valid_to')::timestamptz;
  exception when others then
    perform kernel.invalid('valid_from and valid_to are times');
  end;
  begin
    insert into control.role_grant (business_id, id, actor_id, role_code, valid_from, valid_to, created_event_id)
    values (b, new_id, holder.id, the_role.code, vfrom, vto, ev);
  exception when check_violation then
    perform kernel.invalid('a grant ends after it begins');
  end;
  for word in select pg_catalog.jsonb_array_elements_text(coalesce(g -> 'units', '[]'::jsonb)) loop
    select u.id into unit_id from foundation.org_unit u where u.business_id = b and u.code = pg_catalog.upper(word);
    if not found then
      perform kernel.invalid(pg_catalog.format('the unit %s does not exist', word));
    end if;
    insert into control.role_grant_unit (business_id, grant_id, org_unit_id) values (b, new_id, unit_id)
    on conflict do nothing;
  end loop;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_build_object('kind', 'grant', 'grant', pg_catalog.replace(new_id::text, '-', ''),
    'actor', holder.code, 'role', the_role.code);
end;
$$;

create function control.revoke_grant(g jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  id uuid;
  found_grant record;
begin
  begin
    id := (g ->> 'grant')::uuid;
  exception when others then
    perform kernel.invalid(pg_catalog.format('%s is not the id of a grant', g ->> 'grant'));
  end;
  select x.*, a.code as actor_code into found_grant from control.role_grant x
    join foundation.actor a on a.business_id = x.business_id and a.id = x.actor_id
   where x.business_id = b and x.id = id for update of x;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no grant %s', g ->> 'grant'));
  end if;
  -- without these nobody could put things right, and holds would never expire
  if (found_grant.actor_code = 'owner' and found_grant.role_code = 'owner') or found_grant.role_code = 'job' then
    perform kernel.refuse('grant.built-in', pg_catalog.jsonb_build_object('grant', g ->> 'grant'),
      pg_catalog.format('the grant of %s to %s is built in: it is never revoked', found_grant.role_code, found_grant.actor_code));
  end if;
  update control.role_grant x set revoked_at = pg_catalog.clock_timestamp()
   where x.business_id = b and x.id = id and x.revoked_at is null;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_build_object('kind', 'grant', 'grant', g ->> 'grant', 'status', 'revoked');
end;
$$;

grant execute on function control.add_role(jsonb) to ledger_app;
grant execute on function control.set_permission(jsonb) to ledger_app;
grant execute on function control.grant_role(jsonb) to ledger_app;
grant execute on function control.revoke_grant(jsonb) to ledger_app;
