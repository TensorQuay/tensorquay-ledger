-- M5, task 4: the data dictionary (design m5-dictionary-rules-calculations.md, section 5 and "Task 4 in detail").
-- A business adds fields of its own to items, parties and journal lines. Each field has a slot (f1, f2, ...), never
-- reused; its values are kept by slot, so a rename touches no value. Custom values live beside their record version or
-- line, in tables that are only ever added to, as the lines themselves are.

create table foundation.field_def (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  slot              text check (slot ~ '^f[1-9][0-9]*$'),
  record_type       text not null check (record_type in ('item', 'party', 'line')),
  name              text not null check (name ~ '^[a-z][a-z0-9_]{0,40}$'),
  data_type         text not null check (data_type in ('core', 'text', 'whole', 'decimal', 'money', 'date', 'yes_no', 'choice')),
  scale             integer check (scale between 0 and 4),
  currency          text check (currency ~ '^[A-Z]{3}$'),
  required          boolean not null default false,
  default_value     jsonb,
  allowed_values    jsonb not null default '[]'::jsonb check (jsonb_typeof(allowed_values) = 'array'),
  field_class       text not null default 'internal' check (field_class in ('public', 'internal', 'personal', 'cost', 'bank')),
  editable_by       jsonb not null default '[]'::jsonb check (jsonb_typeof(editable_by) = 'array'),
  origin            text not null check (origin in ('core', 'pack', 'business')),
  status            text not null default 'active' check (status in ('active', 'retired')),
  version           integer not null default 1,
  created_event_id  uuid,
  primary key (business_id, id),
  unique (business_id, slot),
  -- a core field is a column of the record itself: it has no slot; every other field has one
  check ((origin = 'core') = (slot is null)),
  check ((origin = 'core') = (data_type = 'core'))
);
-- one live field of a name for each record type
create unique index field_def_live_name on foundation.field_def (business_id, record_type, name) where status = 'active';

create table foundation.field_name (
  business_id     uuid not null,
  field_id        uuid not null,
  name            text not null,
  from_event_id   uuid,
  ended_event_id  uuid,
  primary key (business_id, field_id, name),
  foreign key (business_id, field_id) references foundation.field_def (business_id, id)
);

-- bumped by every field.* command; the gate reads it with the access epoch and keeps its definitions while it stays
create table foundation.dictionary_epoch (
  business_id  uuid primary key references foundation.business (id),
  value        bigint not null default 0
);

-- the values of the business's fields, by slot, for one version of an item or a party
create table kernel.record_custom (
  business_id       uuid not null references foundation.business (id),
  kind              text not null check (kind in ('item', 'party')),
  record_id         uuid not null,
  version           integer not null check (version >= 1),
  custom            jsonb not null check (jsonb_typeof(custom) = 'object'),
  created_event_id  uuid not null,
  primary key (business_id, kind, record_id, version),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id)
    deferrable initially deferred
);

-- the values of the business's fields, by slot, for one line of a journal's entry
create table kernel.line_custom (
  business_id       uuid not null,
  entry_id          uuid not null,
  line_no           integer not null,
  custom            jsonb not null check (jsonb_typeof(custom) = 'object'),
  created_event_id  uuid not null,
  primary key (business_id, entry_id, line_no),
  foreign key (business_id, entry_id, line_no) references kernel.entry_line (business_id, entry_id, line_no),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id)
    deferrable initially deferred
);

create trigger record_custom_unchangeable before update or delete or truncate on kernel.record_custom
  for each statement execute function kernel.refuse_change();
create trigger line_custom_unchangeable before update or delete or truncate on kernel.line_custom
  for each statement execute function kernel.refuse_change();

-- a line's values are seen as its line is (M3, task 5)
alter table kernel.line_custom enable row level security;
create policy line_custom_in_scope on kernel.line_custom for select to ledger_app
  using (foundation.session_business_is(business_id)
         and exists (select 1 from kernel.entry e where e.business_id = line_custom.business_id and e.id = line_custom.entry_id));

