-- M2, task 2: items with versions; variants with a barcode, attributes and a status; outside ids. Written after its
-- tests (crates/ledger-gate/tests/items.rs).

-- A conflict: the request collides with what is recorded (exit code 6). As kernel.refuse, with its own SQLSTATE.
create function kernel.conflict(rule text, facts jsonb, message text) returns void
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  raise exception using errcode = 'LG006', message = message,
    detail = pg_catalog.jsonb_build_object('rule', rule, 'facts', facts)::text;
end;
$$;

-- What an item is called moves into its versions, as a party's does. The first version of each item there is now
-- takes effect when the item was recorded.
create table kernel.item_version (
  business_id             uuid not null references foundation.business (id),
  item_id                 uuid not null,
  version                 integer not null check (version >= 1),
  name                    text not null check (length(btrim(name)) > 0),
  unit                    text check (unit ~ '^[a-z][a-z0-9_-]{0,30}$'),
  valid_from              timestamptz not null,
  created_event_id        uuid not null,
  superseded_by_event_id  uuid,
  primary key (business_id, item_id, version),
  foreign key (business_id, item_id) references kernel.item (business_id, id),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id)
    deferrable initially deferred,
  foreign key (business_id, superseded_by_event_id) references kernel.event (business_id, id)
    deferrable initially deferred
);
create unique index item_version_current on kernel.item_version (business_id, item_id)
  where superseded_by_event_id is null;
insert into kernel.item_version (business_id, item_id, version, name, valid_from, created_event_id)
select i.business_id, i.id, 1, i.name, e.recorded_at, i.created_event_id
  from kernel.item i join kernel.event e on e.business_id = i.business_id and e.id = i.created_event_id;
alter table kernel.item drop column name;

alter table kernel.item_variant
  add column barcode text check (barcode ~ '^[A-Za-z0-9-]{1,64}$'),
  add column attributes jsonb not null default '{}'::jsonb check (pg_catalog.jsonb_typeof(attributes) = 'object'),
  add column status text not null default 'open' check (status in ('open', 'closed'));
create unique index item_variant_barcode_key on kernel.item_variant (business_id, barcode) where barcode is not null;

-- No new entry line may name a closed variant (KER-032). Checked where every line is written.
create function kernel.refuse_closed_variant() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  closed_sku text;
begin
  if new.variant_id is not null then
    select v.sku into closed_sku from kernel.item_variant v
     where v.business_id = new.business_id and v.id = new.variant_id and v.status = 'closed';
    if closed_sku is not null then
      perform kernel.invalid(pg_catalog.format('the variant %s is closed: no new entry may name it', closed_sku));
    end if;
  end if;
  return new;
end;
$$;
create trigger entry_line_refuses_closed_variant before insert on kernel.entry_line
  for each row execute function kernel.refuse_closed_variant();

create table kernel.external_id (
  business_id       uuid not null references foundation.business (id),
  source            text not null check (source ~ '^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$'),
  external_id       text not null check (length(external_id) between 1 and 200),
  record_type       text not null check (record_type in ('variant', 'item', 'party', 'account')),
  record_id         uuid not null,
  record_code       text not null,
  created_event_id  uuid not null,
  primary key (business_id, source, external_id),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id)
    deferrable initially deferred
);

