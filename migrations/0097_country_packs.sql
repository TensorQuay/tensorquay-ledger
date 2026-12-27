-- What a country's pack needs of the core (milestone M8, task 7a; design section 26).
-- 1. Who reviewed a pack: the day, and what they looked at, as its file says. A country's pack that names nobody is not
--    reviewed, and pack.list says so (decision 0021).
-- 2. A setting that changes from a date may begin on a day that is past, as long as no paper with tax stands on that day or
--    after it: a business that starts with the ledger today has done its tax one way for years. The reason is the papers, not
--    the date: each keeps the figures it was written with, and a setting that reached back over one would disagree with it.
alter table control.pack add column review jsonb
  check (jsonb_typeof(review) = 'object' and review ?& array['by', 'on', 'scope']);

create function control.begin_reviewed_pack(r jsonb) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
declare
  answer jsonb;
  today date;
begin
  answer := control.begin_pack(r - 'review');
  select (pg_catalog.now() at time zone x.time_zone)::date into today
    from foundation.business x where x.id = foundation.current_business();
  if (r #>> '{review,0,on}')::date > today then
    perform kernel.invalid(pg_catalog.format('pack %s: its review is of %s, a day still to come', r ->> 'code',
                                             r #>> '{review,0,on}'));
  end if;
  -- an upgrade to a version nobody reviewed takes the words of the last one away
  update control.pack p set review = r #> '{review,0}'
   where p.business_id = foundation.current_business() and p.code = r ->> 'code';
  return answer;
end;
$$;
revoke all on function control.begin_reviewed_pack(jsonb) from public;

alter table control.setting_def add column until_used boolean not null default false,
  add check (not until_used or from_a_date);

-- setting.define, 0077's, with the word for it.
create or replace function control.define_setting_of_profile(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  answer jsonb;
  dated boolean := coalesce((d ->> 'from_a_date')::boolean, false);
  while_unused boolean := coalesce((d ->> 'until_used')::boolean, false);
begin
  if coalesce((d ->> 'in_profile')::boolean, false) and dated then
    perform kernel.invalid(pg_catalog.format(
      'setting %s changes from a date: its value is not for another business''s profile', d ->> 'code'));
  end if;
  if while_unused and not dated then
    perform kernel.invalid(pg_catalog.format('setting %s: until_used goes with from_a_date', d ->> 'code'));
  end if;
  answer := control.define_setting(d - 'in_profile' - 'until_used');
  update control.setting_def x
     set in_profile = (d ->> 'in_profile')::boolean, until_used = while_unused
   where x.business_id = foundation.current_business() and x.code = d ->> 'code';
  return answer;
end;
$$;

-- Refused where a paper with tax stands on a day or after it, by the business's clock: a sale, an invoice, a refund, one that
-- was undone too, as its lines stay in the books. An offer is none: it moved nothing.
create function control.setting_not_used(code text, label text, from_day date) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  first record;
begin
  select d.number, (d.effective_at at time zone b.time_zone)::date as day,
         (pg_catalog.max(d.effective_at) over () at time zone b.time_zone)::date + 1 as free into first
    from kernel.document d join foundation.business b on b.id = d.business_id
   where b.id = foundation.current_business() and d.effective_at >= from_day::timestamp at time zone b.time_zone
     and exists (select 1 from kernel.document_line l where l.business_id = d.business_id and l.document_id = d.id
                                                        and l.tax_code is not null)
     and exists (select 1 from kernel.entry e where e.business_id = d.business_id and e.document_id = d.id)
   order by d.effective_at, d.number limit 1;
  if found then
    perform kernel.refuse('setting.used',
      pg_catalog.jsonb_build_object('code', code, 'valid_from', from_day, 'document', first.number, 'day', first.day,
                                    'free_from', first.free),
      pg_catalog.format('%s (%s) can''t change from %s: %s of %s stands already. It can change from %s, the day '
                        'after your last paper', label, code, from_day, first.number, first.day, first.free));
  end if;
end;
$$;
revoke all on function control.setting_not_used(text, text, date) from public;

-- A dated setting said again: the value that holds on that day already, given or by default, with nothing set after it. It changes
-- nothing, so papers that stand don't matter. Null when it would change something.
create function control.holds_already(code text, value text, on_day date) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.jsonb_build_object('code', h.held ->> 'code', 'value', h.held ->> 'value', 'valid_from', h.held -> 'valid_from',
                                       'changed', false)
    from (select control.setting_on(holds_already.code, on_day) as held) h
   where h.held ->> 'value' = holds_already.value
     and not exists (select 1 from control.setting_value v
                      where v.business_id = foundation.current_business() and v.code = holds_already.code and v.valid_from > on_day)
$$;
revoke all on function control.holds_already(text, text, date) from public;

-- setting.set, 0079's, and setting.unset: those that may begin in the past while they aren't used.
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
  held jsonb;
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
    held := control.holds_already(s.code, value, coalesce(from_day, today));
    -- for a day still to come it is written down, unless it was said for that very day: it stands when the value of before is taken back
    if from_day > today and (held ->> 'valid_from')::date is distinct from from_day then
      held := null;
    end if;
    if held is not null then
      return held;
    end if;
    if from_day is null then
      perform kernel.invalid(pg_catalog.format('setting %s changes from a date: valid_from is required', code));
    end if;
    if from_day < today and not s.until_used then
      -- never backwards (SGP-007)
      perform kernel.refuse('setting.backdated', pg_catalog.jsonb_build_object('code', code, 'valid_from', from_day, 'today', today),
        pg_catalog.format('setting %s changes from a date, never backwards: %s is before today, %s', code, from_day, today));
    end if;
    if s.until_used then
      perform control.setting_not_used(s.code, s.label, from_day);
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

create or replace function control.unset_setting(d jsonb) returns jsonb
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
  if s.until_used then
    perform control.setting_not_used(s.code, s.label, from_day); -- the default from a day on is a value as well
  elsif from_day < today then -- a day that is over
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
