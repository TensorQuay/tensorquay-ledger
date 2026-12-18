-- M8, task 8b-1: a pack's business measures (design m8-shop-track.md, section 8.2: the fashion pack's sell-through and
-- weeks of cover are expressions over its base measures).
--
-- - control.define_measure (0056's): run by the installer, as a step of a pack (the manifest's `business_measures`),
--   it keeps the measure as the pack's (origin `pack`), as control.save_report does for a pack's report (0046). The
--   pack's version before is retired by the same event. Run by anyone else, it refuses a pack's measure's code; and
--   the installer's refuses the code of the business's own.
-- - control.retire_measure (0042's): a measure of a pack goes with its pack, by measure.uninstall; no one retires it.
-- - control.pack_object_use (0045's): a pack's measure is held back by the business's own measures that read it, not
--   by its own pack's, which go first when it is removed.

-- measure.define: 0056's, with a pack's measure kept as the pack's.
create or replace function control.define_measure(r jsonb) returns jsonb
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
  empty_note text := nullif(pg_catalog.btrim(r ->> 'empty_note'), '');
  by_installer boolean;
  held control.report_measure;
  next_version integer;
begin
  if coalesce(code, '') !~ '^[a-z][a-z0-9_]{0,62}$' or coalesce(pg_catalog.btrim(expression), '') = '' then
    perform kernel.invalid('a measure needs a code (lower-case letters, digits and underscores) and an expression');
  end if;
  if places not between 0 and 6 then
    perform kernel.invalid(pg_catalog.format('measure %s: places are from 0 to 6', code));
  end if;
  if pg_catalog.length(empty_note) > 200 then
    perform kernel.invalid(pg_catalog.format('measure %s: its empty note is at most 200 characters', code));
  end if;
  if not exists (select 1 from control.report_subject s where s.business_id = b and s.code = subject) then
    perform kernel.invalid(pg_catalog.format('measure %s: there is no subject %s', code, coalesce(subject, '(none)')));
  end if;
  -- who runs the command: the session's actor, as the gate set it (0046's way)
  select a.kind = 'installer' into by_installer
    from foundation.actor a
   where a.business_id = b and a.id::text = coalesce(pg_catalog.current_setting('ledger.actor_id', true), '');
  by_installer := coalesce(by_installer, false);
  select m.* into held from control.report_measure m
   where m.business_id = b and m.code = code and m.kind = 'business' and m.retired_event_id is null for update;
  if found and held.origin = 'pack' and not by_installer then
    perform kernel.invalid(pg_catalog.format(
      '%s is a measure of a pack: the pack''s to change, and the business''s measure takes another code', code));
  end if;
  if found and held.origin <> 'pack' and by_installer then
    perform kernel.invalid(pg_catalog.format(
      '%s is a measure of the business: a pack''s measure takes another code', code));
  end if;
  -- a base measure of this code stays live, and the index of one live measure for a code refuses the insert below:
  -- the gate has refused it before, in words
  update control.report_measure m set retired_event_id = ev
   where m.business_id = b and m.code = code and m.kind = 'business' and m.retired_event_id is null;
  select coalesce(pg_catalog.max(m.version), 0) + 1 into next_version
    from control.report_measure m where m.business_id = b and m.code = code;
  insert into control.report_measure (business_id, subject_code, code, version, kind, value_kind, expression, places,
                                      empty_note, origin, created_event_id)
  values (b, subject, code, next_version, 'business', 'number', expression, places, empty_note,
          case when by_installer then 'pack' else 'business' end, ev);
  return pg_catalog.jsonb_build_object('kind', 'measure', 'code', code, 'version', next_version, 'subject', subject);
end;
$$;

-- measure.retire: 0042's, refusing a pack's measure.
create or replace function control.retire_measure(r jsonb) returns jsonb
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
  if held.origin = 'pack' then
    perform kernel.invalid(pg_catalog.format(
      '%s is a measure of a pack: it goes when its pack is removed', code));
  end if;
  update control.report_measure m set retired_event_id = ev
   where m.business_id = b and m.subject_code = held.subject_code and m.code = code and m.version = held.version;
  return pg_catalog.jsonb_build_object('kind', 'measure', 'code', code, 'version', held.version, 'retired', true);
end;
$$;

-- What uses an object a pack made, in words: 0045's, but a pack's measure is held back by the business's own measures
-- that read it, not by its own pack's business measures, which are removed before it.
create or replace function control.pack_object_use(kind text, code text) returns text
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
  readers text;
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
    -- a field of a line holds its values on the lines (task 5e)
    if f.record_type = 'line' then
      select pg_catalog.count(*) into n from kernel.line_custom c where c.business_id = b and c.custom ? f.slot;
      return case when n > 0 then pg_catalog.format('it holds values on %s line%s', n, case when n = 1 then '' else 's' end) end;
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
  elsif kind = 'measure' then
    -- a measure of the business's own that reads it would stop checking (task 5e); a pack's own go first (task 8b-1)
    select pg_catalog.string_agg(m.code, ', ' order by m.code) into readers from control.report_measure m
     where m.business_id = b and m.kind = 'business' and m.origin = 'business' and m.retired_event_id is null
       and m.expression ~ ('\m' || code || '\M');
    return case when readers is not null then pg_catalog.format('the business''s measure %s reads it', readers) end;
  end if;
  return null;
end;
$$;
