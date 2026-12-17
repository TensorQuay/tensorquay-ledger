-- M7, task 5e: a measure over a field, and a pack's measures (design m7-shared-services.md, "Task 5e in detail").
--
-- - A base measure reads a column of its subject, or a number field of the line (control.report_measure gains the
--   field's record type and name). The journal's view gives a line's fields by slot, as the session may see them.
-- - control.install_measure and control.uninstall_measure: the installer's own, as the pack rules' functions are. They
--   are not granted to the service's role.
-- - control.pack_object_use knows a line's field and a pack's measure: a pack is not removed while they are used.

alter table control.report_measure
  add column field_record_type text check (field_record_type = 'line'),
  add column field_name text check (field_name ~ '^[a-z][a-z0-9_]{0,40}$');
alter table control.report_measure drop constraint report_measure_check2;
alter table control.report_measure add constraint report_measure_reads_a_column_or_a_field check (
  (field_record_type is null) = (field_name is null)
  and not (column_name is not null and field_name is not null)
  and (kind = 'business' or aggregate = 'count' or column_name is not null or field_name is not null));

alter table control.report_subject
  add column line_fields_column text check (line_fields_column ~ '^[a-z][a-z0-9_]{0,62}$');
update control.report_subject set line_fields_column = 'line_fields' where code = 'journal_line' and origin = 'core';

-- The journal's view as migration 0043 made it, with a line's fields at its end. The scope it states is unchanged.
create or replace view reporting.journal_line with (security_barrier) as
  -- each unit with the codes from the root down to it: worked out once for a question, not for every line
  with unit_codes as materialized (
    select o.business_id, o.id,
           array(select up.code from foundation.org_unit up
                  where up.business_id = o.business_id and o.path like up.path || '%'
                  order by length(up.path)) as codes
      from foundation.org_unit o)
  select l.business_id,
         l.entry_id,
         l.line_no,
         (e.effective_at at time zone b.time_zone)::date as day,
         a.code as account,
         a.kind as account_kind,
         v.sku as item,
         p.code as party,
         u.codes as units,
         l.currency,
         l.amount_minor,
         l.quantity,
         l.dims,
         d.number as document,
         -- the ids of the line's party and item: a record's fields are joined on them (task 5c)
         l.party_id,
         v.item_id,
         -- the line's own fields by slot, only those of the classes the session holds (task 5e)
         kernel.custom_seen(l.business_id, 'line', coalesce(c.custom, '{}'::jsonb)) as line_fields
    from kernel.entry e
    join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
    join foundation.business b on b.id = e.business_id
    join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
    join unit_codes u on u.business_id = l.business_id and u.id = l.org_unit_id
    left join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
    left join kernel.party p on p.business_id = l.business_id and p.id = l.party_id
    left join kernel.document d on d.business_id = e.business_id and d.id = e.document_id
    left join kernel.line_custom c on c.business_id = l.business_id and c.entry_id = l.entry_id and c.line_no = l.line_no
   where e.phase = 'posted'
     and e.business_id::text = (select coalesce(pg_catalog.current_setting('ledger.business_id', true), ''))
     and ((select coalesce(pg_catalog.current_setting('ledger.scope', true), '')) = 'all'
          or e.org_unit_id::text = any ((select pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.units', true), ''), ','))::text[])
          or ((select coalesce(pg_catalog.current_setting('ledger.own', true), '')) = 'yes'
              and foundation.sees_own_event(e.business_id, e.event_id)));

-- The core's subject as 0043 ships it, with the column of a line's fields, for a business made from now on.
create or replace function control.ship_report_model(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.report_subject (business_id, code, view_name, day_column, unit_column, dims_column, read_group, origin,
                                      party_column, item_column, line_fields_column)
  values (b, 'journal_line', 'journal_line', 'day', 'units', 'dims', 'journal-read', 'core', 'party_id', 'item_id', 'line_fields')
  on conflict do nothing;
  insert into control.report_measure (business_id, subject_code, code, kind, aggregate, column_name, sign, value_kind, origin)
  values (b, 'journal_line', 'amount_total', 'base', 'sum', 'amount_minor', 'any', 'money', 'core'),
         (b, 'journal_line', 'amount_in', 'base', 'sum', 'amount_minor', 'positive', 'money', 'core'),
         (b, 'journal_line', 'amount_out', 'base', 'sum', 'amount_minor', 'negative', 'money', 'core'),
         (b, 'journal_line', 'quantity_total', 'base', 'sum', 'quantity', 'any', 'quantity', 'core'),
         (b, 'journal_line', 'quantity_in', 'base', 'sum', 'quantity', 'positive', 'quantity', 'core'),
         (b, 'journal_line', 'quantity_out', 'base', 'sum', 'quantity', 'negative', 'quantity', 'core'),
         (b, 'journal_line', 'line_count', 'base', 'count', null, 'any', 'number', 'core')
  on conflict do nothing;
  insert into control.report_grouping (business_id, subject_code, code, kind, column_name, origin)
  values (b, 'journal_line', 'account', 'column', 'account', 'core'),
         (b, 'journal_line', 'account_kind', 'column', 'account_kind', 'core'),
         (b, 'journal_line', 'item', 'column', 'item', 'core'),
         (b, 'journal_line', 'party', 'column', 'party', 'core'),
         (b, 'journal_line', 'currency', 'column', 'currency', 'core'),
         (b, 'journal_line', 'document', 'column', 'document', 'core'),
         (b, 'journal_line', 'unit', 'unit', 'units', 'core'),
         (b, 'journal_line', 'day', 'day', 'day', 'core'),
         (b, 'journal_line', 'month', 'month', 'day', 'core'),
         (b, 'journal_line', 'year', 'year', 'day', 'core')
  on conflict do nothing;
$$;

-- measure.install: a base measure of a pack, version 1 or the next; the pack's version before is retired by the same
-- event. It reads a column of its subject's view, or a number field of the line.
create function control.install_measure(r jsonb) returns jsonb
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
                                      field_record_type, field_name, origin, created_event_id)
  values (b, s.code, code, next_version, 'base', aggregate, column_name, sign, value_kind,
          case when field is not null then 'line' end, f.name, 'pack', ev);
  return pg_catalog.jsonb_build_object('kind', 'measure', 'code', code, 'version', next_version, 'subject', s.code);
end;
$$;

-- measure.uninstall: the live version of a pack's measure is retired.
create function control.uninstall_measure(r jsonb) returns jsonb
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
  if not found or held.origin <> 'pack' then
    perform kernel.invalid(pg_catalog.format('there is no measure %s of a pack to uninstall', coalesce(code, '(none)')));
  end if;
  update control.report_measure m set retired_event_id = ev
   where m.business_id = b and m.subject_code = held.subject_code and m.code = code and m.version = held.version;
  return pg_catalog.jsonb_build_object('kind', 'measure', 'code', code, 'version', held.version, 'retired', true);
end;
$$;

-- What uses an object a pack made, in words (0039's, with two more): a line's field holds its values on the lines; a
-- pack's measure is read by the business's own measures.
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
    -- a measure of the business's own that reads it would stop checking (task 5e)
    select pg_catalog.string_agg(m.code, ', ' order by m.code) into readers from control.report_measure m
     where m.business_id = b and m.kind = 'business' and m.retired_event_id is null
       and m.expression ~ ('\m' || code || '\M');
    return case when readers is not null then pg_catalog.format('the business''s measure %s reads it', readers) end;
  end if;
  return null;
end;
$$;

revoke all on function control.install_measure(jsonb) from public;
revoke all on function control.uninstall_measure(jsonb) from public;