create or replace function kernel.add_record(kind text, record jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  new_id uuid;
  code text := record ->> 'code';
  variant jsonb;
  variant_ids jsonb := '[]'::jsonb;
  vid uuid;
  account_kind text;
  currency text;
  allow_negative boolean;
  party_kind text;
  role_word text;
  v_from timestamptz;
begin
  if code is null then
    perform kernel.invalid('a record needs a code');
  end if;

  if kind = 'account' then
    account_kind := record ->> 'kind';
    currency := nullif(record ->> 'currency', '');
    if account_kind is null or account_kind not in ('money', 'quantity', 'boundary') then
      perform kernel.invalid(pg_catalog.format('account %s: kind must be money, quantity or boundary', code));
    end if;
    if account_kind = 'money' and currency is null then
      perform kernel.invalid(pg_catalog.format('account %s: a money account needs a currency', code));
    end if;
    if account_kind <> 'money' and currency is not null then
      perform kernel.invalid(pg_catalog.format('account %s: only a money account has a currency', code));
    end if;
    -- a boundary stands for the world outside the business and may go below zero; the others may not, unless asked
    allow_negative := coalesce((record ->> 'allow_negative')::boolean, account_kind = 'boundary');
    if exists (select 1 from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(code)) then
      perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'account', 'code', code),
        pg_catalog.format('the code %s is already used by an account', code));
    end if;
    begin
      insert into kernel.account (business_id, kind, code, name, currency, allow_negative, created_event_id)
      values (b, account_kind, code, coalesce(record ->> 'name', code), currency, allow_negative, ev)
      returning id into new_id;
    exception when check_violation then
      perform kernel.invalid(pg_catalog.format('account %s is not well formed', code));
    end;
    return pg_catalog.jsonb_build_object('kind', 'account', 'id', new_id, 'code', code);

  elsif kind = 'item' then
    if pg_catalog.jsonb_typeof(record -> 'variants') is distinct from 'array'
       or pg_catalog.jsonb_array_length(record -> 'variants') = 0 then
      perform kernel.invalid(pg_catalog.format('item %s needs at least one variant', code));
    end if;
    if exists (select 1 from kernel.item i where i.business_id = b and pg_catalog.upper(i.code) = pg_catalog.upper(code)) then
      perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'item', 'code', code),
        pg_catalog.format('the code %s is already used by an item', code));
    end if;
    begin
      insert into kernel.item (business_id, code, kind, created_event_id)
      values (b, code, coalesce(record ->> 'kind', 'good'), ev)
      returning id into new_id;
      insert into kernel.item_version (business_id, item_id, version, name, unit, valid_from, created_event_id)
      values (b, new_id, 1, coalesce(record ->> 'name', code), nullif(record ->> 'unit', ''),
              coalesce((record ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp()), ev);
    exception when check_violation then
      perform kernel.invalid(pg_catalog.format('item %s is not well formed', code));
    end;
    for variant in select * from pg_catalog.jsonb_array_elements(record -> 'variants') loop
      if variant ->> 'sku' is null then
        perform kernel.invalid(pg_catalog.format('item %s: every variant needs a sku', code));
      end if;
      if exists (select 1 from kernel.item_variant v where v.business_id = b
                   and pg_catalog.upper(v.sku) = pg_catalog.upper(variant ->> 'sku')) then
        perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'variant', 'sku', variant ->> 'sku'),
          pg_catalog.format('the sku %s is already used', variant ->> 'sku'));
      end if;
      begin
        if variant ->> 'barcode' is not null and exists (select 1 from kernel.item_variant v where v.business_id = b
                     and v.barcode = variant ->> 'barcode') then
          perform kernel.refuse('record.code-unique',
            pg_catalog.jsonb_build_object('kind', 'variant', 'barcode', variant ->> 'barcode'),
            pg_catalog.format('the barcode %s is already used', variant ->> 'barcode'));
        end if;
        insert into kernel.item_variant (business_id, item_id, sku, barcode, attributes, created_event_id)
        values (b, new_id, variant ->> 'sku', variant ->> 'barcode', coalesce(variant -> 'attributes', '{}'::jsonb), ev)
        returning id into vid;
      exception when check_violation then
        perform kernel.invalid(pg_catalog.format('sku %s is not well formed', variant ->> 'sku'));
      end;
      variant_ids := variant_ids || pg_catalog.jsonb_build_object('id', vid, 'sku', variant ->> 'sku');
    end loop;
    return pg_catalog.jsonb_build_object('kind', 'item', 'id', new_id, 'code', code, 'variants', variant_ids);

  elsif kind = 'party' then
    party_kind := record ->> 'kind';
    if party_kind is null or party_kind not in ('person', 'organisation') then
      perform kernel.invalid(pg_catalog.format('party %s: kind must be person or organisation', code));
    end if;
    if pg_catalog.jsonb_typeof(record -> 'roles') is distinct from 'array'
       or pg_catalog.jsonb_array_length(record -> 'roles') = 0 then
      perform kernel.invalid(pg_catalog.format('party %s needs at least one role', code));
    end if;
    for role_word in select pg_catalog.jsonb_array_elements_text(record -> 'roles') loop
      if not exists (select 1 from kernel.party_role_kind k where k.business_id = b and k.role = role_word) then
        perform kernel.invalid(pg_catalog.format('party %s: %s is not a party role of this business', code, role_word));
      end if;
    end loop;
    if exists (select 1 from kernel.party p where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(code)) then
      perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'party', 'code', code),
        pg_catalog.format('the code %s is already used by a party', code));
    end if;
    v_from := coalesce((record ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
    begin
      insert into kernel.party (business_id, code, kind, created_event_id)
      values (b, code, party_kind, ev)
      returning id into new_id;
      insert into kernel.party_version (business_id, party_id, version, name, phone, email, valid_from, created_event_id)
      values (b, new_id, 1, record ->> 'name', nullif(record ->> 'phone', ''), nullif(record ->> 'email', ''), v_from, ev);
      insert into kernel.party_role (business_id, party_id, role)
      select distinct b, new_id, r from pg_catalog.jsonb_array_elements_text(record -> 'roles') as r;
    exception when check_violation or not_null_violation then
      perform kernel.invalid(pg_catalog.format('party %s is not well formed', code));
    end;
    return pg_catalog.jsonb_build_object('kind', 'party', 'id', new_id, 'code', code, 'version', 1);

  else
    perform kernel.invalid(pg_catalog.format('%s is not a kind of record (account, item or party)', coalesce(kind, 'nothing')));
  end if;
  return null;
end;
$$;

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
  v_from timestamptz;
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
  if v_from < cur.valid_from then
    perform kernel.invalid(pg_catalog.format(
      'party %s: a version cannot take effect before the one it follows (%s)', code, cur.valid_from));
  end if;
  update kernel.party_version v set superseded_by_event_id = ev
   where v.business_id = b and v.party_id = pid and v.version = cur.version;
  begin
    insert into kernel.party_version (business_id, party_id, version, name, phone, email, valid_from, created_event_id)
    values (b, pid, cur.version + 1,
            coalesce(change ->> 'name', cur.name),
            case when change ? 'phone' then nullif(change ->> 'phone', '') else cur.phone end,
            case when change ? 'email' then nullif(change ->> 'email', '') else cur.email end,
            v_from, ev);
  exception when check_violation or not_null_violation then
    perform kernel.invalid(pg_catalog.format('party %s: the new version is not well formed', code));
  end;
  return pg_catalog.jsonb_build_object('kind', 'party', 'id', pid, 'code', pcode, 'version', cur.version + 1);
end;
$$;

-- A new version of an item: what is given replaces, what is not is kept.
create function kernel.add_item_version(change jsonb) returns jsonb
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
  v_from timestamptz;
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
  if v_from < cur.valid_from then
    perform kernel.invalid(pg_catalog.format(
      'item %s: a version cannot take effect before the one it follows (%s)', code, cur.valid_from));
  end if;
  update kernel.item_version v set superseded_by_event_id = ev
   where v.business_id = b and v.item_id = iid and v.version = cur.version;
  begin
    insert into kernel.item_version (business_id, item_id, version, name, unit, valid_from, created_event_id)
    values (b, iid, cur.version + 1, coalesce(change ->> 'name', cur.name),
            case when change ? 'unit' then nullif(change ->> 'unit', '') else cur.unit end, v_from, ev);
  exception when check_violation or not_null_violation then
    perform kernel.invalid(pg_catalog.format('item %s: the new version is not well formed', code));
  end;
  return pg_catalog.jsonb_build_object('kind', 'item', 'id', iid, 'code', icode, 'version', cur.version + 1);
end;
$$;

-- A new variant of an item that exists.
create function kernel.add_variant(variant jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  iid uuid;
  vid uuid;
  sku text := variant ->> 'sku';
begin
  select i.id into iid from kernel.item i
   where i.business_id = b and pg_catalog.upper(i.code) = pg_catalog.upper(variant ->> 'item');
  if iid is null then
    perform kernel.invalid(pg_catalog.format('the item %s does not exist', variant ->> 'item'));
  end if;
  if exists (select 1 from kernel.item_variant v where v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(sku)) then
    perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'variant', 'sku', sku),
      pg_catalog.format('the sku %s is already used', sku));
  end if;
  if variant ->> 'barcode' is not null and exists (select 1 from kernel.item_variant v where v.business_id = b
               and v.barcode = variant ->> 'barcode') then
    perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'variant', 'barcode', variant ->> 'barcode'),
      pg_catalog.format('the barcode %s is already used', variant ->> 'barcode'));
  end if;
  begin
    insert into kernel.item_variant (business_id, item_id, sku, barcode, attributes, created_event_id)
    values (b, iid, sku, variant ->> 'barcode', coalesce(variant -> 'attributes', '{}'::jsonb), ev)
    returning id into vid;
  exception when check_violation then
    perform kernel.invalid(pg_catalog.format('the variant %s is not well formed', sku));
  end;
  return pg_catalog.jsonb_build_object('kind', 'variant', 'id', vid, 'sku', sku);