-- The core fields of a business: the inputs of each record's own commands. No field of the business's own may take
-- one of these names, and none of them can be renamed, retired or changed (DIC-003).
create function kernel.ship_core_fields(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into foundation.field_def (business_id, record_type, name, data_type, origin)
  select b, c.record_type, c.name, 'core', 'core'
    from (values ('item', 'code'), ('item', 'name'), ('item', 'kind'), ('item', 'variants'), ('item', 'unit'),
                 ('item', 'effective_at'),
                 ('party', 'code'), ('party', 'kind'), ('party', 'name'), ('party', 'roles'), ('party', 'phone'),
                 ('party', 'email'), ('party', 'effective_at'),
                 ('line', 'account'), ('line', 'sku'), ('line', 'quantity'), ('line', 'amount_minor'),
                 ('line', 'currency'), ('line', 'party'), ('line', 'unit'), ('line', 'dims')) as c (record_type, name)
   where not exists (select 1 from foundation.field_def f
                      where f.business_id = b and f.record_type = c.record_type and f.name = c.name and f.origin = 'core');
  insert into foundation.dictionary_epoch (business_id, value) values (b, 0) on conflict (business_id) do nothing;
$$;

create function kernel.business_gets_core_fields() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  perform kernel.ship_core_fields(new.id);
  return null;
end;
$$;
create trigger business_gets_core_fields after insert on foundation.business
  for each row execute function kernel.business_gets_core_fields();

select kernel.ship_core_fields(b.id) from foundation.business b;

-- The dictionary changed: the gate reads its definitions again. The row is locked until the command ends, so two
-- field commands of one business take their slots one after the other.
create function kernel.raise_dictionary_epoch() returns void
language sql
set search_path = pg_catalog, pg_temp
as $$ update foundation.dictionary_epoch set value = value + 1 where business_id = foundation.current_business() $$;

-- A live (or any) field of a record type by name, locked for the command.
create function kernel.field_named(b uuid, record_type text, name text) returns foundation.field_def
language sql
set search_path = pg_catalog, pg_temp
as $$
  -- by position: in a SQL function a column's name would win over a parameter's
  select f.* from foundation.field_def f
   where f.business_id = $1 and f.record_type = $2 and f.name = $3
   order by (f.status = 'active') desc, f.version desc
   limit 1
   for update
$$;

-- A value written as text (a default), as the field's type keeps it.
create function kernel.field_value(data_type text, written text) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if written is null then
    return null;
  end if;
  if data_type = 'whole' and written ~ '^-?[0-9]{1,18}$' then
    return pg_catalog.to_jsonb(written::bigint);
  end if;
  if data_type = 'yes_no' and written in ('true', 'false') then
    return pg_catalog.to_jsonb(written::boolean);
  end if;
  return pg_catalog.to_jsonb(written);
end;
$$;

-- Why a value does not fit a field, or null when it does.
create function kernel.field_misfit(f foundation.field_def, v jsonb) returns text
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
declare
  t text := pg_catalog.jsonb_typeof(v);
  s text := v #>> '{}';
  places integer;
begin
  if f.data_type = 'text' and t = 'string' and pg_catalog.length(pg_catalog.btrim(s)) > 0 then
    return null;
  elsif f.data_type = 'whole' and t = 'number' and s ~ '^-?[0-9]+$' then
    return null;
  elsif f.data_type in ('decimal', 'money') and t = 'string' and s ~ '^-?[0-9]+(\.[0-9]+)?$' then
    places := coalesce(pg_catalog.length(pg_catalog.split_part(s, '.', 2)), 0);
    if places <= coalesce(f.scale, 2) then
      return null;
    end if;
    return pg_catalog.format('%s takes at most %s decimal places, not %s', f.name, coalesce(f.scale, 2), s);
  elsif f.data_type = 'date' and t = 'string' and s ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}$' then
    begin
      perform s::date;
      return null;
    exception when others then
      return pg_catalog.format('%s takes a day written YYYY-MM-DD, not %s', f.name, s);
    end;
  elsif f.data_type = 'yes_no' and t = 'boolean' then
    return null;
  elsif f.data_type = 'choice' and t = 'string' and f.allowed_values ? s then
    return null;
  elsif f.data_type = 'choice' then
    return pg_catalog.format('%s takes %s, not %s', f.name,
      (select pg_catalog.string_agg(a, ' or ') from pg_catalog.jsonb_array_elements_text(f.allowed_values) a), v::text);
  end if;
  return pg_catalog.format('%s takes %s, not %s', f.name,
    case f.data_type when 'text' then 'text' when 'whole' then 'a whole number' when 'decimal' then 'a decimal number'
                     when 'money' then 'an amount of ' || coalesce(f.currency, 'money') when 'date' then 'a day'
                     when 'yes_no' then 'true or false' else f.data_type end, v::text);
