-- M5, task 8: rate tables and calculations (design m5-dictionary-rules-calculations.md, sections 5.2, 5.4, 6.6, 8.2,
-- 8.3 and "Task 8 in detail"). A field's time; rate tables whose rows never overlap; calculations in versions, which
-- read only what they declare; a value posted as an entry, with the derivation of where it came from.

-- a field's time (section 6.6): a value from a date (a grade), or a fact about the record (a join date)
alter table foundation.field_def add column time_kind text not null default 'effective'
  check (time_kind in ('effective', 'fact'));

create function kernel.set_field_time(d jsonb) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  f foundation.field_def := kernel.field_named(b, d ->> 'record_type', coalesce(d ->> 'new_name', d ->> 'name'));
begin
  if f.id is null or not (d ? 'time_kind') then
    return;
  end if;
  if d ->> 'time_kind' not in ('effective', 'fact') then
    perform kernel.invalid(pg_catalog.format('field %s: the time is effective or fact, not %s', f.name, d ->> 'time_kind'));
  end if;
  update foundation.field_def x set time_kind = d ->> 'time_kind' where x.business_id = b and x.id = f.id;
end;
$$;

-- task 5's wrappers, now with the field's time too
create or replace function kernel.define_field(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  added jsonb := kernel.add_field(d);
begin
  perform kernel.set_field_access(d);
  perform kernel.set_field_time(d);
  return added;
end;
$$;

create or replace function kernel.change_field(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  changed jsonb := kernel.update_field(d);
begin
  perform kernel.set_field_access(d);
  perform kernel.set_field_time(d);
  return changed;
end;
$$;

create table control.rate_table (
  business_id       uuid not null references foundation.business (id),
  code              text not null check (code ~ '^[a-z][a-z0-9_]{0,40}$'),
  name              text not null,
  keys              jsonb not null check (jsonb_typeof(keys) = 'array'),
  "values"          jsonb not null check (jsonb_typeof("values") = 'array'),
  created_event_id  uuid not null,
  primary key (business_id, code),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id) deferrable initially deferred
);

create table control.rate_row (
  business_id       uuid not null,
  id                uuid not null default uuidv7(),
  table_code        text not null,
  keys              jsonb not null check (jsonb_typeof(keys) = 'array'),
  "values"          jsonb not null check (jsonb_typeof("values") = 'object'),
  valid_from        date not null,
  valid_to          date,
  created_event_id  uuid not null,
  closed_event_id   uuid,
  primary key (business_id, id),
  foreign key (business_id, table_code) references control.rate_table (business_id, code),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id) deferrable initially deferred,
  check (valid_to is null or valid_to >= valid_from)
);
create index rate_row_of_keys on control.rate_row (business_id, table_code, keys);

create table control.calculation (
  business_id       uuid not null references foundation.business (id),
  code              text not null check (code ~ '^[a-z][a-z0-9_]{0,40}$'),
  version           integer not null check (version >= 1),
  formula           text not null,
  record_type       text not null check (record_type = 'party'),
  fields            jsonb not null check (jsonb_typeof(fields) = 'array'),
  tables            jsonb not null check (jsonb_typeof(tables) = 'array'),
  period            text not null check (period in ('year')),
  output_scale      integer not null check (output_scale between 0 and 4),
  on_input_change   text not null check (on_input_change in ('adjust', 'keep', 'flag')),
  valid_from        date not null,
  valid_to          date,
  created_event_id  uuid not null,
  primary key (business_id, code, version),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id) deferrable initially deferred
);

-- each value a calculation gave, and what it read
create table control.derivation (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  calculation_code  text not null,
  version           integer not null,
  party_id          uuid not null,
  as_of             date not null,
  value             text not null,
  -- what it posted (to, from, sku), so that an adjustment posts between the same accounts (task 9)
  posting           jsonb not null check (jsonb_typeof(posting) = 'object'),
  -- the values it read (the record's fields, the period, the day, each row's values), so that explain shows them
  inputs            jsonb not null check (jsonb_typeof(inputs) = 'object'),
  adjusts_id        uuid,
  cause_event_id    uuid,
  created_event_id  uuid not null,
  primary key (business_id, id),
  foreign key (business_id, calculation_code, version) references control.calculation (business_id, code, version),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id) deferrable initially deferred
);