end;
$$;

-- Close a variant: no new entry may name it. Only when nothing of it is held, outside the boundary accounts.
create function kernel.close_variant(sku text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  vid uuid;
  vsku text;
  held record;
begin
  select v.id, v.sku into vid, vsku from kernel.item_variant v
   where v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(sku)
   for update;
  if vid is null then
    perform kernel.invalid(pg_catalog.format('the variant %s does not exist', sku));
  end if;
  select a.code, bal.quantity_posted into held
    from kernel.balance bal join kernel.account a on a.business_id = bal.business_id and a.id = bal.account_id
   where bal.business_id = b and bal.variant_id = vid and a.kind <> 'boundary' and bal.quantity_posted <> 0
   order by a.code limit 1;
  if found then
    perform kernel.refuse('variant.close-empty',
      pg_catalog.jsonb_build_object('sku', vsku, 'account', held.code, 'holds', held.quantity_posted::numeric(28, 4)::text),
      pg_catalog.format('%s still holds %s of %s', held.code, held.quantity_posted::numeric(28, 4), vsku));
  end if;
  update kernel.item_variant v set status = 'closed' where v.business_id = b and v.id = vid;
  return pg_catalog.jsonb_build_object('kind', 'variant', 'id', vid, 'sku', vsku, 'status', 'closed');
end;
$$;

-- An outside id maps to one record, once (KER-028). The same mapping again changes nothing.
create function kernel.map_external_id(mapping jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  rtype text := mapping ->> 'type';
  rcode text := mapping ->> 'code';
  rid uuid;
  found_code text;
  there kernel.external_id;
begin
  if rtype = 'variant' then
    select v.id, v.sku into rid, found_code from kernel.item_variant v where v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(rcode);
  elsif rtype = 'item' then
    select i.id, i.code into rid, found_code from kernel.item i where i.business_id = b and pg_catalog.upper(i.code) = pg_catalog.upper(rcode);
  elsif rtype = 'party' then
    select p.id, p.code into rid, found_code from kernel.party p where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(rcode);
  elsif rtype = 'account' then
    select a.id, a.code into rid, found_code from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(rcode);
  else
    perform kernel.invalid(pg_catalog.format('%s is not a type of record an outside id can map to', coalesce(rtype, 'nothing')));
  end if;
  if rid is null then
    perform kernel.invalid(pg_catalog.format('the %s %s does not exist', rtype, rcode));
  end if;
  select * into there from kernel.external_id x
   where x.business_id = b and x.source = mapping ->> 'source' and x.external_id = mapping ->> 'external_id'
   for update;
  if found then
    if there.record_type = rtype and there.record_id = rid then
      return pg_catalog.jsonb_build_object('source', there.source, 'external_id', there.external_id,
        'type', rtype, 'code', found_code, 'already', true);
    end if;
    perform kernel.conflict('externalid.map-once',
      pg_catalog.jsonb_build_object('source', there.source, 'external_id', there.external_id,
        'mapped_to', there.record_code, 'type', there.record_type),
      pg_catalog.format('%s %s already maps to the %s %s', there.source, there.external_id, there.record_type, there.record_code));
  end if;
  begin
    insert into kernel.external_id (business_id, source, external_id, record_type, record_id, record_code, created_event_id)
    values (b, mapping ->> 'source', mapping ->> 'external_id', rtype, rid, found_code, ev);
  exception when check_violation then
    perform kernel.invalid('the outside id is not well formed');
  end;
  return pg_catalog.jsonb_build_object('source', mapping ->> 'source', 'external_id', mapping ->> 'external_id',
    'type', rtype, 'code', found_code, 'already', false);
end;
$$;

grant execute on function kernel.add_variant(jsonb) to ledger_app;
grant execute on function kernel.close_variant(text) to ledger_app;
grant execute on function kernel.map_external_id(jsonb) to ledger_app;
