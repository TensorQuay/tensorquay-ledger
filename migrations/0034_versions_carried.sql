-- M6, task 7a: a change before a scheduled version is carried into it (design m6-foundation-exit.md, "Task 7a in
-- detail"; decision 0011). Found by W2-011: a promotion scheduled for July made every change before it impossible.
-- Every reader takes the highest-numbered version in force on a date, and the custom values of the highest-numbered
-- row at or below it. So a change is added by APPENDING versions in order of start: one from the change's date, then a
-- copy of each version that starts later, the change carried in except for a field that version set itself.

-- A field a later version set itself: its value differs from that of the version in force just before it.
create or replace function kernel.add_version(kind text, change jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := change ->> 'code';
  pid uuid;
  pcode text;
  cur kernel.party_version;
  base kernel.party_version;
  later kernel.party_version;
  prev kernel.party_version;
  v_from timestamptz;
  first_from timestamptz;
  n integer;
begin
  if kind = 'item' then
    return kernel.add_item_version(change);
  end if;
  if kind is distinct from 'party' then
    perform kernel.invalid(pg_catalog.format('%s has no versions (party and item have)', coalesce(kind, 'nothing')));
  end if;
  select p.id, p.code into pid, pcode from kernel.party p
   where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(code);
  if pid is null then
    perform kernel.invalid(pg_catalog.format('the party %s does not exist', code));
  end if;
  if not (change ? 'name' or change ? 'phone' or change ? 'email') then
    perform kernel.invalid(pg_catalog.format('party %s: an update gives at least one of name, phone or email', code));
  end if;
  select * into cur from kernel.party_version v
   where v.business_id = b and v.party_id = pid and v.superseded_by_event_id is null
   for update;
  v_from := coalesce((change ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
  select pg_catalog.min(v.valid_from) into first_from from kernel.party_version v
   where v.business_id = b and v.party_id = pid;
  if v_from < first_from then
    perform kernel.invalid(pg_catalog.format(
      'party %s: a change cannot take effect before the party''s first version (%s)', code, first_from));
  end if;
  update kernel.party_version v set superseded_by_event_id = ev
   where v.business_id = b and v.party_id = pid and v.version = cur.version;
  n := cur.version;
  -- the version from the change's date: a copy of the one in force then, with the change
  select * into base from kernel.party_version v
   where v.business_id = b and v.party_id = pid and v.version <= cur.version and v.valid_from <= v_from
   order by v.version desc limit 1;
  begin
    n := n + 1;
    insert into kernel.party_version (business_id, party_id, version, name, phone, email, valid_from, created_event_id)
    values (b, pid, n,
            coalesce(change ->> 'name', base.name),
            case when change ? 'phone' then nullif(change ->> 'phone', '') else base.phone end,
            case when change ? 'email' then nullif(change ->> 'email', '') else base.email end,
            v_from, ev);
    -- each version that starts later, oldest first: a copy, the change carried in where it did not set the field itself
    for later in select distinct on (v.valid_from) v.* from kernel.party_version v
                  where v.business_id = b and v.party_id = pid and v.version <= cur.version and v.valid_from > v_from
                  order by v.valid_from, v.version desc loop
      select * into prev from kernel.party_version v
       where v.business_id = b and v.party_id = pid and v.version <= cur.version and v.valid_from < later.valid_from
       order by v.version desc limit 1;
      -- the version made before this one is superseded by it: only the last made stays current
      update kernel.party_version v set superseded_by_event_id = ev
       where v.business_id = b and v.party_id = pid and v.version = n;
      n := n + 1;
      insert into kernel.party_version (business_id, party_id, version, name, phone, email, valid_from,
                                        created_event_id)
      values (b, pid, n,
              case when change ? 'name' and later.name is not distinct from prev.name
                   then change ->> 'name' else later.name end,
              case when change ? 'phone' and later.phone is not distinct from prev.phone
                   then nullif(change ->> 'phone', '') else later.phone end,
              case when change ? 'email' and later.email is not distinct from prev.email
                   then nullif(change ->> 'email', '') else later.email end,
              later.valid_from, ev);
    end loop;
  exception when check_violation or not_null_violation then
    perform kernel.invalid(pg_catalog.format('party %s: the new version is not well formed', code));
  end;
  return pg_catalog.jsonb_build_object('kind', 'party', 'id', pid, 'code', pcode, 'version', n);
end;
$$;

create or replace function kernel.add_item_version(change jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := change ->> 'code';
  iid uuid;
  icode text;
  cur kernel.item_version;
  base kernel.item_version;
  later kernel.item_version;
  prev kernel.item_version;
  v_from timestamptz;
  first_from timestamptz;
  n integer;
begin
  select i.id, i.code into iid, icode from kernel.item i
   where i.business_id = b and pg_catalog.upper(i.code) = pg_catalog.upper(code);
  if iid is null then
    perform kernel.invalid(pg_catalog.format('the item %s does not exist', code));
  end if;
  if not (change ? 'name' or change ? 'unit') then
    perform kernel.invalid(pg_catalog.format('item %s: an update gives at least one of name or unit', code));
  end if;
  select * into cur from kernel.item_version v
   where v.business_id = b and v.item_id = iid and v.superseded_by_event_id is null
   for update;
  v_from := coalesce((change ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
  select pg_catalog.min(v.valid_from) into first_from from kernel.item_version v
   where v.business_id = b and v.item_id = iid;
  if v_from < first_from then
    perform kernel.invalid(pg_catalog.format(
      'item %s: a change cannot take effect before the item''s first version (%s)', code, first_from));
  end if;
  update kernel.item_version v set superseded_by_event_id = ev
   where v.business_id = b and v.item_id = iid and v.version = cur.version;
  n := cur.version;
  select * into base from kernel.item_version v
   where v.business_id = b and v.item_id = iid and v.version <= cur.version and v.valid_from <= v_from
   order by v.version desc limit 1;
  begin
    n := n + 1;
    insert into kernel.item_version (business_id, item_id, version, name, unit, valid_from, created_event_id)
    values (b, iid, n, coalesce(change ->> 'name', base.name),
            case when change ? 'unit' then nullif(change ->> 'unit', '') else base.unit end, v_from, ev);
    for later in select distinct on (v.valid_from) v.* from kernel.item_version v
                  where v.business_id = b and v.item_id = iid and v.version <= cur.version and v.valid_from > v_from
                  order by v.valid_from, v.version desc loop
      select * into prev from kernel.item_version v
       where v.business_id = b and v.item_id = iid and v.version <= cur.version and v.valid_from < later.valid_from
       order by v.version desc limit 1;
      update kernel.item_version v set superseded_by_event_id = ev
       where v.business_id = b and v.item_id = iid and v.version = n;
      n := n + 1;
      insert into kernel.item_version (business_id, item_id, version, name, unit, valid_from, created_event_id)
      values (b, iid, n,
              case when change ? 'name' and later.name is not distinct from prev.name
                   then change ->> 'name' else later.name end,
              case when change ? 'unit' and later.unit is not distinct from prev.unit
                   then nullif(change ->> 'unit', '') else later.unit end,
              later.valid_from, ev);
    end loop;
  exception when check_violation or not_null_violation then
    perform kernel.invalid(pg_catalog.format('item %s: the new version is not well formed', code));
  end;
  return pg_catalog.jsonb_build_object('kind', 'item', 'id', iid, 'code', icode, 'version', n);
end;
$$;

-- The custom values of every version an event made of a record. Each takes those of the version it stands for (the
-- highest-numbered version not made by this event in force at its start), with the event's values over them: all of
-- them for the version from the change's date, and for a copy only those its version did not set itself. When a change
-- went back before a later version, a row is written for every version made, an empty one included, so that no row
-- of a shadowed version shows through.
create function kernel.custom_for_versions(table_name text, kind text, rec_id uuid, given jsonb) returns integer
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  made record;
  first_made integer;
  went_back boolean;
  src integer;
  before_src integer;
  src_values jsonb;
  prev_values jsonb;
  merged jsonb;
  k text;
  written integer := 0;
  versions text := case kind when 'item' then 'kernel.item_version' else 'kernel.party_version' end;
  id_column text := case kind when 'item' then 'item_id' else 'party_id' end;
begin
  execute pg_catalog.format(
    'select min(version) from %s where business_id = $1 and %I = $2 and created_event_id = $3', versions, id_column)
    into first_made using b, rec_id, ev;
  if first_made is null then
    return 0;
  end if;
  execute pg_catalog.format(
    'select exists (select 1 from %s v where v.business_id = $1 and v.%I = $2 and v.created_event_id is distinct from $3
       and v.valid_from > (select m.valid_from from %s m where m.business_id = $1 and m.%I = $2 and m.version = $4))',
    versions, id_column, versions, id_column) into went_back using b, rec_id, ev, first_made;
  for made in execute pg_catalog.format(
    'select version, valid_from from %s where business_id = $1 and %I = $2 and created_event_id = $3 order by version',
    versions, id_column) using b, rec_id, ev loop
    execute pg_catalog.format(
      'select max(version) from %s where business_id = $1 and %I = $2 and created_event_id is distinct from $3
         and valid_from <= $4', versions, id_column) into src using b, rec_id, ev, made.valid_from;
    execute pg_catalog.format(
      'select r.custom from %s r where r.business_id = $1 and r.kind = $2 and r.record_id = $3 and r.version <= $4
        order by r.version desc limit 1', table_name) into src_values using b, kind, rec_id, src;
    merged := coalesce(src_values, '{}'::jsonb);
    if made.version = first_made then
      merged := merged || coalesce(given, '{}'::jsonb);
    else
      -- a copy of a later version: what it set itself stays
      execute pg_catalog.format(
        'select max(version) from %s where business_id = $1 and %I = $2 and created_event_id is distinct from $3
           and valid_from < $4', versions, id_column) into before_src using b, rec_id, ev, made.valid_from;
      execute pg_catalog.format(
        'select r.custom from %s r where r.business_id = $1 and r.kind = $2 and r.record_id = $3 and r.version <= $4
          order by r.version desc limit 1', table_name) into prev_values using b, kind, rec_id, before_src;
      for k in select * from pg_catalog.jsonb_object_keys(coalesce(given, '{}'::jsonb)) loop
        if (coalesce(src_values, '{}'::jsonb) -> k) is not distinct from (coalesce(prev_values, '{}'::jsonb) -> k) then
          merged := merged || pg_catalog.jsonb_build_object(k, given -> k);
        end if;
      end loop;
    end if;
    if merged <> '{}'::jsonb or went_back then
      execute pg_catalog.format(
        'insert into %s (business_id, kind, record_id, version, custom, created_event_id) values ($1, $2, $3, $4, $5, $6)',
        table_name) using b, kind, rec_id, made.version, merged, ev;
      written := written + 1;
    end if;
  end loop;
  return written;
end;
$$;

create or replace function kernel.set_custom(d jsonb) returns jsonb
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
  perform kernel.custom_for_versions('kernel.record_custom', kind, rec_id, coalesce(d -> 'custom', '{}'::jsonb));
  return pg_catalog.jsonb_build_object('kind', kind, 'code', d ->> 'code', 'version', ver,
    'custom', coalesce((select r.custom from kernel.record_custom r
                         where r.business_id = b and r.kind = kind and r.record_id = rec_id and r.version <= ver
                         order by r.version desc limit 1), '{}'::jsonb));
end;
$$;

create or replace function kernel.set_custom_personal(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  rec_id uuid;
  ver integer;
  made_by uuid;
  slot text;
begin
  select p.id, v.version, v.created_event_id into rec_id, ver, made_by
    from kernel.party p join kernel.party_version v on v.business_id = p.business_id and v.party_id = p.id
   where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(d ->> 'code')
   order by v.version desc limit 1;
  if rec_id is null then
    perform kernel.invalid(pg_catalog.format('there is no party %s', d ->> 'code'));
  end if;
  if made_by is distinct from ev then
    perform kernel.invalid(pg_catalog.format(
      'version %s of party %s was not made by this event: its values are written with it, or not at all', ver, d ->> 'code'));
  end if;
  perform kernel.check_custom('party', coalesce(d -> 'custom', '{}'::jsonb));
  for slot in select * from pg_catalog.jsonb_object_keys(coalesce(d -> 'custom', '{}'::jsonb)) loop
    if not exists (select 1 from foundation.field_def f where f.business_id = b and f.record_type = 'party'
                     and f.slot = slot and f.field_class = 'personal') then
      perform kernel.invalid(pg_catalog.format('%s is not a personal field: it is kept with the other values', slot));
    end if;
  end loop;
  perform kernel.custom_for_versions('kernel.record_custom_personal', 'party', rec_id,
                                     coalesce(d -> 'custom', '{}'::jsonb));
  return pg_catalog.jsonb_build_object('kind', 'party', 'code', d ->> 'code', 'version', ver);
end;
$$;

revoke all on function kernel.custom_for_versions(text, text, uuid, jsonb) from public;
