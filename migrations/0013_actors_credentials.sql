-- 0013: actors and credentials (milestone M3, task 3; docs/design/m3-access-structure.md).
--
-- An actor is a person, an agent working for one person, or the built-in job. A person or an agent signs in with a
-- credential: a random secret of 256 bits, of which the database keeps only the SHA-256, which the service role
-- cannot read. A credential is checked by one function, which says who it belongs to or nothing at all. Failed
-- sign-ins are written to the access log, in the new ring 1C (`control`). Every change to an actor or a credential
-- raises the access epoch.

alter table foundation.actor
  add column display_name      text,
  add column principal_id      uuid,
  add column status            text not null default 'active' check (status in ('active', 'disabled')),
  add column created_event_id  uuid,
  add foreign key (business_id, principal_id) references foundation.actor (business_id, id),
  -- an agent works for one person, and only an agent works for someone
  add constraint actor_agent_works_for_one check ((kind = 'agent') = (principal_id is not null));

create table foundation.credential (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  actor_id          uuid not null,
  secret_digest     bytea not null check (pg_catalog.length(secret_digest) = 32),
  label             text,
  expires_at        timestamptz,
  revoked_at        timestamptz,
  created_event_id  uuid,
  created_at        timestamptz not null default clock_timestamp(),
  primary key (business_id, id),
  foreign key (business_id, actor_id) references foundation.actor (business_id, id)
);
-- the service role reads everything of a credential but what its secret became
revoke select on foundation.credential from ledger_app;
grant select (business_id, id, actor_id, label, expires_at, revoked_at, created_event_id, created_at)
  on foundation.credential to ledger_app;

-- Who a credential belongs to, or nothing: unknown, wrong secret, revoked, expired, a disabled actor, or an agent whose
-- person is disabled. The service role sends the secret it was given; the comparison happens here.
create function foundation.verify_credential(credential uuid, secret text)
returns table (actor text, kind text, on_behalf_of text)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select a.code, a.kind, p.code
    from foundation.credential c
    join foundation.actor a on a.business_id = c.business_id and a.id = c.actor_id
    left join foundation.actor p on p.business_id = a.business_id and p.id = a.principal_id
   where c.business_id = foundation.current_business() and c.id = credential
     and c.secret_digest = sha256(convert_to(secret, 'UTF8'))
     and c.revoked_at is null and (c.expires_at is null or c.expires_at > clock_timestamp())
     and a.status = 'active' and a.kind in ('person', 'agent')
     and (a.principal_id is null or p.status = 'active')
$$;

-- Ring 1C: control. It points down to the kernel and the foundation, and nothing points up to it.
create schema control;
grant usage on schema control to ledger_app;
alter default privileges for role ledger_owner in schema control grant select on tables to ledger_app;

create table control.access_log (
  business_id    uuid not null references foundation.business (id),
  seq            bigint generated always as identity,
  actor_id       uuid,
  what           text not null check (what in ('sign-in-failed', 'read-personal')),
  subject        text,
  field_classes  text,
  at             timestamptz not null default clock_timestamp(),
  primary key (business_id, seq),
  foreign key (business_id, actor_id) references foundation.actor (business_id, id)
);
create trigger access_log_unchangeable before update or delete or truncate on control.access_log
  for each statement execute function kernel.refuse_change();

create function control.log_access(what text, subject text) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$ insert into control.access_log (business_id, what, subject) values (foundation.current_business(), what, subject) $$;

