-- A setting's value taken back (milestone M8, after 0078). A pack stayed for good once the business, or a profile, had set one of
-- its settings: no command took a value back. Now one more row without a value says so, from its day on: the pack's default
-- holds again, and what held before is still there to read.

alter table control.setting_value alter column value drop not null;
-- a pack that goes leaves its settings only where they have a history; from this day on they are no setting any more
alter table control.setting_def add column retired_on date;

-- Whether a value of the business holds today or will on a later day: of each day's rows the last counts. It answers for the
-- session's own business only.
create function control.setting_in_force(b uuid, code text) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with here as (select (pg_catalog.now() at time zone x.time_zone)::date as today from foundation.business x where x.id = b),
  days as (
    select distinct on (v.valid_from) v.valid_from, v.value
      from control.setting_value v
     where v.business_id = b and b = foundation.current_business() and v.code = setting_in_force.code
     order by v.valid_from, v.seq desc
  )
  select coalesce((select d.value is not null from days d, here where d.valid_from <= here.today order by d.valid_from desc limit 1), false)
      or exists (select 1 from days d, here where d.valid_from > here.today and d.value is not null)
$$;
revoke all on function control.setting_in_force(uuid, text) from public;
-- the guided set-up asks for what nobody has set
grant execute on function control.setting_in_force(uuid, text) to ledger_app;

-- setting.unset: from a day on, never before today; a setting that changes from a date says which. What is set for a later day
-- still comes then, and the answer names it; and it says where there is no default to go back to.
create function control.unset_setting(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := d ->> 'code';
  s control.setting_def;
  today date;
  from_day date;
  held text;
  later date;
begin
  select * into s from control.setting_def x where x.business_id = b and x.code = code and x.retired_on is null;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no setting %s', coalesce(code, '(none)')));
  end if;
  select (pg_catalog.now() at time zone x.time_zone)::date into today from foundation.business x where x.id = b;
  begin
    from_day := (d ->> 'valid_from')::date;
  exception when others then
    perform kernel.invalid(pg_catalog.format('setting %s: valid_from is a date', code));
  end;
  if s.from_a_date and from_day is null then
    perform kernel.invalid(pg_catalog.format('setting %s changes from a date: valid_from is required', code));
  end if;
  from_day := coalesce(from_day, today);
  if from_day < today then -- a day that is over
    perform kernel.refuse('setting.backdated', pg_catalog.jsonb_build_object('code', code, 'valid_from', from_day, 'today', today),
      pg_catalog.format('the value of %s is taken back from a day on, never backwards: %s is before today, %s', code, from_day, today));
  end if;
  select v.value into held from control.setting_value v where v.business_id = b and v.code = code and v.valid_from <= from_day
   order by v.valid_from desc, v.seq desc limit 1;
  if held is null then
    perform kernel.refuse('setting.not-set', pg_catalog.jsonb_build_object('code', code, 'valid_from', from_day),
      pg_catalog.format('%s has no value of the business on %s: there is nothing to take back', code, from_day));
  end if;
  insert into control.setting_value (business_id, code, value, valid_from, event_id)
  values (b, code, null, from_day, kernel.current_event_id());
  perform control.raise_settings_epoch(); -- a value taken back
  select pg_catalog.min(x.valid_from) into later
    from (select distinct on (v.valid_from) v.valid_from, v.value from control.setting_value v
           where v.business_id = b and v.code = code and v.valid_from > from_day order by v.valid_from, v.seq desc) x
   where x.value is not null;
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('code', code, 'value', s.default_value, 'default', true,
                                                                    'valid_from', from_day, 'set_again_from', later,
    'note', case when s.default_value is null then 'it has no default: what needs it is refused until it has a value' end));
end;
$$;
revoke all on function control.unset_setting(jsonb) from public;
grant execute on function control.unset_setting(jsonb) to ledger_app;