end;
$$;

-- A field's definition from a command's inputs, checked: its type and what the type needs, and its default.
create function kernel.field_checked(f foundation.field_def, d jsonb) returns foundation.field_def
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
declare
  why text;
begin
  if f.data_type not in ('text', 'whole', 'decimal', 'money', 'date', 'yes_no', 'choice') then
    perform kernel.invalid(pg_catalog.format(
      'field %s: the data type is text, whole, decimal, money, date, yes_no or choice, not %s', f.name, f.data_type));
  end if;
  if f.data_type = 'money' and f.currency is null then
    perform kernel.invalid(pg_catalog.format('field %s: a money field needs a currency', f.name));
  end if;
  if f.data_type <> 'money' then
    f.currency := null;
  end if;
  if f.data_type in ('decimal', 'money') then
    f.scale := coalesce(f.scale, 2);
  else
    f.scale := null;
  end if;
  if f.data_type = 'choice' and pg_catalog.jsonb_array_length(f.allowed_values) = 0 then
    perform kernel.invalid(pg_catalog.format('field %s: a choice needs its allowed values', f.name));
  end if;
  if f.data_type <> 'choice' and pg_catalog.jsonb_array_length(f.allowed_values) > 0 then
    perform kernel.invalid(pg_catalog.format('field %s: only a choice has allowed values', f.name));
  end if;
  if f.default_value is not null then
    why := kernel.field_misfit(f, f.default_value);
    if why is not null then
      perform kernel.invalid(pg_catalog.format('field %s: the default does not fit: %s', f.name, why));
    end if;
  end if;
  return f;
end;
$$;

-- The rule a core field keeps: it is the record's own, and stays as it is (DIC-003).
create function kernel.refuse_core(f foundation.field_def, what text) returns void
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if f.origin = 'core' then
    perform kernel.refuse('field.core', pg_catalog.jsonb_build_object('record_type', f.record_type, 'field', f.name),
      pg_catalog.format('%s of %s is a core field: it cannot be %s', f.name, f.record_type, what));
  end if;
end;
$$;

create function kernel.refuse_name_taken(b uuid, record_type text, name text) returns void
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
begin
  if exists (select 1 from foundation.field_def f where f.business_id = b and f.record_type = record_type
               and f.name = name and f.status = 'active') then
    perform kernel.refuse('field.name-unique', pg_catalog.jsonb_build_object('record_type', record_type, 'field', name),
      pg_catalog.format('%s already has a field %s', record_type, name));
  end if;
end;
$$;

