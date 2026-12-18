-- M8, task 8a: a measure's own filter and window (decision 0017; design m8-shop-track.md, section 8.2).
--
-- - A base measure may carry a fixed filter on one of its subject's own groupings (a column's or a unit's), added to
--   a question's filters, never in their place; and a window: `period` (when none is given), `before_period` (the
--   days before the period's first) or `trailing:<n>d` (the n days to the period's last). Words, as the rest of the
--   model (decision 0013): the builder reads them and makes every value a bind.
-- - A business measure may carry an empty note: the words beside an empty value, when it divides by zero.
-- - control.install_measure and control.define_measure take them. The gate reads each in full before it calls them
--   (ledger_control::reports); here their shape is checked again, whatever calls.

alter table control.report_measure
  add column filter text check (filter is null or pg_catalog.length(filter) between 1 and 500),
  add column window_words text check (window_words ~ '^(period|before_period|trailing:[1-9][0-9]{0,3}d)$'),
  add column empty_note text check (empty_note is null or pg_catalog.length(empty_note) between 1 and 200);
alter table control.report_measure add constraint report_measure_filter_and_window_are_a_base_measure_s
  check (kind = 'base' or (filter is null and window_words is null));
alter table control.report_measure add constraint report_measure_empty_note_is_a_business_measure_s
  check (kind = 'business' or empty_note is null);

-- measure.install: 0045's, with the filter and the window.
create or replace function control.install_measure(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  subject text := r ->> 'subject';
  aggregate text := r ->> 'aggregate';
  column_name text := r ->> 'column';
  field text := r ->> 'field';
  sign text := coalesce(r ->> 'sign', 'any');
  value_kind text := r ->> 'value_kind';
  filter text := nullif(pg_catalog.btrim(r ->> 'filter'), '');
  window_words text := nullif(r ->> 'window', 'period');
  s control.report_subject;
  f foundation.field_def;
  held control.report_measure;
  next_version integer;
begin
  if coalesce(code, '') !~ '^[a-z][a-z0-9_]{0,62}$' then
    perform kernel.invalid('a measure needs a code: lower-case letters, digits and underscores');
  end if;
  select x.* into s from control.report_subject x where x.business_id = b and x.code = subject;
  if not found then
    perform kernel.invalid(pg_catalog.format('measure %s: there is no subject %s', code, coalesce(subject, '(none)')));
  end if;
  if aggregate is null or aggregate not in ('sum', 'count', 'min', 'max', 'avg') then
    perform kernel.invalid(pg_catalog.format('measure %s: its aggregate is one of sum, count, min, max, avg', code));
  end if;
  if sign not in ('any', 'positive', 'negative') then
    perform kernel.invalid(pg_catalog.format('measure %s: its sign is one of any, positive, negative', code));
  end if;
  if value_kind is null or value_kind not in ('money', 'quantity', 'number') then
    perform kernel.invalid(pg_catalog.format('measure %s: its value_kind is one of money, quantity, number', code));
  end if;
  -- the window: period, before_period or trailing:<n>d, n from 1 to 3660
  if window_words is not null and (window_words !~ '^(before_period|trailing:[1-9][0-9]{0,3}d)$'
       or (window_words like 'trailing:%'
           and pg_catalog.substr(window_words, 10, pg_catalog.length(window_words) - 10)::integer > 3660)) then
    perform kernel.invalid(pg_catalog.format(
      'measure %s: its window %s is not one: period, before_period or trailing:<n>d (n days, 1 to 3660)', code, window_words));
  end if;
  -- the filter: on a grouping of the subject's own, a column's or a unit's
  if filter is not null and not exists (
       select 1 from control.report_grouping g
        where g.business_id = b and g.subject_code = s.code and g.kind in ('column', 'unit')
          and g.code = pg_catalog.substring(filter, '^([a-z][a-z0-9_]*)\s')) then
    perform kernel.invalid(pg_catalog.format(
      'measure %s: its filter %s is not on a grouping of the subject %s (a column''s or a unit''s)', code, filter, s.code));
  end if;
  if column_name is not null and field is not null then
    perform kernel.invalid(pg_catalog.format('measure %s reads a column or a field, not both', code));
  end if;
  if column_name is not null then
    if column_name !~ '^[a-z][a-z0-9_]{0,62}$' then
      perform kernel.invalid(pg_catalog.format('measure %s: its column is a plain word', code));
    end if;
    if not exists (select 1 from information_schema.columns c
                    where c.table_schema = 'reporting' and c.table_name = s.view_name and c.column_name = column_name) then
      perform kernel.invalid(pg_catalog.format('measure %s: the subject %s has no column %s', code, s.code, column_name));
    end if;
  elsif field is not null then
    if pg_catalog.split_part(field, '.', 1) <> 'line' or s.line_fields_column is null then
      perform kernel.invalid(pg_catalog.format(
        'measure %s: a measure reads a field of a line (line.<name>), of a subject that gives a line''s fields', code));
    end if;
    select x.* into f from foundation.field_def x
     where x.business_id = b and x.record_type = 'line' and x.name = pg_catalog.split_part(field, '.', 2)
       and x.status = 'active' and x.origin <> 'core';
    if not found then
      perform kernel.invalid(pg_catalog.format('measure %s: there is no field %s', code, field));
    end if;
    if aggregate <> 'count' and f.data_type not in ('whole', 'decimal', 'money') then
      perform kernel.invalid(pg_catalog.format('measure %s: the field %s is not a number, and only a number is summed',
        code, field));
    end if;
  elsif aggregate <> 'count' then
    perform kernel.invalid(pg_catalog.format('measure %s: it reads a column or a field; only a count needs neither', code));
  end if;
  select m.* into held from control.report_measure m
   where m.business_id = b and m.code = code and m.retired_event_id is null for update;
  if found and held.origin <> 'pack' then
    perform kernel.invalid(pg_catalog.format(
      '%s is a measure of %s: a pack''s measure takes another code', code,
      case held.origin when 'core' then 'the core' else 'the business' end));
  end if;
  update control.report_measure m set retired_event_id = ev
   where m.business_id = b and m.code = code and m.origin = 'pack' and m.retired_event_id is null;
  select coalesce(pg_catalog.max(m.version), 0) + 1 into next_version
    from control.report_measure m where m.business_id = b and m.code = code;
  insert into control.report_measure (business_id, subject_code, code, version, kind, aggregate, column_name, sign, value_kind,
                                      field_record_type, field_name, filter, window_words, origin, created_event_id)
  values (b, s.code, code, next_version, 'base', aggregate, column_name, sign, value_kind,
          case when field is not null then 'line' end, f.name, filter, window_words, 'pack', ev);
  return pg_catalog.jsonb_build_object('kind', 'measure', 'code', code, 'version', next_version, 'subject', s.code);
end;
$$;

-- measure.define: 0042's, with the empty note.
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
  -- a base measure of this code stays live, and the index of one live measure for a code refuses the insert below:
  -- the gate has refused it before, in words
  update control.report_measure m set retired_event_id = ev
   where m.business_id = b and m.code = code and m.kind = 'business' and m.retired_event_id is null;
  select coalesce(pg_catalog.max(m.version), 0) + 1 into next_version
    from control.report_measure m where m.business_id = b and m.code = code;
  insert into control.report_measure (business_id, subject_code, code, version, kind, value_kind, expression, places,
                                      empty_note, origin, created_event_id)
  values (b, subject, code, next_version, 'business', 'number', expression, places, empty_note, 'business', ev);
  return pg_catalog.jsonb_build_object('kind', 'measure', 'code', code, 'version', next_version, 'subject', subject);
end;
$$;