create table control.derivation_read (
  business_id     uuid not null,
  derivation_id   uuid not null,
  source_kind     text not null check (source_kind in ('party_version', 'rate_row')),
  source_id       uuid not null,
  source_version  integer,
  primary key (business_id, derivation_id, source_kind, source_id),
  foreign key (business_id, derivation_id) references control.derivation (business_id, id)
);
-- a change to a source finds every value that read it (task 9)
create index derivation_read_by_source on control.derivation_read (business_id, source_kind, source_id);

-- history is added to: a rate row only ever closes, a derivation never changes
create trigger derivation_unchangeable before update or delete or truncate on control.derivation
  for each statement execute function kernel.refuse_change();
create trigger derivation_read_unchangeable before update or delete or truncate on control.derivation_read
  for each statement execute function kernel.refuse_change();

-- Two rows of one table and the same keys never cover the same day (CAL-009): checked again after every write, so
-- no path writes an overlap.
create function control.rate_rows_apart() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if exists (select 1 from control.rate_row o
              where o.business_id = new.business_id and o.table_code = new.table_code and o.keys = new.keys
                and o.id <> new.id
                and pg_catalog.daterange(o.valid_from, o.valid_to, '[]') && pg_catalog.daterange(new.valid_from, new.valid_to, '[]')) then
    perform kernel.refuse('raterow.overlap',
      pg_catalog.jsonb_build_object('table', new.table_code, 'keys', new.keys, 'valid_from', new.valid_from),
      pg_catalog.format('two rows of %s for %s would cover the same day', new.table_code, new.keys::text));
  end if;
  return null;
end;
$$;
create constraint trigger rate_rows_apart after insert or update on control.rate_row
  deferrable initially immediate for each row execute function control.rate_rows_apart();