create function kernel.add_field(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  f foundation.field_def;
  next_slot integer;
begin
  if d ->> 'record_type' not in ('item', 'party', 'line') then
    perform kernel.invalid(pg_catalog.format('a field is on item, party or line, not %s', d ->> 'record_type'));
  end if;
  if coalesce(d ->> 'name', '') !~ '^[a-z][a-z0-9_]{0,40}$' then
    perform kernel.invalid(pg_catalog.format(
      'a field''s name is lower-case letters, digits and underscores, starting with a letter, not %s', d ->> 'name'));
  end if;
  -- the slots of the business are taken one after the other: the dictionary row stays locked until the command ends
  perform 1 from foundation.dictionary_epoch e where e.business_id = b for update;
  perform kernel.refuse_name_taken(b, d ->> 'record_type', d ->> 'name');
  f.business_id := b;
  f.record_type := d ->> 'record_type';
  f.name := d ->> 'name';
  f.data_type := d ->> 'data_type';
  f.scale := (d ->> 'scale')::integer;
  f.currency := d ->> 'currency';
  f.required := coalesce((d ->> 'required')::boolean, false);
  f.allowed_values := coalesce(d -> 'allowed_values', '[]'::jsonb);
  f.default_value := kernel.field_value(f.data_type, d ->> 'default');
  f.origin := 'business';
  f := kernel.field_checked(f, d);
  select coalesce(max(pg_catalog.substr(x.slot, 2)::integer), 0) + 1 into next_slot
    from foundation.field_def x where x.business_id = b and x.slot is not null;
  insert into foundation.field_def (business_id, slot, record_type, name, data_type, scale, currency, required,
                                    default_value, allowed_values, origin, created_event_id)
  values (b, 'f' || next_slot, f.record_type, f.name, f.data_type, f.scale, f.currency, f.required,
          f.default_value, f.allowed_values, 'business', ev)
  returning id into f.id;
  insert into foundation.field_name (business_id, field_id, name, from_event_id) values (b, f.id, f.name, ev);
  perform kernel.raise_dictionary_epoch();
  return pg_catalog.jsonb_build_object('kind', 'field', 'record_type', f.record_type, 'name', f.name,
                                       'slot', 'f' || next_slot);
end;
$$;

create function kernel.rename_field(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  f foundation.field_def := kernel.field_named(b, d ->> 'record_type', d ->> 'name');
  new_name text := d ->> 'new_name';
begin
  if f.id is null then
    perform kernel.invalid(pg_catalog.format('%s has no field %s', d ->> 'record_type', d ->> 'name'));
  end if;
  perform kernel.refuse_core(f, 'renamed');
  if coalesce(new_name, '') !~ '^[a-z][a-z0-9_]{0,40}$' then
    perform kernel.invalid(pg_catalog.format(
      'a field''s name is lower-case letters, digits and underscores, starting with a letter, not %s', new_name));
  end if;
  perform 1 from foundation.dictionary_epoch e where e.business_id = b for update;
  perform kernel.refuse_name_taken(b, f.record_type, new_name);
  update foundation.field_def x set name = new_name, version = x.version + 1
   where x.business_id = b and x.id = f.id;
  update foundation.field_name n set ended_event_id = ev
   where n.business_id = b and n.field_id = f.id and n.name = f.name and n.ended_event_id is null;
  insert into foundation.field_name (business_id, field_id, name, from_event_id) values (b, f.id, new_name, ev)
  on conflict (business_id, field_id, name) do update set ended_event_id = null, from_event_id = ev;
  perform kernel.raise_dictionary_epoch();
  return pg_catalog.jsonb_build_object('kind', 'field', 'record_type', f.record_type, 'name', new_name,
                                       'was', f.name, 'slot', f.slot);
end;
$$;

create function kernel.set_field_status(d jsonb, to_status text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  f foundation.field_def := kernel.field_named(b, d ->> 'record_type', d ->> 'name');
begin
  if f.id is null then
    perform kernel.invalid(pg_catalog.format('%s has no field %s', d ->> 'record_type', d ->> 'name'));
  end if;
  perform kernel.refuse_core(f, case to_status when 'retired' then 'retired' else 'restored' end);
  if f.status = to_status then
    perform kernel.invalid(pg_catalog.format('the field %s of %s is %s already', f.name, f.record_type, to_status));
  end if;
  if to_status = 'active' then
    perform kernel.refuse_name_taken(b, f.record_type, f.name);
  end if;
  update foundation.field_def x set status = to_status, version = x.version + 1
   where x.business_id = b and x.id = f.id;
  perform kernel.raise_dictionary_epoch();
  return pg_catalog.jsonb_build_object('kind', 'field', 'record_type', f.record_type, 'name', f.name,
                                       'slot', f.slot, 'status', to_status);
end;
$$;

create function kernel.retire_field(d jsonb) returns jsonb
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$ select kernel.set_field_status(d, 'retired') $$;

create function kernel.restore_field(d jsonb) returns jsonb
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$ select kernel.set_field_status(d, 'active') $$;

create function kernel.update_field(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  f foundation.field_def := kernel.field_named(b, d ->> 'record_type', d ->> 'name');
  was_type text;
begin
  if f.id is null then
    perform kernel.invalid(pg_catalog.format('%s has no field %s', d ->> 'record_type', d ->> 'name'));
  end if;
  perform kernel.refuse_core(f, 'changed');
  was_type := f.data_type;
  if d ? 'data_type' and d ->> 'data_type' is distinct from f.data_type then
    if exists (select 1 from kernel.record_custom r where r.business_id = b and r.custom ? f.slot)
       or exists (select 1 from kernel.line_custom l where l.business_id = b and l.custom ? f.slot) then
      perform kernel.refuse('field.type-in-use', pg_catalog.jsonb_build_object('record_type', f.record_type, 'field', f.name),
        pg_catalog.format('%s of %s has values stored: its type stays %s', f.name, f.record_type, f.data_type));
    end if;
    f.data_type := d ->> 'data_type';
  end if;
  if d ? 'scale' then f.scale := (d ->> 'scale')::integer; end if;
  if d ? 'currency' then f.currency := d ->> 'currency'; end if;
  if d ? 'required' then f.required := (d ->> 'required')::boolean; end if;
  if d ? 'allowed_values' then f.allowed_values := d -> 'allowed_values'; end if;
  if d ? 'default' then f.default_value := kernel.field_value(f.data_type, d ->> 'default');
  elsif f.data_type is distinct from was_type then f.default_value := null; end if;
  f := kernel.field_checked(f, d);
  update foundation.field_def x
     set data_type = f.data_type, scale = f.scale, currency = f.currency, required = f.required,
         allowed_values = f.allowed_values, default_value = f.default_value, version = x.version + 1
   where x.business_id = b and x.id = f.id;
  perform kernel.raise_dictionary_epoch();
  return pg_catalog.jsonb_build_object('kind', 'field', 'record_type', f.record_type, 'name', f.name, 'slot', f.slot);
end;
$$;

-- The guard below the gate: every slot a live field of the record type, every value fitting its field.
create function kernel.check_custom(record_type text, custom jsonb) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  slot text;
  v jsonb;
  f foundation.field_def;
  why text;
begin
  if pg_catalog.jsonb_typeof(custom) is distinct from 'object' then
    perform kernel.invalid('custom values are an object from slot to value');
  end if;
  for slot, v in select * from pg_catalog.jsonb_each(custom) loop
    select x.* into f from foundation.field_def x
     where x.business_id = b and x.record_type = record_type and x.slot = slot;
    if not found then
      perform kernel.invalid(pg_catalog.format('%s has no field in slot %s', record_type, slot));
    end if;
    if f.status <> 'active' then
      perform kernel.invalid(pg_catalog.format('the field %s (%s) of %s is retired: it takes no new value',
        f.name, slot, record_type));
    end if;
    why := kernel.field_misfit(f, v);
    if why is not null then
      perform kernel.invalid(pg_catalog.format('%s (%s): %s', f.name, slot, why));
    end if;
  end loop;
end;
$$;

-- The values of a version just written by this event, merged over those of the version before it.
create function kernel.set_custom(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  kind text := d ->> 'kind';
  rec_id uuid;
  ver integer;
  made_by uuid;
  before jsonb;
  merged jsonb;
begin
  if kind = 'item' then
    select i.id, v.version, v.created_event_id into rec_id, ver, made_by
      from kernel.item i join kernel.item_version v on v.business_id = i.business_id and v.item_id = i.id
     where i.business_id = b and pg_catalog.upper(i.code) = pg_catalog.upper(d ->> 'code')
     order by v.version desc limit 1;
  elsif kind = 'party' then
    select p.id, v.version, v.created_event_id into rec_id, ver, made_by
      from kernel.party p join kernel.party_version v on v.business_id = p.business_id and v.party_id = p.id
     where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(d ->> 'code')
     order by v.version desc limit 1;
  else
    perform kernel.invalid(pg_catalog.format('custom values are kept for items and parties, not %s', kind));
  end if;
  if rec_id is null then
    perform kernel.invalid(pg_catalog.format('there is no %s %s', kind, d ->> 'code'));
  end if;
  if made_by is distinct from ev then
    perform kernel.invalid(pg_catalog.format(
      'version %s of %s %s was not made by this event: its values are written with it, or not at all', ver, kind, d ->> 'code'));
  end if;
  perform kernel.check_custom(kind, coalesce(d -> 'custom', '{}'::jsonb));
  select r.custom into before from kernel.record_custom r
   where r.business_id = b and r.kind = kind and r.record_id = rec_id and r.version < ver
   order by r.version desc limit 1;
  merged := coalesce(before, '{}'::jsonb) || coalesce(d -> 'custom', '{}'::jsonb);
  if merged = '{}'::jsonb then
    return pg_catalog.jsonb_build_object('kind', kind, 'code', d ->> 'code', 'custom', merged);
  end if;
  insert into kernel.record_custom (business_id, kind, record_id, version, custom, created_event_id)
  values (b, kind, rec_id, ver, merged, ev);
  return pg_catalog.jsonb_build_object('kind', kind, 'code', d ->> 'code', 'version', ver, 'custom', merged);
end;
$$;

-- The values of one line of a journal this event wrote.
create function kernel.set_line_custom(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  e_id uuid;
  made_by uuid;
  n integer := (d ->> 'line_no')::integer;
begin
  select e.id, e.event_id into e_id, made_by from kernel.entry e
    join kernel.document doc on doc.business_id = e.business_id and doc.id = e.document_id
   where e.business_id = b and doc.number = d ->> 'document'
   order by e.id limit 1;
  if e_id is null or not exists (select 1 from kernel.entry_line l
                                  where l.business_id = b and l.entry_id = e_id and l.line_no = n) then
    perform kernel.invalid(pg_catalog.format('document %s has no line %s', d ->> 'document', n));
  end if;
  if made_by is distinct from ev then
    perform kernel.invalid(pg_catalog.format(
      'document %s was not written by this event: its lines'' values are written with it, or not at all', d ->> 'document'));
  end if;
  perform kernel.check_custom('line', coalesce(d -> 'custom', '{}'::jsonb));
  insert into kernel.line_custom (business_id, entry_id, line_no, custom, created_event_id)
  values (b, e_id, n, d -> 'custom', ev);
  return pg_catalog.jsonb_build_object('document', d ->> 'document', 'line_no', n, 'custom', d -> 'custom');
end;
$$;

-- A new version of an item or a party. An update that gives only the business's fields still makes a version, with
-- the core values as they are: add_version is given the record's name as it stands. One that gives nothing at all is
-- refused by add_version, as before.
create function kernel.update_record(kind text, d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  own text[] := case kind when 'item' then array['name', 'unit'] else array['name', 'phone', 'email'] end;
  current_name text;
begin
  if not (d ?| own)
     and exists (select 1 from pg_catalog.jsonb_object_keys(d) k where k not in ('code', 'effective_at')) then
    if kind = 'item' then
      select v.name into current_name from kernel.item i
        join kernel.item_version v on v.business_id = i.business_id and v.item_id = i.id
       where i.business_id = b and pg_catalog.upper(i.code) = pg_catalog.upper(d ->> 'code')
       order by v.version desc limit 1;
    else
      select v.name into current_name from kernel.party p
        join kernel.party_version v on v.business_id = p.business_id and v.party_id = p.id
       where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(d ->> 'code')
       order by v.version desc limit 1;
    end if;
    if current_name is not null then
      d := d || pg_catalog.jsonb_build_object('name', current_name);
    end if;
  end if;
  return kernel.add_version(kind, d);
end;
$$;

grant execute on function kernel.add_field(jsonb) to ledger_app;
grant execute on function kernel.update_record(text, jsonb) to ledger_app;
grant execute on function kernel.rename_field(jsonb) to ledger_app;
grant execute on function kernel.retire_field(jsonb) to ledger_app;
grant execute on function kernel.restore_field(jsonb) to ledger_app;
grant execute on function kernel.update_field(jsonb) to ledger_app;
grant execute on function kernel.check_custom(text, jsonb) to ledger_app;
grant execute on function kernel.set_custom(jsonb) to ledger_app;
grant execute on function kernel.set_line_custom(jsonb) to ledger_app;
