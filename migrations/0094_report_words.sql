-- The words of a report (milestone M8, after 0084). A page headed `on_hand_end` and `variant.size` is read by nobody who
-- didn't write it. A measure, a grouping and a field may have a label, and a measure a unit. They are words, not a meaning:
-- one that changes alone makes no new version of a measure, and no figure hangs on it.
--
-- The functions that define a measure, a subject and a field stay as they are (0056, 0057, 0069, 0024); those below call them
-- and then set the words.

alter table control.report_measure
  add column label text check (pg_catalog.length(label) between 1 and 60),
  add column unit  text check (unit in ('pieces', 'percent')),
  add constraint report_measure_unit_of_a_number check (unit is null or unit = 'pieces' or value_kind = 'number'),
  add constraint report_measure_money_has_no_unit check (unit is null or value_kind <> 'money');
alter table control.report_grouping add column label text check (pg_catalog.length(label) between 1 and 60);
alter table foundation.field_def add column label text check (pg_catalog.length(label) between 1 and 40);

-- A label as it is kept: one line, at most 40 characters. None given: null.
create function control.label_of(given text, whose text) returns text
language plpgsql
immutable
set search_path = pg_catalog, pg_temp
as $$
declare
  label text := nullif(pg_catalog.btrim(given), '');
begin
  if given ~ '[[:cntrl:]\u2028\u2029]' then
    perform kernel.invalid(pg_catalog.format('%s: a label is one line, without control characters', whose));
  end if;
  if pg_catalog.length(label) > 40 then
    perform kernel.invalid(pg_catalog.format('%s: a label is at most 40 characters', whose));
  end if;
  return label;
end;
$$;
revoke all on function control.label_of(text, text) from public;

-- The core's own measures and groupings: their words, now and in every business made later. They are the core's: the functions
-- below set the words of a business's or a pack's measure only, and nobody else writes these tables.
create function control.core_words() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if new.origin = 'core' and new.label is null then
    new.label := case new.code
      when 'amount_total' then 'Amount' when 'amount_in' then 'Money in' when 'amount_out' then 'Money out'
      when 'quantity_total' then 'Pieces' when 'quantity_in' then 'Pieces in' when 'quantity_out' then 'Pieces out'
      when 'line_count' then 'Lines'
      when 'account' then 'Account' when 'account_kind' then 'Kind' when 'item' then 'Item' when 'item_code' then 'Style'
      when 'party' then 'Customer (code)' when 'currency' then 'Currency' when 'document' then 'Paper'
      when 'unit' then 'Shop' when 'day' then 'Day' when 'month' then 'Month' when 'year' then 'Year' end;
  end if;
  return new;
end;
$$;
revoke all on function control.core_words() from public;
create trigger report_measure_core_words before insert or update on control.report_measure
  for each row execute function control.core_words();
create trigger report_grouping_core_words before insert or update on control.report_grouping
  for each row execute function control.core_words();
update control.report_measure set label = null where origin = 'core';
update control.report_grouping set label = null where origin = 'core';

-- The words of the live measure `code`: those given, else those of the version before. A label that another live measure of
-- the subject has would give two columns one head: refused, naming it; a pack's is numbered, as the business had it first.
create function control.name_measure(r jsonb, code text, was control.report_measure, by_installer boolean) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  wanted text := case when r ? 'label' then control.label_of(r ->> 'label', 'measure ' || code) else was.label end;
  unit text;
  mine control.report_measure;
  other text;
  label text;
  n integer := 1;
begin
  select m.* into mine from control.report_measure m
   where m.business_id = b and m.code = code and m.retired_event_id is null for update;
  -- a unit goes with what a measure means: another meaning has none until it is given one
  unit := case when r ? 'unit' then nullif(r ->> 'unit', 'none')
               when was.expression is not distinct from mine.expression and was.aggregate is not distinct from mine.aggregate
                and was.column_name is not distinct from mine.column_name and was.field_name is not distinct from mine.field_name
                and was.sign is not distinct from mine.sign and was.filter is not distinct from mine.filter
                and was.window_words is not distinct from mine.window_words then was.unit end;
  if unit is not null and unit not in ('pieces', 'percent') then
    perform kernel.invalid(pg_catalog.format('measure %s: its unit is one of pieces, percent, none', code));
  end if;
  if unit is not null and (mine.value_kind = 'money' or (mine.value_kind <> 'number' and unit <> 'pieces')) then
    perform kernel.invalid(pg_catalog.format('measure %s: its values are %s, not %s', code, mine.value_kind, unit));
  end if;
  label := wanted;
  loop
    other := null;
    select m.code into other from control.report_measure m
     where m.business_id = b and m.subject_code = mine.subject_code and m.code <> code and m.retired_event_id is null
       and pg_catalog.lower(m.label) = pg_catalog.lower(label)
     order by m.code limit 1;
    exit when other is null;
    if not by_installer then
      perform kernel.invalid(pg_catalog.format('measure %s: the measure %s is called %s already', code, other, label));
    end if;
    n := n + 1;
    label := pg_catalog.format('%s (%s)', wanted, n);
  end loop;
  update control.report_measure m set label = label, unit = unit
   where m.business_id = b and m.code = code and m.retired_event_id is null;
end;
$$;
revoke all on function control.name_measure(jsonb, text, control.report_measure, boolean) from public;

