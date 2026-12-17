-- M7, task 4b: a pack upgraded (design m7-shared-services.md, "Task 4 in detail", upgrade). A higher version of an
-- installed pack begins as Upgrading; its steps add what is new and set again what changed; pack.finish ends it
-- Installed. This migration replaces two of the installer's functions:
--   - pack.begin: an installed pack begins again at a higher version;
--   - what a step made: an object set again by a later version is the pack's under that version.

-- pack.begin: as 0039's, with the upgrade.
create or replace function control.begin_pack(r jsonb) returns jsonb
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
  begins text := 'installing';
begin
  if code is null or r ->> 'kind' is null or version is null or digest is null then
    perform kernel.invalid('a pack begins with its code, kind, version and digest');
  end if;
  if digest !~ '^[0-9a-f]{128}$' then
    perform kernel.invalid(pg_catalog.format('pack %s: its digest is SHA-512, 128 hexadecimal digits', code));
  end if;
  if version !~ '^[0-9]{1,9}\.[0-9]{1,9}$' then
    perform kernel.invalid(pg_catalog.format('pack %s: a version is major.minor, such as 1.0', code));
  end if;
  select * into held from control.pack p where p.business_id = b and p.code = code for update;
  begin
    if not found then
      insert into control.pack (business_id, code, kind, version, state, manifest_digest, requires, begun_event_id)
      values (b, code, r ->> 'kind', version, 'installing', pg_catalog.decode(digest, 'hex'),
              coalesce(r -> 'requires', '[]'::jsonb), ev);
    elsif held.state = 'removed' then
      perform kernel.invalid(pg_catalog.format('pack %s was removed: a removed pack is not installed again', code));
    elsif held.state = 'installed' and held.kind = r ->> 'kind'
          and (pg_catalog.split_part(version, '.', 1)::integer, pg_catalog.split_part(version, '.', 2)::integer)
            > (pg_catalog.split_part(held.version, '.', 1)::integer, pg_catalog.split_part(held.version, '.', 2)::integer) then
      -- a higher version of an installed pack: the upgrade begins
      begins := 'upgrading';
      update control.pack p
         set version = version, state = 'upgrading', manifest_digest = pg_catalog.decode(digest, 'hex'),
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
  return pg_catalog.jsonb_build_object('kind', 'pack', 'code', code, 'version', version, 'state', begins);
end;
$$;

-- An object a pack's step made. As 0037's, but an object the pack already made, set again by a later version (a rule
-- with a new condition), is the pack's under that version and by that event.
create or replace function control.pack_made(r jsonb) returns jsonb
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
    values (b, held.code, r ->> 'kind', r ->> 'code', held.version, ev)
    on conflict (business_id, pack_code, object_kind, object_code)
      do update set made_by_version = excluded.made_by_version, event_id = excluded.event_id, retired_event_id = null;
  exception when check_violation or not_null_violation then
    perform kernel.invalid(pg_catalog.format('pack %s: the %s %s cannot be recorded as its own',
      held.code, coalesce(r ->> 'kind', '(no kind)'), coalesce(r ->> 'code', '(no code)')));
  end;
  return '{}'::jsonb;
end;
$$;
