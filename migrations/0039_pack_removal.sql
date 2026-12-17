-- M7, task 4: a pack removed (design m7-shared-services.md, "Task 4 in detail"). Its objects are retired by the commands
-- the gate already has; a kind that has none yet is kept as it is, and released from the pack by an event that says
-- so. This migration:
--   - the installer's functions for pack.retire, pack.release and rule.uninstall, and the end of a removal in
--     pack.finish. None is granted to the service's role;
--   - a removed pack does not begin again;
--   - whether something uses an object a pack made, for pack.list (the service reads it).

-- pack.retire: the pack is Removing, from Installed, or from Installing (an install taken back). {code}
create function control.retire_pack(r jsonb) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := r ->> 'code';
  held control.pack;
begin
  select * into held from control.pack p where p.business_id = b and p.code = code for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no pack %s', coalesce(code, '(none)')));
  end if;
  if held.state not in ('installed', 'installing') then
    perform kernel.invalid(pg_catalog.format('pack %s is %s: a pack installed, or being installed, is removed', code, held.state));
  end if;
  update control.pack p set state = 'removing' where p.business_id = b and p.code = code;
  return pg_catalog.jsonb_build_object('kind', 'pack', 'code', code, 'version', held.version, 'state', 'removing');
end;
$$;

-- pack.finish: every step is done. An install or an upgrade ends Installed; a removal ends Removed. As 0037's, with
-- the removal.
create or replace function control.finish_pack(r jsonb) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  held control.pack;
  ends text;
begin
  select * into held from control.pack p where p.business_id = b and p.code = code for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no pack %s', coalesce(code, '(none)')));
  end if;
  if held.state not in ('installing', 'upgrading', 'removing') then
    perform kernel.invalid(pg_catalog.format('pack %s is %s: only an install under way is finished', code, held.state));
  end if;
  ends := case when held.state = 'removing' then 'removed' else 'installed' end;
  update control.pack p set state = ends, finished_event_id = ev where p.business_id = b and p.code = code;
  return pg_catalog.jsonb_build_object('kind', 'pack', 'code', code, 'version', held.version, 'state', ends);
end;
$$;

-- pack.begin: as 0037's, but a removed pack does not begin again: what it kept and what it retired are still there, and
-- an install would meet them.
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
      perform kernel.invalid(pg_catalog.format('pack %s was removed: a removed pack is not installed again', code));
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

-- An object no longer a pack's, recorded by the gate in the transaction of the step that retired or released it.
-- {pack, kind, code}
create function control.pack_unmade(r jsonb) returns jsonb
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
  if not found or held.state not in ('removing', 'upgrading') then
    perform kernel.invalid(pg_catalog.format(
      'pack %s is not being removed or upgraded: an object leaves a pack only then', coalesce(r ->> 'pack', '(none)')));
  end if;
  update control.pack_object o set retired_event_id = ev
   where o.business_id = b and o.pack_code = held.code and o.object_kind = r ->> 'kind' and o.object_code = r ->> 'code'
     and o.retired_event_id is null;
  if not found then
    perform kernel.invalid(pg_catalog.format('pack %s made no %s %s that is still its own',
      held.code, coalesce(r ->> 'kind', '(no kind)'), coalesce(r ->> 'code', '(no code)')));
  end if;
  return '{}'::jsonb;
end;
$$;

-- pack.release: an object of a kind that has no retiring command is kept as it is, no longer the pack's. The event says
-- so; the gate records it. {code, kind, object}
create function control.release_pack_object(r jsonb) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if r ->> 'code' is null or r ->> 'kind' is null or r ->> 'object' is null then
    perform kernel.invalid('a release names the pack, the kind and the object');
  end if;
  return pg_catalog.jsonb_build_object('kind', r ->> 'kind', 'code', r ->> 'object', 'kept', true);
end;
$$;

-- rule.uninstall: a rule of a pack's layer retired. The gate writes its event. {code}
create function control.uninstall_pack_rule(r jsonb) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  held text;
begin
  select x.layer into held from control.rule x where x.business_id = b and x.code = code and x.retired_event_id is null;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no live rule %s', coalesce(code, '(none)')));
  end if;
  if held = 'business' then
    perform kernel.invalid(pg_catalog.format('rule %s is the business''s own: it retires it with rule.retire', code));
  end if;
  update control.rule x set retired_event_id = ev where x.business_id = b and x.code = code and x.retired_event_id is null;
  return pg_catalog.jsonb_build_object('kind', 'rule', 'code', code, 'layer', held, 'retired', true);
end;
$$;

-- Whether something uses an object a pack made, in words; null when nothing does. A removal is refused while anything
-- does. The service reads it for pack.list.
create function control.pack_object_use(kind text, code text) returns text
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  n bigint;
  f foundation.field_def;
begin
  if kind = 'account' then
    select pg_catalog.count(*) into n from kernel.entry_line l
      join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
     where a.business_id = b and a.code = code;
    return case when n > 0 then pg_catalog.format('it has %s entry line%s', n, case when n = 1 then '' else 's' end) end;
  elsif kind = 'field' then
    f := kernel.field_named(b, pg_catalog.split_part(code, '.', 1), pg_catalog.substr(code, pg_catalog.strpos(code, '.') + 1));
    if f.id is null then
      return null;
    end if;
    select pg_catalog.count(distinct r.record_id) into n from kernel.record_custom r
     where r.business_id = b and r.custom ? f.slot;
    return case when n > 0 then pg_catalog.format('it holds values in %s record%s', n, case when n = 1 then '' else 's' end) end;
  elsif kind = 'role' then
    select pg_catalog.count(*) into n from control.role_grant g
     where g.business_id = b and g.role_code = code and g.revoked_at is null;
    return case when n > 0 then pg_catalog.format('it is granted %s time%s', n, case when n = 1 then '' else 's' end) end;
  elsif kind = 'calculation' then
    select pg_catalog.count(*) into n from control.derivation d where d.business_id = b and d.calculation_code = code;
    return case when n > 0 then pg_catalog.format('it has %s value%s posted', n, case when n = 1 then '' else 's' end) end;
  end if;
  return null;
end;
$$;

revoke all on function control.retire_pack(jsonb) from public;
revoke all on function control.pack_unmade(jsonb) from public;
revoke all on function control.release_pack_object(jsonb) from public;
revoke all on function control.uninstall_pack_rule(jsonb) from public;
revoke all on function control.pack_object_use(text, text) from public;
grant execute on function control.pack_object_use(text, text) to ledger_app;