create function control.installer_asks() returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select exists (select 1 from foundation.actor a
                  where a.business_id = foundation.current_business() and a.kind = 'installer'
                    and a.id::text = coalesce(pg_catalog.current_setting('ledger.actor_id', true), ''))
$$;
revoke all on function control.installer_asks() from public;

-- measure.define, with its words. The same definition with other words is the same version.
create function control.define_named_measure(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := r ->> 'code';
  by_installer boolean := control.installer_asks();
  was control.report_measure;
  made jsonb;
begin
  select m.* into was from control.report_measure m
   where m.business_id = b and m.code = code and m.kind = 'business' and m.retired_event_id is null;
  -- a share needs more places than two, or 99.6 % would be kept as 1.00 and read as 100 %
  if not r ? 'places' and (r ->> 'unit' = 'percent' or (not r ? 'unit' and was.unit = 'percent' and was.expression = r ->> 'expression')) then
    r := r || pg_catalog.jsonb_build_object('places', 4);
  end if;
  if (r ? 'label' or r ? 'unit') and was.code is not null and (was.origin = 'pack') = by_installer
     and was.subject_code = r ->> 'subject' and was.expression = r ->> 'expression'
     and was.places = coalesce((r ->> 'places')::integer, 2)
     and was.empty_note is not distinct from nullif(pg_catalog.btrim(r ->> 'empty_note'), '') then
    made := pg_catalog.jsonb_build_object('kind', 'measure', 'code', code, 'version', was.version, 'subject', was.subject_code);
  else
    made := control.define_measure(r);
  end if;
  perform control.name_measure(r, code, was, by_installer);
  return made;
end;
$$;
revoke all on function control.define_named_measure(jsonb) from public;
grant execute on function control.define_named_measure(jsonb) to ledger_app;

-- measure.install, the same way.
create function control.install_named_measure(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := r ->> 'code';
  was control.report_measure;
  made jsonb;
begin
  select m.* into was from control.report_measure m
   where m.business_id = b and m.code = code and m.kind = 'base' and m.origin = 'pack' and m.retired_event_id is null;
  if (r ? 'label' or r ? 'unit') and was.code is not null and control.installer_asks()
     and was.subject_code = r ->> 'subject' and was.aggregate = r ->> 'aggregate'
     and was.column_name is not distinct from r ->> 'column'
     and (case when was.field_name is not null then 'line.' || was.field_name end) is not distinct from r ->> 'field'
     and was.sign = coalesce(r ->> 'sign', 'any') and was.value_kind = r ->> 'value_kind'
     and was.filter is not distinct from nullif(pg_catalog.btrim(r ->> 'filter'), '')
     and was.window_words is not distinct from nullif(r ->> 'window', 'period') then
    made := pg_catalog.jsonb_build_object('kind', 'measure', 'code', code, 'version', was.version, 'subject', was.subject_code);
  else
    made := control.install_measure(r);
  end if;
  perform control.name_measure(r, code, was, true);
  return made;
end;
$$;
revoke all on function control.install_named_measure(jsonb) from public;
grant execute on function control.install_named_measure(jsonb) to ledger_app;

-- subject.install, with the labels of its groupings.
create function control.install_named_subject(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  made jsonb := control.install_subject(r);
begin
  update control.report_grouping x
     set label = control.label_of(g.value ->> 'label', 'grouping ' || x.code)
    from pg_catalog.jsonb_array_elements(coalesce(r -> 'groupings', '[]')) g
   where x.business_id = foundation.current_business() and x.subject_code = r ->> 'code' and x.code = g.value ->> 'code'
     and x.origin = 'pack';
  return made;
end;
$$;
revoke all on function control.install_named_subject(jsonb) from public;
grant execute on function control.install_named_subject(jsonb) to ledger_app;

-- field.add and field.update, with a label: kept with the field's definition, whose version it doesn't raise by itself.
create function control.define_named_field(d jsonb, is_new boolean) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  made jsonb := case when is_new then kernel.define_field(d) else kernel.change_field(d) end;
begin
  if d ? 'label' then
    update foundation.field_def f
       set label = control.label_of(d ->> 'label', pg_catalog.format('%s of %s', d ->> 'name', d ->> 'record_type'))
     where f.business_id = foundation.current_business() and f.record_type = d ->> 'record_type' and f.name = d ->> 'name'
       and f.status = 'active';
  end if;
  return made;
end;
$$;
revoke all on function control.define_named_field(jsonb, boolean) from public;
grant execute on function control.define_named_field(jsonb, boolean) to ledger_app;

-- report.retire, 0046's: a pack that goes, or an upgrade that drops a report, retires the pack's own. One the business saved under its
-- code since stays, and one that is retired already is no reason to stop.
create or replace function control.retire_report(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  by_installer boolean := control.installer_asks();
  held control.saved_report;
begin
  select s.* into held from control.saved_report s
   where s.business_id = b and s.code = code and s.retired_event_id is null for update;
  if by_installer and (not found or held.origin = 'business') then
    return pg_catalog.jsonb_build_object('kind', 'report', 'code', code, 'retired', false);
  end if;
  if held.code is null then
    perform kernel.invalid(pg_catalog.format('there is no report %s to retire', coalesce(code, '(none)')));
  end if;
  update control.saved_report s set retired_event_id = ev
   where s.business_id = b and s.code = code and s.version = held.version;
  return pg_catalog.jsonb_build_object('kind', 'report', 'code', code, 'version', held.version, 'retired', true);
end;
$$;