-- A value as a column of its type keeps it: text, a number written as a string, a date. Why not, or null.
create function control.misfit(kind text, v jsonb) returns text
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if pg_catalog.jsonb_typeof(v) <> 'string' or pg_catalog.btrim(v #>> '{}') = '' then
    return 'is written as text';
  end if;
  if kind = 'number' and (v #>> '{}') !~ '^-?[0-9]+(\.[0-9]+)?$' then
    return pg_catalog.format('takes a number, not %s', v #>> '{}');
  end if;
  if kind = 'date' then
    begin
      perform (v #>> '{}')::date;
    exception when others then
      return pg_catalog.format('takes a day written YYYY-MM-DD, not %s', v #>> '{}');
    end;
  end if;
  return null;
end;
$$;

-- named types {name: type} as an array of {name, type}, by name
create function control.columns(named jsonb, what text) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
declare
  name text;
  kind text;
  found jsonb := '[]'::jsonb;
begin
  if pg_catalog.jsonb_typeof(named) is distinct from 'object' or named = '{}'::jsonb then
    perform kernel.invalid(pg_catalog.format('a rate table needs its %s, each a name and a type', what));
  end if;
  for name, kind in select k, v from pg_catalog.jsonb_each_text(named) x (k, v) order by k loop
    if name !~ '^[a-z][a-z0-9_]{0,40}$' or kind not in ('text', 'number', 'date') then
      perform kernel.invalid(pg_catalog.format(
        'the %s %s: a name is lower-case letters, digits and underscores; a type is text, number or date', what, name));
    end if;
    found := found || pg_catalog.jsonb_build_object('name', name, 'type', kind);
  end loop;
  return found;
end;
$$;

-- `ratetable.define`
create function control.define_rate_table(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := d ->> 'code';
begin
  if coalesce(code, '') !~ '^[a-z][a-z0-9_]{0,40}$' or coalesce(d ->> 'name', '') = '' then
    perform kernel.invalid('a rate table needs a code (lower-case letters, digits and underscores) and a name');
  end if;
  if exists (select 1 from control.rate_table t where t.business_id = b and t.code = code) then
    perform kernel.refuse('ratetable.code-unique', pg_catalog.jsonb_build_object('table', code),
      pg_catalog.format('there is a rate table %s already', code));
  end if;
  insert into control.rate_table (business_id, code, name, keys, "values", created_event_id)
  values (b, code, d ->> 'name', control.columns(d -> 'keys', 'keys'), control.columns(d -> 'values', 'values'), ev);
  return pg_catalog.jsonb_build_object('kind', 'rate_table', 'code', code);
end;
$$;

-- `raterow.set`: a row of a table from a date. An open row of the same keys that began earlier is closed the day
-- before; one that would overlap another is refused (CAL-009).
create function control.set_rate_row(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  t control.rate_table;
  column_ jsonb;
  key_values jsonb := '[]'::jsonb;
  why text;
  from_day date;
  to_day date;
  new_id uuid;
begin
  select x.* into t from control.rate_table x where x.business_id = b and x.code = d ->> 'table' for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no rate table %s', d ->> 'table'));
  end if;
  begin
    from_day := (d ->> 'valid_from')::date;
    to_day := (d ->> 'valid_to')::date;
  exception when others then
    perform kernel.invalid('a row is valid from a day and, if it ends, to a day, written YYYY-MM-DD');
  end;
  if from_day is null then
    perform kernel.invalid('a row is valid from a day');
  end if;
  if (select pg_catalog.count(*) from pg_catalog.jsonb_object_keys(coalesce(d -> 'keys', '{}'::jsonb)))
       <> pg_catalog.jsonb_array_length(t.keys)
     or (select pg_catalog.count(*) from pg_catalog.jsonb_object_keys(coalesce(d -> 'values', '{}'::jsonb)))
       <> pg_catalog.jsonb_array_length(t."values") then
    perform kernel.invalid(pg_catalog.format('a row of %s gives its keys %s and its values %s', t.code,
      (select pg_catalog.string_agg(c ->> 'name', ', ') from pg_catalog.jsonb_array_elements(t.keys) c),
      (select pg_catalog.string_agg(c ->> 'name', ', ') from pg_catalog.jsonb_array_elements(t."values") c)));
  end if;
  for column_ in select * from pg_catalog.jsonb_array_elements(t.keys) loop
    why := control.misfit(column_ ->> 'type', d -> 'keys' -> (column_ ->> 'name'));
    if why is not null then
      perform kernel.invalid(pg_catalog.format('the key %s of %s %s', column_ ->> 'name', t.code, why));
    end if;
    key_values := key_values || pg_catalog.jsonb_build_array(d -> 'keys' -> (column_ ->> 'name'));
  end loop;
  for column_ in select * from pg_catalog.jsonb_array_elements(t."values") loop
    why := control.misfit(column_ ->> 'type', d -> 'values' -> (column_ ->> 'name'));
    if why is not null then
      perform kernel.invalid(pg_catalog.format('the value %s of %s %s', column_ ->> 'name', t.code, why));
    end if;
  end loop;
  -- the open row of these keys that began earlier ends the day before this one begins
  update control.rate_row r set valid_to = from_day - 1, closed_event_id = ev
   where r.business_id = b and r.table_code = t.code and r.keys = key_values and r.valid_to is null
     and r.valid_from < from_day;
  insert into control.rate_row (business_id, table_code, keys, "values", valid_from, valid_to, created_event_id)
  values (b, t.code, key_values, d -> 'values', from_day, to_day, ev)
  returning id into new_id;
  return pg_catalog.jsonb_build_object('kind', 'rate_row', 'table', t.code, 'keys', key_values,
                                       'valid_from', from_day, 'id', new_id);
end;
$$;

-- `raterow.find`: the row of a table and keys on a day, or nothing.
create function control.find_rate_row(d jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce((
    select pg_catalog.jsonb_build_object('id', r.id, 'table', r.table_code, 'keys', r.keys, 'values', r."values",
                                         'valid_from', r.valid_from, 'valid_to', r.valid_to)
      from control.rate_row r
      join control.rate_table t on t.business_id = r.business_id and t.code = r.table_code
     where r.business_id = foundation.current_business() and r.table_code = d ->> 'table'
       and r.keys = (select coalesce(pg_catalog.jsonb_agg(d -> 'keys' -> (c ->> 'name') order by c ->> 'name'), '[]'::jsonb)
                       from pg_catalog.jsonb_array_elements(t.keys) c)
       and r.valid_from <= (d ->> 'on')::date and (r.valid_to is null or r.valid_to >= (d ->> 'on')::date)), 'null'::jsonb)
$$;

-- `calculation.define`: a version of a calculation from a date, as the gate checked it reads only what it declares.
-- The version before ends the day before (CAL-013).
create function control.define_calculation(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := d ->> 'code';
  from_day date := (d ->> 'valid_from')::date;
  previous control.calculation;
  next_version integer;
begin
  if coalesce(code, '') !~ '^[a-z][a-z0-9_]{0,40}$' or coalesce(d ->> 'formula', '') = '' or from_day is null then
    perform kernel.invalid('a calculation needs a code (lower-case letters, digits and underscores), a formula and the day it starts');
  end if;
  select x.* into previous from control.calculation x
   where x.business_id = b and x.code = code order by x.version desc limit 1 for update;
  if found and previous.valid_from >= from_day then
    perform kernel.invalid(pg_catalog.format(
      'version %s of %s starts on %s: a new version starts after it', previous.version, code, previous.valid_from));
  end if;
  next_version := coalesce(previous.version, 0) + 1;
  if found then
    update control.calculation x set valid_to = from_day - 1
     where x.business_id = b and x.code = code and x.version = previous.version and x.valid_to is null;
  end if;
  insert into control.calculation (business_id, code, version, formula, record_type, fields, tables, period,
                                   output_scale, on_input_change, valid_from, created_event_id)
  values (b, code, next_version, d ->> 'formula', coalesce(d ->> 'record_type', 'party'),
          coalesce(d -> 'fields', '[]'::jsonb), coalesce(d -> 'tables', '[]'::jsonb), coalesce(d ->> 'period', 'year'),
          coalesce((d ->> 'output_scale')::integer, 0), coalesce(d ->> 'on_input_change', 'adjust'), from_day, ev);
  return pg_catalog.jsonb_build_object('kind', 'calculation', 'code', code, 'version', next_version);
end;
$$;

-- What a calculation's check needs: the types of the fields and tables it names (task 8).
create function control.calculation_schema(d jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.jsonb_build_object(
    'fields', coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('name', f.name, 'data_type', f.data_type,
                                                                                  'scale', f.scale, 'currency', f.currency))
                          from foundation.field_def f
                         where f.business_id = foundation.current_business() and f.record_type = coalesce(d ->> 'record_type', 'party')
                           and f.status = 'active' and f.origin <> 'core'
                           and f.name in (select pg_catalog.jsonb_array_elements_text(coalesce(d -> 'fields', '[]'::jsonb)))), '[]'::jsonb),
    'tables', coalesce((select pg_catalog.jsonb_object_agg(t.code, pg_catalog.jsonb_build_object('keys', t.keys, 'values', t."values"))
                          from control.rate_table t
                         where t.business_id = foundation.current_business()
                           and t.code in (select pg_catalog.jsonb_array_elements_text(coalesce(d -> 'tables', '[]'::jsonb)))), '{}'::jsonb))
$$;

-- What `calculation.post` reads, as of a day, for one party: the version in force; the party's version in force then;
-- each declared field's value, an effective one from that version and a fact from the latest (section 6.6); the
-- declared tables and their rows in force that day; and the start of that day in the business's time.
create function control.calculation_context(d jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  as_of date := (d ->> 'as_of')::date;
  zone text;
  c control.calculation;
  party_id uuid;
  party_code text;
  then_version integer;
  latest_version integer;
  then_custom jsonb;
  latest_custom jsonb;
  record_ jsonb := '{}'::jsonb;
  f record;
begin
  select z.time_zone into zone from foundation.business z where z.id = b;
  select x.* into c from control.calculation x
   where x.business_id = b and x.code = d ->> 'calculation' and x.valid_from <= as_of
     and (x.valid_to is null or x.valid_to >= as_of);
  if not found then
    perform kernel.invalid(pg_catalog.format('no version of %s is in force on %s', d ->> 'calculation', as_of));
  end if;
  select p.id, p.code into party_id, party_code from kernel.party p
   where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(d ->> 'for');
  if party_id is null then
    perform kernel.invalid(pg_catalog.format('there is no party %s', d ->> 'for'));
  end if;
  -- in force on the day: at its start, in the business's time (a version never takes effect before the one it
  -- follows, so the latest of those is the one)
  select pg_catalog.max(v.version) into then_version from kernel.party_version v
   where v.business_id = b and v.party_id = party_id
     and v.valid_from <= (as_of::timestamp at time zone zone);
  select pg_catalog.max(v.version) into latest_version from kernel.party_version v
   where v.business_id = b and v.party_id = party_id;
  if then_version is null then
    perform kernel.invalid(pg_catalog.format('the party %s did not exist yet on %s', d ->> 'for', as_of));
  end if;
  select r.custom into then_custom from kernel.record_custom r
   where r.business_id = b and r.kind = 'party' and r.record_id = party_id and r.version <= then_version
   order by r.version desc limit 1;
  select r.custom into latest_custom from kernel.record_custom r
   where r.business_id = b and r.kind = 'party' and r.record_id = party_id
   order by r.version desc limit 1;
  for f in select x.name, x.slot, x.time_kind from foundation.field_def x
            where x.business_id = b and x.record_type = 'party' and x.origin <> 'core'
              and x.name in (select pg_catalog.jsonb_array_elements_text(c.fields)) loop
    if f.time_kind = 'fact' then
      if latest_custom ? f.slot then
        record_ := record_ || pg_catalog.jsonb_build_object(f.name, latest_custom -> f.slot);
      end if;
    elsif then_custom ? f.slot then
      record_ := record_ || pg_catalog.jsonb_build_object(f.name, then_custom -> f.slot);
    end if;
  end loop;
  return pg_catalog.jsonb_build_object(
    'calculation', pg_catalog.jsonb_build_object('code', c.code, 'version', c.version, 'formula', c.formula,
                                                 'fields', c.fields, 'tables', c.tables, 'period', c.period,
                                                 'output_scale', c.output_scale),
    'as_of', as_of,
    'party', pg_catalog.jsonb_build_object('id', party_id, 'code', party_code, 'version_then', then_version,
                                           'latest_version', latest_version),
    'record', record_,
    'schema', control.calculation_schema(pg_catalog.jsonb_build_object('record_type', c.record_type, 'fields', c.fields,
                                                                        'tables', c.tables)),
    'rows', coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('id', r.id, 'table', r.table_code,
                                                  'keys', r.keys, 'values', r."values", 'valid_from', r.valid_from))
                        from control.rate_row r
                       where r.business_id = b and r.table_code in (select pg_catalog.jsonb_array_elements_text(c.tables))
                         and r.valid_from <= as_of and (r.valid_to is null or r.valid_to >= as_of)), '[]'::jsonb),
    -- the start of that day in the business's time, as an instant in UTC
    'effective_at', pg_catalog.to_char((as_of::timestamp at time zone zone) at time zone 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'));
end;
$$;

-- The derivation of a value just posted, in this event: the calculation and version, the party, the day, the value,
-- what it posted, the values it read, and each party version and rate row it read.
create function control.record_derivation(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  new_id uuid;
  source jsonb;
begin
  insert into control.derivation (business_id, calculation_code, version, party_id, as_of, value, posting, inputs,
                                  created_event_id)
  values (b, d ->> 'calculation', (d ->> 'version')::integer, (d ->> 'party_id')::uuid, (d ->> 'as_of')::date,
          d ->> 'value', d -> 'posting', d -> 'inputs', ev)
  returning id into new_id;
  for source in select * from pg_catalog.jsonb_array_elements(coalesce(d -> 'reads', '[]'::jsonb)) loop
    insert into control.derivation_read (business_id, derivation_id, source_kind, source_id, source_version)
    values (b, new_id, source ->> 'kind', (source ->> 'id')::uuid, (source ->> 'version')::integer);
  end loop;
  return pg_catalog.jsonb_build_object('derivation', new_id);
end;
$$;

grant execute on function control.define_rate_table(jsonb) to ledger_app;
grant execute on function control.set_rate_row(jsonb) to ledger_app;
grant execute on function control.find_rate_row(jsonb) to ledger_app;
grant execute on function control.define_calculation(jsonb) to ledger_app;
grant execute on function control.calculation_schema(jsonb) to ledger_app;
grant execute on function control.calculation_context(jsonb) to ledger_app;
grant execute on function control.record_derivation(jsonb) to ledger_app;