create function kernel.add_actor(a jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := a ->> 'code';
  actor_kind text := a ->> 'kind';
  person record;
  person_id uuid;
begin
  if code is null or actor_kind is null then
    perform kernel.invalid('an actor needs a code and a kind');
  end if;
  if actor_kind not in ('person', 'agent') then
    perform kernel.invalid(pg_catalog.format('actor %s: an actor added is a person or an agent', code));
  end if;
  if actor_kind = 'agent' then
    select x.id, x.kind, x.status into person from foundation.actor x where x.business_id = b and x.code = a ->> 'for';
    if not found or person.kind <> 'person' or person.status <> 'active' then
      perform kernel.invalid(pg_catalog.format('actor %s: an agent works for one active person, and %s is not one',
        code, coalesce(a ->> 'for', '(none)')));
    end if;
    person_id := person.id;
  elsif a ->> 'for' is not null then
    perform kernel.invalid(pg_catalog.format('actor %s: only an agent works for someone', code));
  end if;
  if exists (select 1 from foundation.actor x where x.business_id = b and x.code = code) then
    perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'actor', 'code', code),
      pg_catalog.format('the code %s is already used by an actor', code));
  end if;
  begin
    insert into foundation.actor (business_id, code, kind, display_name, principal_id, created_event_id)
    values (b, code, actor_kind, a ->> 'display_name', person_id, ev);
  exception when check_violation then
    perform kernel.invalid(pg_catalog.format('actor %s is not well formed: a code is lower-case letters, digits and dashes', code));
  end;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('kind', 'actor', 'code', code, 'actor_kind', actor_kind,
    'for', a ->> 'for'));
end;
$$;

create function kernel.disable_actor(a jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  found_actor record;
begin
  select x.* into found_actor from foundation.actor x where x.business_id = b and x.code = a ->> 'actor' for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no actor %s', a ->> 'actor'));
  end if;
  -- the owner and the job worker are built in: without them nobody could put things right, and holds would not expire
  if found_actor.code = 'owner' or found_actor.kind = 'job' then
    perform kernel.refuse('actor.built-in', pg_catalog.jsonb_build_object('actor', found_actor.code),
      pg_catalog.format('%s is built in: it is never disabled', found_actor.code));
  end if;
  update foundation.actor x set status = 'disabled' where x.business_id = b and x.id = found_actor.id;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_build_object('kind', 'actor', 'code', found_actor.code, 'status', 'disabled');
end;
$$;

create function kernel.issue_credential(c jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  holder record;
  expires timestamptz;
  new_id uuid;
begin
  select x.id, x.code, x.kind, x.status into holder from foundation.actor x where x.business_id = b and x.code = c ->> 'actor';
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no actor %s', c ->> 'actor'));
  end if;
  if holder.kind not in ('person', 'agent') or holder.status <> 'active' then
    perform kernel.invalid(pg_catalog.format('%s cannot sign in: only an active person or agent holds a credential', holder.code));
  end if;
  if coalesce(c ->> 'secret', '') !~ '^[0-9a-f]{64}$' then
    perform kernel.invalid('a credential is made from a secret of 64 hexadecimal digits');
  end if;
  begin
    expires := (c ->> 'expires_at')::timestamptz;
  exception when others then
    perform kernel.invalid(pg_catalog.format('%s is not a time', c ->> 'expires_at'));
  end;
  insert into foundation.credential (business_id, actor_id, secret_digest, label, expires_at, created_event_id)
  values (b, holder.id, pg_catalog.sha256(pg_catalog.convert_to(c ->> 'secret', 'UTF8')), c ->> 'label', expires, ev)
  returning id into new_id;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('kind', 'credential',
    'credential_id', pg_catalog.replace(new_id::text, '-', ''), 'actor', holder.code, 'expires_at', expires));
end;
$$;

create function kernel.revoke_credential(c jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  id uuid;
begin
  begin
    id := (c ->> 'credential')::uuid;
  exception when others then
    perform kernel.invalid(pg_catalog.format('%s is not the id of a credential', c ->> 'credential'));
  end;
  if not exists (select 1 from foundation.credential x where x.business_id = b and x.id = id) then
    perform kernel.invalid(pg_catalog.format('there is no credential %s', c ->> 'credential'));
  end if;
  update foundation.credential x set revoked_at = pg_catalog.clock_timestamp()
   where x.business_id = b and x.id = id and x.revoked_at is null;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_build_object('kind', 'credential', 'credential_id', pg_catalog.replace(id::text, '-', ''),
    'status', 'revoked');
end;
$$;

grant execute on function foundation.verify_credential(uuid, text) to ledger_app;
grant execute on function control.log_access(text, text) to ledger_app;
grant execute on function kernel.add_actor(jsonb) to ledger_app;
grant execute on function kernel.disable_actor(jsonb) to ledger_app;
grant execute on function kernel.issue_credential(jsonb) to ledger_app;
grant execute on function kernel.revoke_credential(jsonb) to ledger_app;
