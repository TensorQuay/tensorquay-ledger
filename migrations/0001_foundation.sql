-- 0001: the two roles, the schemas, the business and its actors.
--
-- Applied as ledger_owner, which owns everything. The role of the service, ledger_app, may read, and later may
-- execute the kernel functions. It may not insert, update or delete in any table, and owns nothing.

do $$
begin
  if current_user <> 'ledger_owner' then
    raise exception 'migrations are applied as ledger_owner, not as %', current_user;
  end if;
  if not exists (select from pg_roles where rolname = 'ledger_app') then
    raise exception 'the role ledger_app does not exist: create it before the first migration';
  end if;
end $$;

-- Nothing here depends on the privileges of the database itself: they are not copied when a database is made
-- from a template, and may not come back from a restore. What protects the record is in the schemas.

-- A function is open to everyone unless this is said first. From here on, each function is granted by name.
alter default privileges for role ledger_owner revoke execute on functions from public;

create schema foundation;
create schema kernel;
grant usage on schema foundation, kernel to ledger_app;
alter default privileges for role ledger_owner in schema foundation grant select on tables to ledger_app;
alter default privileges for role ledger_owner in schema kernel grant select on tables to ledger_app;

-- The business of a session. It is set for one transaction by the service and read here; no function takes the
-- business as an argument, so that a caller cannot name another one.
create function foundation.current_business() returns uuid
language plpgsql stable
-- A fixed search path, with the schema of temporary tables named last, so that nothing a session makes can stand
-- in for a table or a function of ours. Every function of Ledger is written this way.
set search_path = pg_catalog, pg_temp
as $$
declare
  value text := current_setting('ledger.business_id', true);
begin
  if value is null or value = '' then
    raise exception 'no business is set for this session' using errcode = 'LG001';
  end if;
  return value::uuid;
end $$;

create table foundation.business (
  id          uuid primary key default uuidv7(),
  name        text not null check (length(btrim(name)) > 0),
  time_zone   text not null check (length(time_zone) > 0),
  created_at  timestamptz not null default clock_timestamp()
);

create table foundation.actor (
  business_id uuid not null references foundation.business (id),
  id          uuid not null default uuidv7(),
  code        text not null check (code ~ '^[a-z][a-z0-9-]{0,62}$'),
  kind        text not null check (kind in ('person', 'agent', 'job')),
  created_at  timestamptz not null default clock_timestamp(),
  primary key (business_id, id),
  unique (business_id, code)
);
