-- M7, task 2: packs and their installer (design m7-shared-services.md, section 3 and "Task 2 in detail"; decision 0012).
-- A pack is installed by ledgerd, signed in as the schema's owner, through the gate, as the built-in actor `installer`.
-- This migration:
--   - ships the actor `installer` for every business, as `job` is shipped: a kind of its own, with no credential;
--   - keeps the packs and what each made: control.pack, control.pack_object;
--   - gives the installer's commands their functions. None is granted to the service's role.

-- The actor: a new kind. Credentials stay for people and agents; the business cannot add one (actor.add takes those).
alter table foundation.actor drop constraint actor_kind_check;
alter table foundation.actor add constraint actor_kind_check check (kind in ('person', 'agent', 'job', 'installer'));

create function control.ship_installer_actor() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into foundation.actor (business_id, code, kind) values (new.id, 'installer', 'installer') on conflict do nothing;
  return new;
end;
$$;
create trigger business_ships_installer_actor after insert on foundation.business
  for each row execute function control.ship_installer_actor();
insert into foundation.actor (business_id, code, kind) select id, 'installer', 'installer' from foundation.business
  on conflict do nothing;

-- A pack of a business: one row for a code, whatever its version. Its state is its install's (design, section 3.5).
create table control.pack (
  business_id        uuid not null references foundation.business (id),
  code               text not null check (code ~ '^[a-z][a-z0-9-]{0,63}$'),
  kind               text not null check (kind in ('domain', 'country', 'trade')),
  version            text not null check (version ~ '^[0-9]{1,9}\.[0-9]{1,9}$'),
  state              text not null check (state in ('installing', 'installed', 'upgrading', 'removing', 'removed')),
  -- the SHA-512 of the manifest's bytes (decision 0009: a digest names its algorithm)
  manifest_digest    bytea not null check (octet_length(manifest_digest) = 64),
  hash_alg           text not null default 'sha512' check (hash_alg = 'sha512'),
  requires           jsonb not null default '[]'::jsonb check (jsonb_typeof(requires) = 'array'),
  begun_event_id     uuid not null,
  finished_event_id  uuid,
  primary key (business_id, code)
);

-- What a pack made, whatever table the object lives in: an upgrade and a removal read it.
create table control.pack_object (
  business_id        uuid not null,
  pack_code          text not null,
  object_kind        text not null check (object_kind <> ''),
  object_code        text not null check (object_code <> ''),
  made_by_version    text not null,
  event_id           uuid not null,
  retired_event_id   uuid,
  primary key (business_id, pack_code, object_kind, object_code),
  foreign key (business_id, pack_code) references control.pack (business_id, code)
);

-- pack.begin: the pack's row, Installing. {code, kind, version, digest (hexadecimal), requires?}
create function control.begin_pack(r jsonb) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  version text := r ->> 'version';
  digest text := r ->> 'digest';
  held control.pack;
begin
  if code is null or r ->> 'kind' is null or version is null or digest is null then
    perform kernel.invalid('a pack begins with its code, kind, version and digest');
  end if;
  if digest !~ '^[0-9a-f]{128}$' then
    perform kernel.invalid(pg_catalog.format('pack %s: its digest is SHA-512, 128 hexadecimal digits', code));
  end if;
  select * into held from control.pack p where p.business_id = b and p.code = code for update;
  begin
    if not found then
      insert into control.pack (business_id, code, kind, version, state, manifest_digest, requires, begun_event_id)
      values (b, code, r ->> 'kind', version, 'installing', pg_catalog.decode(digest, 'hex'),
              coalesce(r -> 'requires', '[]'::jsonb), ev);
    elsif held.state = 'removed' then
      update control.pack p
         set kind = r ->> 'kind', version = version, state = 'installing', manifest_digest = pg_catalog.decode(digest, 'hex'),
             requires = coalesce(r -> 'requires', '[]'::jsonb), begun_event_id = ev, finished_event_id = null
       where p.business_id = b and p.code = code;
    else
      perform kernel.invalid(pg_catalog.format('pack %s is %s at version %s', code, held.state, held.version));
    end if;
  exception when check_violation then
    perform kernel.invalid(pg_catalog.format(
      'pack %s is not well formed: a code is lower-case letters, digits and hyphens; a kind is domain, country or trade; a version is major.minor',
      code));
  end;
  return pg_catalog.jsonb_build_object('kind', 'pack', 'code', code, 'version', version, 'state', 'installing');
end;
$$;

-- pack.finish: every step is done. {code}
create function control.finish_pack(r jsonb) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  held control.pack;
begin
  select * into held from control.pack p where p.business_id = b and p.code = code for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no pack %s', coalesce(code, '(none)')));
  end if;
  if held.state not in ('installing', 'upgrading') then
    perform kernel.invalid(pg_catalog.format('pack %s is %s: only an install under way is finished', code, held.state));
  end if;
  update control.pack p set state = 'installed', finished_event_id = ev where p.business_id = b and p.code = code;
  return pg_catalog.jsonb_build_object('kind', 'pack', 'code', code, 'version', held.version, 'state', 'installed');
end;
$$;

-- An object a pack's step made, recorded by the gate in the step's own transaction. {pack, version, kind, code}
create function control.pack_made(r jsonb) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  held control.pack;
begin
  select * into held from control.pack p where p.business_id = b and p.code = r ->> 'pack';
  if not found or held.state not in ('installing', 'upgrading') or held.version <> r ->> 'version' then
    perform kernel.invalid(pg_catalog.format(
      'pack %s %s is not being installed: an object is a pack''s only while its install is under way',
      coalesce(r ->> 'pack', '(none)'), coalesce(r ->> 'version', '')));
  end if;
  begin
    insert into control.pack_object (business_id, pack_code, object_kind, object_code, made_by_version, event_id)
    values (b, held.code, r ->> 'kind', r ->> 'code', held.version, ev);
  exception when unique_violation or check_violation or not_null_violation then
    perform kernel.invalid(pg_catalog.format('pack %s: the %s %s cannot be recorded as its own',
      held.code, coalesce(r ->> 'kind', '(no kind)'), coalesce(r ->> 'code', '(no code)')));
  end;
  return '{}'::jsonb;
end;
$$;

-- rule.install: a rule in a pack's layer. The business's own layer is rule.set's.
create function control.install_pack_rule(r jsonb) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if coalesce(r ->> 'layer', '') not in ('module', 'country', 'trade') then
    perform kernel.invalid(pg_catalog.format(
      'rule %s: a pack''s rule is of the module, country or trade layer', coalesce(r ->> 'code', '(none)')));
  end if;
  return control.set_expression_rule(r, r ->> 'layer');
end;
$$;

revoke all on function control.begin_pack(jsonb) from public;
revoke all on function control.finish_pack(jsonb) from public;
revoke all on function control.pack_made(jsonb) from public;
revoke all on function control.install_pack_rule(jsonb) from public;