-- 0061's: a value taken back does not hold a setting to its shape, and one that another pack brings again is a setting again.
create or replace function control.define_setting(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := d ->> 'code';
  shape text := d ->> 'shape';
  held control.setting_def;
begin
  if coalesce(shape, '') !~ '^(text|flag|date|amount|location|choice:[a-z0-9_]+(\|[a-z0-9_]+)*|account:(money|quantity|boundary))$' then
    perform kernel.invalid(pg_catalog.format(
      'setting %s: a shape is text, flag, date, amount, location, choice:<a|b> or account:<kind>, not %s',
      code, coalesce(shape, '(none)')));
  end if;
  select * into held from control.setting_def x where x.business_id = b and x.code = code for update;
  -- a pack can't make a business's answer wrong
  if found and held.shape <> shape
     and control.setting_in_force(b, code) then
    perform kernel.refuse('setting.shape-in-use', pg_catalog.jsonb_build_object('code', code),
      pg_catalog.format('setting %s has a value of the business: its shape stays %s', code, held.shape));
  end if;
  insert into control.setting_def (business_id, code, label, shape, default_value, from_a_date)
  values (b, code, d ->> 'label', shape, d ->> 'default', coalesce((d ->> 'from_a_date')::boolean, false))
  on conflict on constraint setting_def_pkey do update
    set label = excluded.label, shape = excluded.shape, default_value = excluded.default_value,
        from_a_date = excluded.from_a_date, retired_on = null;
  perform control.raise_settings_epoch(); -- a setting defined
  return pg_catalog.jsonb_build_object('code', code);
end;
$$;

-- 0061's: no setting any more from the day its pack went; what held before is read as it was.
create or replace function control.setting_on(code text, on_day date) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.jsonb_build_object('code', s.code, 'label', s.label, 'shape', s.shape,
           'value', coalesce(v.value, s.default_value), 'valid_from', v.valid_from, 'default', v.value is null)
    from control.setting_def s
    left join lateral (select x.value, x.valid_from from control.setting_value x
                        where x.business_id = s.business_id and x.code = s.code and x.valid_from <= on_day
                        order by x.valid_from desc, x.seq desc limit 1) v on true
   where s.business_id = foundation.current_business() and s.code = setting_on.code
     and (s.retired_on is null or on_day < s.retired_on)
$$;

-- 0061's: one that went with its pack takes no value.
create or replace function control.set_setting(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := d ->> 'code';
  value text := d ->> 'value';
  s control.setting_def;
  today date;
  from_day date;
  kind text;
begin
  select * into s from control.setting_def x where x.business_id = b and x.code = code and x.retired_on is null; -- one that went with its pack is none
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no setting %s', coalesce(code, '(none)')));
  end if;
  if value is null then
    perform kernel.invalid(pg_catalog.format('setting %s: a value is required', code));
  end if;
  select (pg_catalog.now() at time zone x.time_zone)::date into today from foundation.business x where x.id = b;
  begin
    from_day := (d ->> 'valid_from')::date;
  exception when others then
    perform kernel.invalid(pg_catalog.format('setting %s: valid_from is a date', code));
  end;
  if s.from_a_date then
    if from_day is null then
      perform kernel.invalid(pg_catalog.format('setting %s changes from a date: valid_from is required', code));
    end if;
    -- never backwards (SGP-007)
    if from_day < today then
      perform kernel.refuse('setting.backdated', pg_catalog.jsonb_build_object('code', code, 'valid_from', from_day, 'today', today),
        pg_catalog.format('setting %s changes from a date, never backwards: %s is before today, %s', code, from_day, today));
    end if;
  else
    from_day := coalesce(from_day, today);
  end if;
  -- the value is what the shape says
  if s.shape like 'account:%' then
    select a.kind into kind from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(value);
    if kind is distinct from pg_catalog.split_part(s.shape, ':', 2) then
      perform kernel.invalid(pg_catalog.format('setting %s takes a %s account: %s is %s', code,
        pg_catalog.split_part(s.shape, ':', 2), value,
        case when kind is null then 'not an account' else pg_catalog.format('a %s account', kind) end));
    end if;
  elsif s.shape = 'location' then
    if not exists (select 1 from kernel.account a where a.business_id = b and a.kind = 'quantity'
                                                     and pg_catalog.upper(a.code) = pg_catalog.upper(value)) then
      perform kernel.invalid(pg_catalog.format('setting %s takes a location: %s is not one', code, value));
    end if;
  elsif s.shape like 'choice:%' then
    if not value = any (pg_catalog.string_to_array(pg_catalog.substr(s.shape, 8), '|')) then
      perform kernel.invalid(pg_catalog.format('setting %s is one of %s: %s is not one of them', code,
        pg_catalog.replace(pg_catalog.substr(s.shape, 8), '|', ', '), value));
    end if;
  elsif s.shape = 'flag' then
    if value not in ('true', 'false') then
      perform kernel.invalid(pg_catalog.format('setting %s is true or false, not %s', code, value));
    end if;
  elsif s.shape = 'date' then
    begin
      perform value::date;
    exception when others then
      perform kernel.invalid(pg_catalog.format('setting %s is a date, not %s', code, value));
    end;
  elsif s.shape = 'amount' then
    if value !~ '^-?[0-9]+(\.[0-9]+)?$' then
      perform kernel.invalid(pg_catalog.format('setting %s is an amount, not %s', code, value));
    end if;
  end if;
  insert into control.setting_value (business_id, code, value, valid_from, event_id)
  values (b, code, value, from_day, ev);
  perform control.raise_settings_epoch(); -- a value set
  return pg_catalog.jsonb_build_object('code', code, 'value', value, 'valid_from', from_day);
end;
$$;

-- 0061's: refused while a value of the business holds or will, not for one that was taken back.
create or replace function control.retire_setting(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := d ->> 'code';
begin
  if control.setting_in_force(b, code) then
    perform kernel.refuse('setting.in-use', pg_catalog.jsonb_build_object('code', code),
      pg_catalog.format('the business has set setting %s: it stays', code));
  end if;
  -- values that were taken back are its history, and say what held on each day: the setting stays with them, retired
  if exists (select 1 from control.setting_value v where v.business_id = b and v.code = code) then
    update control.setting_def x set retired_on = (select (pg_catalog.now() at time zone z.time_zone)::date from foundation.business z where z.id = b)
     where x.business_id = b and x.code = code;
  else
    delete from control.setting_def x where x.business_id = b and x.code = code;
  end if;
  perform control.raise_settings_epoch(); -- a setting retired
  return pg_catalog.jsonb_build_object('code', code, 'retired', true);
end;
$$;

-- 0077's: a value taken back is no value of the business.
create or replace function control.profile_settings() returns jsonb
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
     where d.retired_on is null and control.setting_in_force(d.business_id, d.code)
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

-- 0077's: a setting holds its pack while a value of the business holds or will, and the refusal says how to take it back.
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
    return case when control.setting_in_force(b, code)
                then pg_catalog.format('the business has set its own value; to take it back: tql setting unset --code %s', code) end;
  end if;
  return null;
end;
$$;

-- 0075's: a value taken back is not there.
create or replace function control.there(asked jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with wanted as (
    select w.value ->> 'kind' as kind, w.value ->> 'code' as code from pg_catalog.jsonb_array_elements(asked) w
  ),
  found as (
    select w.kind, a.code,
           pg_catalog.jsonb_build_object('kind', a.kind, 'currency', a.currency, 'values_stock', a.valued_by_variant,
                                         'cost_account', c.code) as must,
           pg_catalog.jsonb_build_object('name', a.name, 'allow_negative', a.allow_negative, 'unit', u.code) as own
      from wanted w
      join kernel.account a on a.business_id = foundation.current_business()
                           and pg_catalog.upper(a.code) = pg_catalog.upper(w.code)
      left join kernel.account c on c.business_id = a.business_id and c.id = a.cost_account_id
      left join foundation.org_unit u on u.business_id = a.business_id and u.id = a.org_unit_id
     where w.kind = 'account'
    union all
    select w.kind, u.code, pg_catalog.jsonb_build_object('under', p.code), pg_catalog.jsonb_build_object('name', u.name)
      from wanted w
      join foundation.org_unit u on u.business_id = foundation.current_business()
                                and pg_catalog.upper(u.code) = pg_catalog.upper(w.code) and u.status = 'open'
      left join foundation.org_unit p on p.business_id = u.business_id and p.id = u.parent_id
     where w.kind = 'unit'
    union all
    select w.kind, r.code, pg_catalog.jsonb_build_object('for_kind', r.for_kind), pg_catalog.jsonb_build_object('name', r.name)
      from wanted w
      join control.role r on r.business_id = foundation.current_business() and r.code = w.code
     where w.kind = 'role'
    union all
    select w.kind, w.code, '{}'::jsonb,
           pg_catalog.jsonb_build_object('scope', p.scope_kind, 'propose', p.propose, 'limits', p.limits,
                                         'allowed_inputs', p.allowed_inputs)
      from wanted w
      join control.permission p on p.business_id = foundation.current_business()
                               and p.role_code || '/' || p.resource = w.code
     where w.kind = 'permission'
    union all
    -- a setting somebody has set; one that only has its default is not
    select w.kind, w.code, '{}'::jsonb, pg_catalog.jsonb_build_object('value', v.value)
      from wanted w
      join lateral (select x.value from control.setting_value x
                     where x.business_id = foundation.current_business() and x.code = w.code
                     order by x.seq desc limit 1) v on v.value is not null
     where w.kind = 'setting_value'
  )
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('kind', kind, 'code', code, 'must', must, 'own', own)),
                  '[]'::jsonb) from found
$$;

-- 0077's: a setting that went with its pack has no label.
create or replace function control.setting_labels(codes text[]) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_object_agg(d.code, d.label), '{}')
    from control.setting_def d where d.business_id = foundation.current_business() and d.code = any (codes) and d.retired_on is null
$$;
