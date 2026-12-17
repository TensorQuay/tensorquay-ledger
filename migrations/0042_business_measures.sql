-- M7, task 5b: the business's own measures (design m7-shared-services.md, "Task 5b in detail").
--
-- A business measure is arithmetic over base measures of one subject, in the expression language: the gate checks
-- the expression (ring 1C) before it calls these functions. They write a business measure and nothing else: a base
-- measure is the installer's (decisions 0012 and 0013).

-- a business measure is a number, rounded to its places
alter table control.report_measure add column places integer check (places between 0 and 6);
alter table control.report_measure add constraint report_measure_places_are_a_business_measure_s
  check ((kind = 'business') = (places is not null));

-- measure.define: version 1 of a code, or its next version; the live version before is retired by the same event.
create function control.define_measure(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  expression text := r ->> 'expression';
  subject text := r ->> 'subject';
  places integer := coalesce((r ->> 'places')::integer, 2);
  next_version integer;
begin
  if coalesce(code, '') !~ '^[a-z][a-z0-9_]{0,62}$' or coalesce(pg_catalog.btrim(expression), '') = '' then
    perform kernel.invalid('a measure needs a code (lower-case letters, digits and underscores) and an expression');
  end if;
  if places not between 0 and 6 then
    perform kernel.invalid(pg_catalog.format('measure %s: places are from 0 to 6', code));
  end if;
  if not exists (select 1 from control.report_subject s where s.business_id = b and s.code = subject) then
    perform kernel.invalid(pg_catalog.format('measure %s: there is no subject %s', code, coalesce(subject, '(none)')));
  end if;
  -- a base measure of this code stays live, and the index of one live measure for a code refuses the insert below:
  -- the gate has refused it before, in words
  update control.report_measure m set retired_event_id = ev
   where m.business_id = b and m.code = code and m.kind = 'business' and m.retired_event_id is null;
  select coalesce(pg_catalog.max(m.version), 0) + 1 into next_version
    from control.report_measure m where m.business_id = b and m.code = code;
  insert into control.report_measure (business_id, subject_code, code, version, kind, value_kind, expression, places,
                                      origin, created_event_id)
  values (b, subject, code, next_version, 'business', 'number', expression, places, 'business', ev);
  return pg_catalog.jsonb_build_object('kind', 'measure', 'code', code, 'version', next_version, 'subject', subject);
end;
$$;

-- measure.retire: the live version of a business measure is retired. Its code is free again.
create function control.retire_measure(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  held control.report_measure;
begin
  select m.* into held from control.report_measure m
   where m.business_id = b and m.code = code and m.retired_event_id is null for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no measure %s to retire', coalesce(code, '(none)')));
  end if;
  if held.kind = 'base' then
    perform kernel.invalid(pg_catalog.format(
      '%s is a base measure: a base measure is the installer''s, and no command retires one', code));
  end if;
  update control.report_measure m set retired_event_id = ev
   where m.business_id = b and m.subject_code = held.subject_code and m.code = code and m.version = held.version;
  return pg_catalog.jsonb_build_object('kind', 'measure', 'code', code, 'version', held.version, 'retired', true);
end;
$$;

grant execute on function control.define_measure(jsonb) to ledger_app;
grant execute on function control.retire_measure(jsonb) to ledger_app;
