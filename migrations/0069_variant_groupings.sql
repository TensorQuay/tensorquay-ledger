-- M8, task 8b-3: grouping by a variant's field and by the item's code (design m8-shop-track.md, section 25.2.1;
-- RPT-020), and the pack's words count what holds a field's values (FSH-006).
--
-- - reporting.journal_line: 0045's, every column and condition as it was (its scope exactly), with the line's variant
--   and the code of its item at its end.
-- - control.report_subject.variant_column: the view's column of a row's variant, whose fields group as `variant.<f>`;
--   the core's journal has `variant_id`. control.install_subject (0068's) takes it, checked against the view.
-- - The core grouping item_code on the journal, for a business made from now on (control.ship_report_model, 0045's)
--   and for every business that exists.
-- - control.record_fields_on (0043's) reads a variant's fields: its attributes of the live variant fields, of the
--   classes the session holds.
-- - control.pack_object_use (0068's): an item's or a party's field holds values "in 3 items", "in 2 parties".

alter table control.report_subject
  add column variant_column text check (variant_column ~ '^[a-z][a-z0-9_]{0,62}$');

-- The journal's view as migration 0045 made it, with the line's variant and its item's code at its end. The scope it
-- states is unchanged.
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
         kernel.custom_seen(l.business_id, 'line', coalesce(c.custom, '{}'::jsonb)) as line_fields,
         -- the line's variant, whose fields are joined on it, and the code of its item (task 8b-3, M8)
         l.variant_id,
         i.code as item_code
    from kernel.entry e
    join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
    join foundation.business b on b.id = e.business_id
    join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
    join unit_codes u on u.business_id = l.business_id and u.id = l.org_unit_id
    left join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
    left join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
    left join kernel.party p on p.business_id = l.business_id and p.id = l.party_id
    left join kernel.document d on d.business_id = e.business_id and d.id = e.document_id
    left join kernel.line_custom c on c.business_id = l.business_id and c.entry_id = l.entry_id and c.line_no = l.line_no
   where e.phase = 'posted'
     and e.business_id::text = (select coalesce(pg_catalog.current_setting('ledger.business_id', true), ''))
     and ((select coalesce(pg_catalog.current_setting('ledger.scope', true), '')) = 'all'
          or e.org_unit_id::text = any ((select pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.units', true), ''), ','))::text[])
          or ((select coalesce(pg_catalog.current_setting('ledger.own', true), '')) = 'yes'
              and foundation.sees_own_event(e.business_id, e.event_id)));

-- The core's subject as 0045 ships it, with its variant column and the grouping item_code, for a business made from
-- now on.
create or replace function control.ship_report_model(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.report_subject (business_id, code, view_name, day_column, unit_column, dims_column, read_group, origin,
                                      party_column, item_column, line_fields_column, variant_column)
  values (b, 'journal_line', 'journal_line', 'day', 'units', 'dims', 'journal-read', 'core', 'party_id', 'item_id', 'line_fields',
          'variant_id')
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
         (b, 'journal_line', 'item_code', 'column', 'item_code', 'core'),
         (b, 'journal_line', 'party', 'column', 'party', 'core'),
         (b, 'journal_line', 'currency', 'column', 'currency', 'core'),
         (b, 'journal_line', 'document', 'column', 'document', 'core'),
         (b, 'journal_line', 'unit', 'unit', 'units', 'core'),
         (b, 'journal_line', 'day', 'day', 'day', 'core'),
         (b, 'journal_line', 'month', 'month', 'day', 'core'),
         (b, 'journal_line', 'year', 'year', 'day', 'core')
  on conflict do nothing;
$$;

-- the journal of every business that exists: its variant column and the grouping item_code
update control.report_subject set variant_column = 'variant_id' where code = 'journal_line' and origin = 'core';
insert into control.report_grouping (business_id, subject_code, code, kind, column_name, origin)
select s.business_id, 'journal_line', 'item_code', 'column', 'item_code', 'core'
  from control.report_subject s
 where s.code = 'journal_line' and s.origin = 'core'
on conflict do nothing;

-- Each party's, item's or variant's fields by name as they stand on a day (0043's, with a variant's).
create or replace function control.record_fields_on(kind text, day text) returns table (record_id uuid, fields jsonb)
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  zone text;
  on_day date;
  until timestamptz;
begin
  if kind is null or kind not in ('party', 'item', 'variant') then
    perform kernel.invalid('fields are read of a party, an item or a variant');
  end if;
  -- a variant's fields are its attributes, by name, which are never updated: the day changes nothing (task 8b-3)
  if kind = 'variant' then
    return query
    select v.id,
           coalesce((select pg_catalog.jsonb_object_agg(f.name, v.attributes -> f.name)
                       from foundation.field_def f
                      where f.business_id = b and f.record_type = 'variant' and f.status = 'active'
                        and foundation.holds_class(f.field_class) and v.attributes ? f.name),
                    '{}'::jsonb)
      from kernel.item_variant v
     where v.business_id = b;
    return;
  end if;
  select z.time_zone into zone from foundation.business z where z.id = b;
  on_day := case when coalesce(day, '') = '' then (pg_catalog.now() at time zone zone)::date else day::date end;
  until := ((on_day + 1)::timestamp at time zone zone);
  return query
  with versions as (
    select v.party_id as id,
           pg_catalog.max(v.version) filter (where v.valid_from < until) as then_version
      from kernel.party_version v
     where v.business_id = b and kind = 'party'
     group by v.party_id
    union all
    select v.item_id,
           pg_catalog.max(v.version) filter (where v.valid_from < until)
      from kernel.item_version v
     where v.business_id = b and kind = 'item'
     group by v.item_id),
  customs as (
    select x.id,
           (select r.custom from kernel.record_custom r
             where r.business_id = b and r.kind = kind and r.record_id = x.id and r.version <= x.then_version
             order by r.version desc limit 1) as then_custom,
           (select r.custom from kernel.record_custom r
             where r.business_id = b and r.kind = kind and r.record_id = x.id
             order by r.version desc limit 1) as latest_custom
      from versions x
     where x.then_version is not null)
  select c.id,
         coalesce((select pg_catalog.jsonb_object_agg(
                            f.name, case when f.time_kind = 'fact' then c.latest_custom -> f.slot else c.then_custom -> f.slot end)
                     from foundation.field_def f
                    where f.business_id = b and f.record_type = kind and f.origin <> 'core'
                      and f.slot is not null and foundation.holds_class(f.field_class)
                      and case when f.time_kind = 'fact' then c.latest_custom ? f.slot else c.then_custom ? f.slot end),
                  '{}'::jsonb)
    from customs c;
end;
$$;

-- subject.install (0068's), with a subject's variant column.
create or replace function control.install_subject(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := r ->> 'code';
  view_name text := r ->> 'view';
  held control.report_subject;
  col text;
  g jsonb;
begin
  if coalesce(code, '') !~ '^[a-z][a-z0-9_]{0,62}$' then
    perform kernel.invalid('a subject needs a code: lower-case letters, digits and underscores');
  end if;
  if coalesce(view_name, '') !~ '^[a-z][a-z0-9_]{0,62}$'
     or not exists (select 1 from information_schema.views v
                     where v.table_schema = 'reporting' and v.table_name = view_name) then
    perform kernel.invalid(pg_catalog.format('subject %s: there is no view reporting.%s', code, coalesce(view_name, '(none)')));
  end if;
  -- each column it names is one of the view's
  for col in select x from pg_catalog.unnest(array[r ->> 'day_column', r ->> 'unit_column', r ->> 'party_column',
                                                    r ->> 'item_column', r ->> 'variant_column']) x where x is not null
             union all
             select e ->> 'column' from pg_catalog.jsonb_array_elements(coalesce(r -> 'groupings', '[]')) e loop
    if not exists (select 1 from information_schema.columns c
                    where c.table_schema = 'reporting' and c.table_name = view_name and c.column_name = col) then
      perform kernel.invalid(pg_catalog.format('subject %s: the view reporting.%s has no column %s', code, view_name, col));
    end if;
  end loop;
  select x.* into held from control.report_subject x where x.business_id = b and x.code = code for update;
  if found and held.origin <> 'pack' then
    perform kernel.invalid(pg_catalog.format('%s is a subject of the core: a pack''s subject takes another code', code));
  end if;
  insert into control.report_subject (business_id, code, view_name, day_column, unit_column, read_group, origin,
                                      party_column, item_column, variant_column)
  values (b, code, view_name, r ->> 'day_column', r ->> 'unit_column', r ->> 'read_group', 'pack',
          r ->> 'party_column', r ->> 'item_column', r ->> 'variant_column')
  on conflict on constraint report_subject_pkey do update
    set view_name = excluded.view_name, day_column = excluded.day_column, unit_column = excluded.unit_column,
        read_group = excluded.read_group, party_column = excluded.party_column, item_column = excluded.item_column,
        variant_column = excluded.variant_column;
  delete from control.report_grouping x where x.business_id = b and x.subject_code = code;
  for g in select * from pg_catalog.jsonb_array_elements(coalesce(r -> 'groupings', '[]')) loop
    if coalesce(g ->> 'code', '') !~ '^[a-z][a-z0-9_]{0,62}$'
       or coalesce(g ->> 'kind', '') not in ('column', 'unit', 'day', 'month', 'year') then
      perform kernel.invalid(pg_catalog.format(
        'subject %s: a grouping has a code (lower-case letters, digits, underscores) and a kind: column, unit, day, month or year',
        code));
    end if;
    insert into control.report_grouping (business_id, subject_code, code, kind, column_name, origin)
    values (b, code, g ->> 'code', g ->> 'kind', g ->> 'column', 'pack');
  end loop;
  return pg_catalog.jsonb_build_object('kind', 'subject', 'code', code, 'view', view_name,
    'groupings', pg_catalog.jsonb_array_length(coalesce(r -> 'groupings', '[]')));
end;
$$;

-- What uses an object a pack made, in words (0068's, a field's holders named by their record type).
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
    -- a field of a variant holds its values in the variants' attributes, by its name (task 8b-2)
    if f.record_type = 'variant' then
      select pg_catalog.count(*) into n from kernel.item_variant v where v.business_id = b and v.attributes ? f.name;
      return case when n > 0 then pg_catalog.format('it holds values in %s variant%s', n, case when n = 1 then '' else 's' end) end;
    end if;
    -- a field of a line holds its values on the lines (task 5e)
    if f.record_type = 'line' then
      select pg_catalog.count(*) into n from kernel.line_custom c where c.business_id = b and c.custom ? f.slot;
      return case when n > 0 then pg_catalog.format('it holds values on %s line%s', n, case when n = 1 then '' else 's' end) end;
    end if;
    -- a field of an item or a party: the items, or the parties, that hold it, so named (task 8b-3, FSH-006)
    select pg_catalog.count(distinct r.record_id) into n from kernel.record_custom r
     where r.business_id = b and r.kind = f.record_type and r.custom ? f.slot;
    return case when n > 0 then pg_catalog.format('it holds values in %s %s', n,
      case when f.record_type = 'party' then case when n = 1 then 'party' else 'parties' end
           else case when n = 1 then 'item' else 'items' end end) end;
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
  elsif kind = 'subject' then
    -- the business's own measures and saved reports that read one of its measures (task 6b, M8)
    select pg_catalog.string_agg(x.what, ', ' order by x.what) into readers from (
      select pg_catalog.format('measure %s', m.code) as what from control.report_measure m
       where m.business_id = b and m.origin = 'business' and m.retired_event_id is null and m.subject_code = code
      union all
      select pg_catalog.format('saved report %s', r.code) from control.saved_report r
       where r.business_id = b and r.origin = 'business' and r.retired_event_id is null
         and exists (select 1 from pg_catalog.jsonb_array_elements_text(r.question -> 'measures') q(measure)
                      join control.report_measure p on p.business_id = r.business_id and p.code = q.measure
                     where p.subject_code = code)) x;
    return case when readers is not null then pg_catalog.format('the business''s %s reads it', readers) end;
  elsif kind = 'doc_type' then
    select pg_catalog.count(*) into n from kernel.document x where x.business_id = b and x.doc_type = code;
    return case when n > 0 then pg_catalog.format('it has %s document%s', n, case when n = 1 then '' else 's' end) end;
  elsif kind = 'link_kind' then
    -- not f: f is this function's field
    select pg_catalog.count(*) into n from kernel.document_link l
      join kernel.document fd on fd.business_id = l.business_id and fd.id = l.from_document_id
      join kernel.document td on td.business_id = l.business_id and td.id = l.to_document_id
     where l.business_id = b and l.kind || '/' || fd.doc_type || '/' || td.doc_type = code;
    return case when n > 0 then pg_catalog.format('it has %s link%s', n, case when n = 1 then '' else 's' end) end;
  elsif kind = 'tax_code' then
    select pg_catalog.count(*) into n from kernel.document_line l where l.business_id = b and l.tax_code = code;
    return case when n > 0 then pg_catalog.format('it is on %s line%s', n, case when n = 1 then '' else 's' end) end;
  elsif kind = 'setting' then
    select pg_catalog.count(*) into n from control.setting_value v where v.business_id = b and v.code = code;
    return case when n > 0 then 'the business has set its own value' end;
  end if;
  return null;
end;
$$;
