-- The settings of a profile (milestone M8, after 0076). A second shop made from the first one's profile could not sell until
-- each setting was given again. Now they go along, but for what is each business's own: what is left out is named, never
-- its value.

-- Whether a value goes into a profile, where the pack says so. Where it doesn't: a text never does (a registration number, a
-- bank account, a name), nor what changes from a date (whether the business is registered for a tax); the rest does.
alter table control.setting_def add column in_profile boolean;

-- `setting.define` with the pack's word for it: 0061's function, and this.
create function control.define_setting_of_profile(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  answer jsonb;
begin
  if coalesce((d ->> 'in_profile')::boolean, false) and coalesce((d ->> 'from_a_date')::boolean, false) then
    perform kernel.invalid(pg_catalog.format(
      'setting %s changes from a date: its value is not for another business''s profile', d ->> 'code'));
  end if;
  answer := control.define_setting(d - 'in_profile');
  update control.setting_def x set in_profile = (d ->> 'in_profile')::boolean
   where x.business_id = foundation.current_business() and x.code = d ->> 'code';
  return answer;
end;
$$;
revoke all on function control.define_setting_of_profile(jsonb) from public;

-- What the business has set: the values a profile takes along, and the codes of the others with the reason. A value left out
-- is in no answer of this function.
create function control.profile_settings() returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with here as (
    select b.id, (pg_catalog.now() at time zone b.time_zone)::date as today
      from foundation.business b where b.id = foundation.current_business()
  ),
  given as (
    select d.code, d.shape, d.from_a_date, d.in_profile,
           (select v.value from control.setting_value v
             where v.business_id = d.business_id and v.code = d.code and v.valid_from <= here.today
             order by v.valid_from desc, v.seq desc limit 1) as value
      from here join control.setting_def d on d.business_id = here.id
     where exists (select 1 from control.setting_value v where v.business_id = d.business_id and v.code = d.code)
  ),
  judged as (
    select g.code, g.value,
           case when g.in_profile is false then 'its pack says that it is each business''s own'
                when g.from_a_date then 'it changes from a date: this business gives its own, with the first day'
                when g.value is null then 'it has no value yet'
                when g.in_profile then null
                when g.shape ~ '^(account:(money|quantity|boundary)|location|choice:.+|flag|amount|date)$' then null
                else 'a text may be this business''s own, such as a registration number' end as why
      from given g
  )
  select pg_catalog.jsonb_build_object(
    'values', coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('code', code, 'value', value) order by code)
                       filter (where why is null), '[]'::jsonb),
    'left_out', coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('code', code, 'why', why) order by code)
                         filter (where why is not null), '[]'::jsonb))
    from judged
$$;
revoke all on function control.profile_settings() from public;
grant execute on function control.profile_settings() to ledger_app;

-- What each of these settings is called, by code, for the words of a next step: a code no pack here defines has no label.
create function control.setting_labels(codes text[]) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_object_agg(d.code, d.label), '{}')
    from control.setting_def d where d.business_id = foundation.current_business() and d.code = any (codes)
$$;
revoke all on function control.setting_labels(text[]) from public;
grant execute on function control.setting_labels(text[]) to ledger_app;

-- ---------------------------------------------------------------- what a removed pack leaves behind

-- The calculations, rules, measures and saved reports in force that name a field. A pack's removal retires its fields: it left
-- a calculation of its own that named one, which could compute nothing any more, and which a profile carried to a business
-- where it could not even be made.
create function control.names_field(of_type text, name text) returns table (kind text, code text, what text)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with b as (select foundation.current_business() as id),
  -- as a condition or an expression names it, `party.grade`; and as a question's list does, `"party.grade"` or `"grade"`
  named as (select '\m' || of_type || '\.' || name || '\M' as spoken, '"(' || of_type || '\.)?' || name || '"' as listed)
  select 'calculation', c.code, 'calculation ' || c.code from control.calculation c, b
   where c.business_id = b.id and c.valid_to is null and c.record_type = of_type and c.fields ? name
  union
  select 'rule', r.code, 'rule ' || r.code from control.rule r, b, named
   where r.business_id = b.id and r.layer = 'business' and r.retired_event_id is null and r.condition::text ~ named.spoken
  union
  select 'measure', m.code, 'measure ' || m.code from control.report_measure m, b, named
   where m.business_id = b.id and m.origin <> 'core' and m.retired_event_id is null and m.expression ~ named.spoken
  union
  select 'report', s.code, 'saved report ' || s.code from control.saved_report s, b, named
   where s.business_id = b.id and s.retired_event_id is null
     and (s.question::text ~ named.spoken or s.question::text ~ named.listed)
$$;
revoke all on function control.names_field(text, text) from public;

-- 0069's, and a field that something of the business names is in use.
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
    -- what the business made and that names it could not be computed, judged or shown any more (M8)
    select pg_catalog.string_agg(x.what, ', ' order by x.what) into readers from control.names_field(f.record_type, f.name) x
     where not exists (select 1 from control.pack_object m where m.business_id = b and m.retired_event_id is null
                          and m.object_kind = x.kind and m.object_code = x.code);
    if readers is not null then
      return pg_catalog.format('the business''s %s names it', readers);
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

-- calculation.retire: the installer's, when the pack that brought it goes. One that gave a value stays, as its use holds the
-- pack back before this is asked.
create function control.retire_calculation(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  n bigint;
begin
  select pg_catalog.count(*) into n from control.derivation x where x.business_id = b and x.calculation_code = d ->> 'code';
  if n > 0 then
    perform kernel.refuse('calculation.in-use', pg_catalog.jsonb_build_object('code', d ->> 'code', 'values', n),
      pg_catalog.format('the calculation %s has %s value%s posted: it stays', d ->> 'code', n, case when n = 1 then '' else 's' end));
  end if;
  delete from control.calculation c where c.business_id = b and c.code = d ->> 'code';
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no calculation %s', d ->> 'code'));
  end if;
  return pg_catalog.jsonb_build_object('code', d ->> 'code', 'retired', true);
end;
$$;
revoke all on function control.retire_calculation(jsonb) from public;

-- What this business has that names a field no longer there: a pack's removal of before left it. No other business can make
-- it, so a profile leaves it out and says so.
create function control.cannot_be_made() returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(distinct pg_catalog.jsonb_build_object('kind', x.kind, 'code', x.code,
           'why', pg_catalog.format('it names %s.%s, which is retired', f.record_type, f.name))), '[]'::jsonb)
    from foundation.field_def f cross join lateral control.names_field(f.record_type, f.name) x
   where f.business_id = foundation.current_business() and f.status <> 'active'
     and not exists (select 1 from foundation.field_def o where o.business_id = f.business_id
                        and o.record_type = f.record_type and o.name = f.name and o.status = 'active')
$$;
revoke all on function control.cannot_be_made() from public;
grant execute on function control.cannot_be_made() to ledger_app;
