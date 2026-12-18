-- M8, task 8b-2: a variant's attributes as fields of the dictionary (case FSH-005; design m8-shop-track.md, section
-- 8.1: "On a variant: size and colour, as variant attributes"). One dictionary: a field of record type `variant` is a
-- row of foundation.field_def, with a slot as every field of the business has; its values stay in the variant's
-- attributes (0005), by its name, as they always were.
--
-- - foundation.field_def takes the record type `variant`; kernel.add_field (0024's) too.
-- - kernel.field_def_kept, a trigger on foundation.field_def, so that every command that writes a field is held by
--   it (field.add, rename, retire, restore, update, and a field's access and time):
--   - an item field and a variant field never share a live name: at add, rename and restore, either way round;
--   - a variant field is a text or a choice; never required; no default; public or internal, as its values are read
--     with the variant by whoever reads items;
--   - it keeps its name, by which its values are kept; its type stays while a variant holds a value;
--   - it is not added while variants already hold, under its name, values it would not take.
-- - kernel.variant_attributes_checked, a trigger on kernel.item_variant, so that item.add, variant.add and whatever
--   else writes a variant is held by it: a live variant field's value fits it; a retired one's takes no new value; an
--   attribute named like a live item field of the business's or a pack's is refused (FSH-005); any other is free.
-- - control.pack_object_use (0057's): a variant field is used by the variants that hold it.

alter table foundation.field_def drop constraint field_def_record_type_check;
alter table foundation.field_def add constraint field_def_record_type_check
  check (record_type in ('item', 'party', 'line', 'variant'));

-- field.add: 0024's, with the record type variant.
create or replace function kernel.add_field(d jsonb) returns jsonb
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
  if d ->> 'record_type' not in ('item', 'party', 'line', 'variant') then
    perform kernel.invalid(pg_catalog.format('a field is on item, party, line or variant, not %s', d ->> 'record_type'));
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

-- What a field of the dictionary holds to, whichever command writes it.
create function kernel.field_def_kept() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  other text;
  held bigint;
  such text;
begin
  -- an item field and a variant field never share a live name: added, renamed or restored, either way round
  if new.status = 'active' and new.record_type in ('item', 'variant')
     and (tg_op = 'INSERT' or new.name <> old.name or old.status <> 'active') then
    other := case new.record_type when 'item' then 'variant' else 'item' end;
    if exists (select 1 from foundation.field_def f
                where f.business_id = new.business_id and f.record_type = other and f.name = new.name
                  and f.status = 'active' and f.id <> new.id) then
      perform kernel.refuse('field.name-unique',
        pg_catalog.jsonb_build_object('record_type', new.record_type, 'field', new.name),
        case other
          when 'item' then pg_catalog.format('%s is a field of the item: a variant''s attribute takes another name', new.name)
          else pg_catalog.format('%s is an attribute of a variant: a field of the item takes another name', new.name)
        end);
    end if;
  end if;
  if new.record_type <> 'variant' then
    return new;
  end if;
  if new.data_type not in ('text', 'choice') then
    perform kernel.invalid(pg_catalog.format(
      'the field %s of variant: a variant''s attribute is a text or a choice, not %s', new.name, new.data_type));
  end if;
  if new.required then
    perform kernel.invalid(pg_catalog.format(
      'the field %s of variant: a variant''s attribute is never required: a variant without it is a variant', new.name));
  end if;
  if new.default_value is not null then
    perform kernel.invalid(pg_catalog.format(
      'the field %s of variant: a variant''s attribute has no default: nothing writes one into a variant', new.name));
  end if;
  if new.field_class not in ('public', 'internal') then
    perform kernel.invalid(pg_catalog.format(
      'the field %s of variant: a variant''s attribute is public or internal, not %s: it is read with its variant',
      new.name, new.field_class));
  end if;
  if tg_op = 'UPDATE' and new.name <> old.name then
    perform kernel.invalid(pg_catalog.format(
      'the field %s of variant keeps its name: its values are kept by it, in the variants'' attributes', old.name));
  end if;
  if tg_op = 'UPDATE' and new.data_type <> old.data_type
     and exists (select 1 from kernel.item_variant v where v.business_id = new.business_id and v.attributes ? old.name) then
    perform kernel.refuse('field.type-in-use', pg_catalog.jsonb_build_object('record_type', 'variant', 'field', new.name),
      pg_catalog.format('%s of variant has values stored: its type stays %s', new.name, old.data_type));
  end if;
  -- variants held attributes freely before: a field is not added over values it would not take
  if tg_op = 'INSERT' then
    select pg_catalog.count(*) into held from kernel.item_variant v
     where v.business_id = new.business_id and v.attributes ? new.name
       and kernel.field_misfit(new, v.attributes -> new.name) is not null;
    if held > 0 then
      select pg_catalog.string_agg(pg_catalog.quote_literal(x.value), ', ' order by x.value) into such
        from (select distinct v.attributes ->> new.name as value from kernel.item_variant v
               where v.business_id = new.business_id and v.attributes ? new.name
                 and kernel.field_misfit(new, v.attributes -> new.name) is not null
               order by 1 limit 3) x;
      perform kernel.refuse('field.values-held', pg_catalog.jsonb_build_object('record_type', 'variant', 'field', new.name),
        pg_catalog.format('%s: %s variant%s already hold%s a value it would not take, such as %s', new.name, held,
          case when held = 1 then '' else 's' end, case when held = 1 then 's' else '' end, such));
    end if;
  end if;
  return new;
end;
$$;

create trigger field_def_kept before insert or update on foundation.field_def
  for each row execute function kernel.field_def_kept();

-- A variant's attributes, checked against the dictionary, whichever command writes the variant (FSH-005).
create function kernel.variant_attributes_checked() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  name text;
  v jsonb;
  f foundation.field_def;
  why text;
begin
  for name, v in select * from pg_catalog.jsonb_each(new.attributes) loop
    select x.* into f from foundation.field_def x
     where x.business_id = new.business_id and x.record_type = 'variant' and x.name = name
     order by (x.status = 'active') desc limit 1;
    if found and f.status = 'active' then
      why := kernel.field_misfit(f, v);
      if why is not null then
        perform kernel.invalid(pg_catalog.format('the variant %s: %s', new.sku, why));
      end if;
    elsif found then
      perform kernel.invalid(pg_catalog.format('the field %s of variant is retired: it takes no new value', name));
    elsif exists (select 1 from foundation.field_def x
                   where x.business_id = new.business_id and x.record_type = 'item' and x.name = name
                     and x.status = 'active' and x.origin <> 'core') then
      perform kernel.invalid(pg_catalog.format(
        '%s is a field of the item, not of a variant: the variant %s takes no %s', name, new.sku, name));
    end if;
  end loop;
  return new;
end;
$$;

create trigger item_variant_attributes_checked before insert or update of attributes on kernel.item_variant
  for each row execute function kernel.variant_attributes_checked();

revoke all on function kernel.field_def_kept() from public;
revoke all on function kernel.variant_attributes_checked() from public;

-- 0057's, with a field of a variant: held by the variants that hold it.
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
  end if;
  return null;
end;
$$;
