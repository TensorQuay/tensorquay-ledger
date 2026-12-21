-- M8, task 6b: a module's report subject (design m8-shop-track.md, sections 13 and 19.2.6). The first module to have
-- one is the customers module (its purchase history); this is section 13's question 6 as decided: the view is the
-- module's (its migration makes it, in the schema reporting), the subject row is a pack object, made by the core
-- section `subjects` through the installer's own command subject.install and taken away by subject.retire.
--
--   control.install_subject: the subject's row (origin pack), its day, unit, party and item columns checked against
--     the view, and its groupings set anew (so an upgrade changes them); a code the core or another pack holds is
--     refused.
--   control.retire_subject: the subject with every version of its measures and its groupings, unless the business's
--     own measures or saved reports read it (control.pack_object_use, kind subject).

create function control.install_subject(r jsonb) returns jsonb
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
                                                    r ->> 'item_column']) x where x is not null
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
                                      party_column, item_column)
  values (b, code, view_name, r ->> 'day_column', r ->> 'unit_column', r ->> 'read_group', 'pack',
          r ->> 'party_column', r ->> 'item_column')
  on conflict on constraint report_subject_pkey do update
    set view_name = excluded.view_name, day_column = excluded.day_column, unit_column = excluded.unit_column,
        read_group = excluded.read_group, party_column = excluded.party_column, item_column = excluded.item_column;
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

create function control.retire_subject(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := r ->> 'code';
  held control.report_subject;
  used text;
begin
  select x.* into held from control.report_subject x where x.business_id = b and x.code = code for update;
  if not found or held.origin <> 'pack' then
    perform kernel.invalid(pg_catalog.format('there is no subject %s of a pack to retire', coalesce(code, '(none)')));
  end if;
  used := control.pack_object_use('subject', code);
  if used is not null then
    perform kernel.invalid(pg_catalog.format('subject %s stays: %s', code, used));
  end if;
  delete from control.report_measure m where m.business_id = b and m.subject_code = code;
  delete from control.report_grouping g where g.business_id = b and g.subject_code = code;
  delete from control.report_subject x where x.business_id = b and x.code = code;
  return pg_catalog.jsonb_build_object('kind', 'subject', 'code', code, 'retired', true);
end;
$$;

revoke all on function control.install_subject(jsonb) from public;
revoke all on function control.retire_subject(jsonb) from public;

-- What uses an object a pack made, in words (0061's, with a subject).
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
