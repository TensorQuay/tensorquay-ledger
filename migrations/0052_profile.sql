-- M7, task 7a: the company profile (design m7-shared-services.md, "Task 7 in detail").
--
-- control.profile_of(): the business's own set-up, section by section, each object as the command that makes it
-- takes it. What the core made (the root, the core's roles, measures and permissions) and what a pack made
-- (control.pack_object, in every section: a role a pack adds is the business's by its origin) is left out; so is
-- every person, party, item and entry.
--
-- Objects that change only by being made again (a role, a permission's latest, an account, a dimension, a measure's
-- or a saved report's latest version, a rate table and its open rows, a calculation's latest version, a live rule)
-- are given as the inputs of the event that made them. Objects that change in place (a unit renamed or moved, a
-- dimension value renamed, a field renamed or changed) are given as they are now. Closed, retired and replaced objects
-- are left out. Each section in the order its objects can be made again: a unit after the unit it is under.
--
-- A definer function: the set-up is the whole business's, whatever the caller's reach; who may read it is the read's
-- group, asked by the gate first.
-- A list as a profile writes it: an empty list is no list (a command takes "at least one" or nothing).
create function control.profile_list(x jsonb) returns jsonb
language sql
immutable
set search_path = pg_catalog, pg_temp
as $$
  select case when x is null or pg_catalog.jsonb_typeof(x) <> 'array' or pg_catalog.jsonb_array_length(x) = 0
              then null else x end
$$;

create function control.profile_of() returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  sections jsonb := '{}'::jsonb;
  part jsonb;
begin
  -- units, as they are now, each after the unit it is under (the root, under nothing, is the core's)
  select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('code', u.code, 'name', u.name, 'kind', u.kind,
                                                            'under', p.code)
                              order by pg_catalog.length(u.path), u.code)
    into part
    from foundation.org_unit u
    join foundation.org_unit p on p.business_id = u.business_id and p.id = u.parent_id
   where u.business_id = b and u.status = 'open'
     and not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                        and m.object_kind = 'unit' and m.object_code = u.code);
  sections := sections || pg_catalog.jsonb_build_object('units', part);

  -- dimensions, as made
  select pg_catalog.jsonb_agg(e.inputs order by e.seq) into part
    from foundation.dimension d
    join kernel.event e on e.business_id = d.business_id and e.id = d.created_event_id
   where d.business_id = b and d.status = 'active'
     and not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                        and m.object_kind = 'dimension' and m.object_code = d.code);
  sections := sections || pg_catalog.jsonb_build_object('dimensions', part);

  -- the values of the dimensions, as they are now
  select pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
           'dimension', v.dimension_code, 'code', v.code, 'name', v.name, 'under', v.parent_code,
           'valid_from', v.valid_from, 'valid_to', v.valid_to)) order by e.seq) into part
    from foundation.dimension_value v
    join kernel.event e on e.business_id = v.business_id and e.id = v.created_event_id
   where v.business_id = b and v.status = 'open'
     and not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                        and m.object_kind = 'dimension_value' and m.object_code = v.dimension_code || '/' || v.code);
  sections := sections || pg_catalog.jsonb_build_object('dimension_values', part);

  -- the business's own roles, as made (the core's were made by no event: the join leaves them out; a pack's, by its
  -- record of what it made)
  select pg_catalog.jsonb_agg(e.inputs order by e.seq) into part
    from control.role r
    join kernel.event e on e.business_id = r.business_id and e.id = r.created_event_id
   where r.business_id = b
     and not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                        and m.object_kind = 'role' and m.object_code = r.code);
  sections := sections || pg_catalog.jsonb_build_object('roles', part);

  -- permissions the business set, as they are now (set again, a permission is changed in place)
  select pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
           'role', p.role_code, 'resource', p.resource, 'scope', p.scope_kind, 'allowed_inputs', p.allowed_inputs,
           'limits', p.limits, 'propose', case when p.propose then true end)) order by e.seq) into part
    from control.permission p
    join kernel.event e on e.business_id = p.business_id and e.id = p.created_event_id
   where p.business_id = b
     and not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                        and m.object_kind = 'permission' and m.object_code = p.role_code || '/' || p.resource);
  sections := sections || pg_catalog.jsonb_build_object('permissions', part);

  -- accounts, as made
  select pg_catalog.jsonb_agg(e.inputs order by e.seq) into part
    from kernel.account a
    join kernel.event e on e.business_id = a.business_id and e.id = a.created_event_id
   where a.business_id = b
     and not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                        and m.object_kind = 'account' and m.object_code = a.code);
  sections := sections || pg_catalog.jsonb_build_object('accounts', part);

  -- the business's own fields, as they are now
  select pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
           'record_type', f.record_type, 'name', f.name, 'data_type', f.data_type, 'scale', f.scale,
           'currency', f.currency, 'required', case when f.required then true end, 'default', f.default_value,
           'allowed_values', control.profile_list(pg_catalog.to_jsonb(f.allowed_values)), 'field_class', f.field_class,
           'editable_by', control.profile_list(pg_catalog.to_jsonb(f.editable_by)), 'time_kind', f.time_kind))
           order by e.seq) into part
    from foundation.field_def f
    join kernel.event e on e.business_id = f.business_id and e.id = f.created_event_id
   where f.business_id = b and f.origin = 'business' and f.status = 'active'
     and not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                        and m.object_kind = 'field' and m.object_code = f.record_type || '.' || f.name);
  sections := sections || pg_catalog.jsonb_build_object('fields', part);

  -- the business's own measures, their versions in force, as made
  select pg_catalog.jsonb_agg(e.inputs order by e.seq) into part
    from control.report_measure x
    join kernel.event e on e.business_id = x.business_id and e.id = x.created_event_id
   where x.business_id = b and x.origin = 'business' and x.retired_event_id is null
     and not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                        and m.object_kind = 'measure' and m.object_code = x.code);
  sections := sections || pg_catalog.jsonb_build_object('measures', part);

  -- the business's own saved reports, their versions in force, as saved
  select pg_catalog.jsonb_agg(e.inputs order by e.seq) into part
    from control.saved_report s
    join kernel.event e on e.business_id = s.business_id and e.id = s.created_event_id
   where s.business_id = b and s.origin = 'business' and s.retired_event_id is null
     and not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                        and m.object_kind = 'report' and m.object_code = s.code);
  sections := sections || pg_catalog.jsonb_build_object('reports', part);

  -- rate tables and their open rows, as made
  select pg_catalog.jsonb_agg(e.inputs order by e.seq) into part
    from control.rate_table t
    join kernel.event e on e.business_id = t.business_id and e.id = t.created_event_id
   where t.business_id = b
     and not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                        and m.object_kind = 'rate_table' and m.object_code = t.code);
  sections := sections || pg_catalog.jsonb_build_object('rate_tables', part);
  select pg_catalog.jsonb_agg(e.inputs order by e.seq) into part
    from control.rate_row r
    join kernel.event e on e.business_id = r.business_id and e.id = r.created_event_id
   where r.business_id = b and r.closed_event_id is null
     and not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                        and m.object_kind = 'rate_table' and m.object_code = r.table_code);
  sections := sections || pg_catalog.jsonb_build_object('rate_rows', part);

  -- calculations, their versions in force, as made
  select pg_catalog.jsonb_agg(e.inputs order by e.seq) into part
    from control.calculation c
    join kernel.event e on e.business_id = c.business_id and e.id = c.created_event_id
   where c.business_id = b and c.valid_to is null
     and not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                        and m.object_kind = 'calculation' and m.object_code = c.code);
  sections := sections || pg_catalog.jsonb_build_object('calculations', part);

  -- the business's own rules in force, as set
  select pg_catalog.jsonb_agg(e.inputs order by e.seq) into part
    from control.rule r
    join kernel.event e on e.business_id = r.business_id and e.id = r.created_event_id
   where r.business_id = b and r.layer = 'business' and r.retired_event_id is null
     and not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                        and m.object_kind = 'rule' and m.object_code = r.code);
  sections := sections || pg_catalog.jsonb_build_object('rules', part);

  -- the packs installed: what the profile requires
  select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('pack', k.code, 'version', k.version) order by k.code)
    into part
    from control.pack k where k.business_id = b and k.state = 'installed';
  sections := sections || pg_catalog.jsonb_build_object('requires', part);

  -- an empty section is no section
  return (select coalesce(pg_catalog.jsonb_object_agg(s.key, s.value), '{}'::jsonb)
            from pg_catalog.jsonb_each(sections) s where pg_catalog.jsonb_typeof(s.value) = 'array');
end;
$$;

grant execute on function control.profile_of() to ledger_app;

-- profile.apply: the record of a profile applied, after its steps (each its own command and event, by the person, run
-- by ledger-services). It keeps the profile's name and digest, not the profile.
create function control.applied_profile(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  if coalesce(r ->> 'digest', '') !~ '^[0-9a-f]{128}$' then
    perform kernel.invalid('digest: the SHA-512 of the profile, 128 hex digits: profiles are applied through ledgerd');
  end if;
  return pg_catalog.jsonb_build_object('name', r ->> 'name', 'digest', r ->> 'digest');
end;
$$;

grant execute on function control.applied_profile(jsonb) to ledger_app;
