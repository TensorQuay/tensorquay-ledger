-- 0011: the organisation tree (milestone M3, task 1; docs/design/m3-access-structure.md).
--
-- A business is a tree of organisation units: one root, made with the business, and units under it. A location (a
-- quantity account) belongs to a unit; money and boundary accounts belong to the whole business. Every document has
-- one unit, and its entries and lines carry the same, set here and never by a caller. The kernel checks that the tree
-- is well formed; who may change it, or work in a unit, is control's question (M3, task 4).
--
-- The tree is ring 1A (foundation): it points to nothing above it, so a unit names the event that made it without a
-- foreign key to it. Every change to the tree raises the access epoch, which keeps cached access fresh (task 3).

create table foundation.org_unit (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  code              text not null check (code ~ '^[A-Z][A-Z0-9-]{0,63}$'),
  name              text not null check (length(btrim(name)) > 0),
  kind              text not null check (kind ~ '^[a-z][a-z0-9-]{0,30}$'),
  parent_id         uuid,
  -- the ids from the root down to this unit: "this unit and everything under it" is one comparison of prefixes
  path              text not null check (path ~ '^(/[0-9a-f-]{36})+/$'),
  status            text not null default 'open' check (status in ('open', 'closed')),
  created_event_id  uuid,
  primary key (business_id, id),
  unique (business_id, code),
  foreign key (business_id, parent_id) references foundation.org_unit (business_id, id),
  -- the root comes with the business; every other unit with an event
  check ((parent_id is null) = (created_event_id is null))
);
create unique index org_unit_one_root on foundation.org_unit (business_id) where parent_id is null;

-- One number per business, raised in the same transaction as any change to who may see what. A cache of access is
-- used only while the number it was made under is still the number (design, section 6.2).
create table foundation.access_epoch (
  business_id  uuid primary key references foundation.business (id),
  value        bigint not null default 0
);

create function foundation.business_born() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  root uuid := uuidv7();
begin
  insert into foundation.org_unit (business_id, id, code, name, kind, parent_id, path)
  values (new.id, root, 'ROOT', new.name, 'business', null, '/' || root || '/');
  insert into foundation.access_epoch (business_id, value) values (new.id, 0);
  return null;
end;
$$;
create trigger business_born after insert on foundation.business
  for each row execute function foundation.business_born();

-- the businesses that exist already get their root and their epoch
insert into foundation.org_unit (business_id, id, code, name, kind, parent_id, path)
select s.business_id, s.root, 'ROOT', s.name, 'business', null, '/' || s.root || '/'
  from (select b.id as business_id, uuidv7() as root, b.name from foundation.business b
         where not exists (select 1 from foundation.org_unit u where u.business_id = b.id)) s;
insert into foundation.access_epoch (business_id, value)
select b.id, 0 from foundation.business b where not exists (select 1 from foundation.access_epoch e where e.business_id = b.id);

create function kernel.root_unit(b uuid) returns uuid
language sql stable
set search_path = pg_catalog, pg_temp
as $$ select u.id from foundation.org_unit u where u.business_id = b and u.parent_id is null $$;

-- Locations, documents, entries and lines take their unit. What exists already is the root's: the history tables refuse
-- every update, so their guards step aside for this one statement each, inside this migration's transaction.
alter table kernel.account add column org_unit_id uuid,
  add foreign key (business_id, org_unit_id) references foundation.org_unit (business_id, id);
update kernel.account a set org_unit_id = kernel.root_unit(a.business_id) where a.kind = 'quantity';
alter table kernel.account add constraint account_location_has_unit check ((kind = 'quantity') = (org_unit_id is not null));

alter table kernel.document add column org_unit_id uuid,
  add foreign key (business_id, org_unit_id) references foundation.org_unit (business_id, id);
update kernel.document d set org_unit_id = kernel.root_unit(d.business_id);
alter table kernel.document alter column org_unit_id set not null;

alter table kernel.entry add column org_unit_id uuid,
  add foreign key (business_id, org_unit_id) references foundation.org_unit (business_id, id);
alter table kernel.entry disable trigger entry_unchangeable;
update kernel.entry e set org_unit_id = coalesce(
  (select d.org_unit_id from kernel.document d where d.business_id = e.business_id and d.id = e.document_id),
  kernel.root_unit(e.business_id));
alter table kernel.entry enable trigger entry_unchangeable;
alter table kernel.entry alter column org_unit_id set not null;

alter table kernel.entry_line add column org_unit_id uuid,
  add foreign key (business_id, org_unit_id) references foundation.org_unit (business_id, id);
alter table kernel.entry_line disable trigger entry_line_unchangeable;
update kernel.entry_line l set org_unit_id =
  (select e.org_unit_id from kernel.entry e where e.business_id = l.business_id and e.id = l.entry_id);
alter table kernel.entry_line enable trigger entry_line_unchangeable;
alter table kernel.entry_line alter column org_unit_id set not null;
create index document_unit_key on kernel.document (business_id, org_unit_id);
create index entry_line_unit_key on kernel.entry_line (business_id, org_unit_id);

-- An entry is in its document's unit, and a line in its entry's: set here, whatever an insert says.
create function kernel.entry_takes_its_unit() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  new.org_unit_id := coalesce(
    (select d.org_unit_id from kernel.document d where d.business_id = new.business_id and d.id = new.document_id),
    kernel.root_unit(new.business_id));
  return new;
end;
$$;
create trigger entry_takes_its_unit before insert on kernel.entry
  for each row execute function kernel.entry_takes_its_unit();

create function kernel.line_takes_its_unit() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  new.org_unit_id := (select e.org_unit_id from kernel.entry e where e.business_id = new.business_id and e.id = new.entry_id);
  return new;
end;
$$;
create trigger line_takes_its_unit before insert on kernel.entry_line
  for each row execute function kernel.line_takes_its_unit();

create function kernel.raise_access_epoch() returns void
language sql
set search_path = pg_catalog, pg_temp
as $$ update foundation.access_epoch set value = value + 1 where business_id = foundation.current_business() $$;

-- The unit of a new journal (design, section 6.1): the one asked for, else the nearest unit that holds every location
-- the lines touch, else the root. A unit asked for must hold every location; a line that names a unit names this one;
-- a location of a closed unit takes no new document. Reads the lines write_entry has checked, in pg_temp.entry_lines_m2.
create function kernel.unit_for_entry(entry jsonb) returns uuid
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  chosen record;
  loc record;
  line jsonb;
  n integer := 0;
  has_locations boolean;
begin
  select exists (select 1 from pg_temp.entry_lines_m2 l join kernel.account a on a.business_id = b and a.id = l.account_id
                  where a.org_unit_id is not null) into has_locations;
  if entry ->> 'unit' is not null then
    select u.id, u.code, u.path into chosen from foundation.org_unit u
     where u.business_id = b and u.code = pg_catalog.upper(entry ->> 'unit');
    if not found then
      perform kernel.invalid(pg_catalog.format('the unit %s does not exist', entry ->> 'unit'));
    end if;
  elsif has_locations then
    select u.id, u.code, u.path into chosen from foundation.org_unit u
     where u.business_id = b
       and not exists (select 1 from pg_temp.entry_lines_m2 l
                         join kernel.account a on a.business_id = b and a.id = l.account_id
                         join foundation.org_unit lu on lu.business_id = b and lu.id = a.org_unit_id
                        where not pg_catalog.starts_with(lu.path, u.path))
     order by pg_catalog.length(u.path) desc
     limit 1;
  else
    select u.id, u.code, u.path into chosen from foundation.org_unit u where u.business_id = b and u.parent_id is null;
  end if;

  for loc in
    select distinct a.code, lu.code as unit_code, lu.path, lu.status
      from pg_temp.entry_lines_m2 l
      join kernel.account a on a.business_id = b and a.id = l.account_id
      join foundation.org_unit lu on lu.business_id = b and lu.id = a.org_unit_id
  loop
    if not pg_catalog.starts_with(loc.path, chosen.path) then
      perform kernel.invalid(pg_catalog.format('the location %s is in %s, which is not in the unit %s',
        loc.code, loc.unit_code, chosen.code));
    end if;
    if loc.status = 'closed' then
      perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', loc.unit_code, 'account', loc.code),
        pg_catalog.format('the unit %s is closed: its location %s takes no new document', loc.unit_code, loc.code));
    end if;
  end loop;

  for line in select * from pg_catalog.jsonb_array_elements(entry -> 'lines') loop
    n := n + 1;
    if line ->> 'unit' is not null and pg_catalog.upper(line ->> 'unit') <> chosen.code then
      perform kernel.invalid(pg_catalog.format('line %s: a line is in its document''s unit, %s, not in %s',
        n, chosen.code, line ->> 'unit'));
    end if;
  end loop;
  return chosen.id;
end;
$$;

-- A document takes its unit, which must be open.
create function kernel.create_document(doc_type text, status text, effective timestamptz, unit uuid)
returns table (id uuid, number text)
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  counter kernel.numbering;
  doc_id uuid;
  doc_number text;
  the_unit record;
begin
  -- shared: a unit cannot close while a document is made in it (design, section 6.3)
  select u.code, u.status into the_unit from foundation.org_unit u where u.business_id = b and u.id = unit for share;
  if not found then
    perform kernel.invalid('a document needs a unit');
  end if;
  if the_unit.status = 'closed' then
    perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', the_unit.code),
      pg_catalog.format('the unit %s is closed: it takes no new document', the_unit.code));
  end if;
  select * into counter from kernel.numbering n where n.business_id = b and n.doc_type = doc_type for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('documents of type %s have no numbering', doc_type));
  end if;
  doc_number := counter.prefix || pg_catalog.lpad(counter.next_no::text, 6, '0');
  update kernel.numbering n set next_no = n.next_no + 1 where n.business_id = b and n.doc_type = doc_type;
  insert into kernel.document (business_id, doc_type, number, status, effective_at, created_event_id, org_unit_id)
  values (b, doc_type, doc_number, status, effective, ev, unit)
  returning document.id into doc_id;
  insert into kernel.document_status (business_id, document_id, seq, status, event_id)
  values (b, doc_id, 1, status, ev);
  return query select doc_id, doc_number;
end;
$$;

-- A location belongs to a unit (add_record of 0005, with the unit).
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
  unit_row record;
  unit_id uuid;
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
    -- a location (a quantity account) belongs to a unit, the root when none is given; money and boundary accounts
    -- belong to the whole business (M3, task 1)
    if account_kind = 'quantity' then
      select u.id, u.code, u.status into unit_row from foundation.org_unit u
       where u.business_id = b and (case when record ->> 'unit' is null then u.parent_id is null
                                         else u.code = pg_catalog.upper(record ->> 'unit') end)
       for share;
      if not found then
        perform kernel.invalid(pg_catalog.format('account %s: the unit %s does not exist', code, record ->> 'unit'));
      end if;
      if unit_row.status = 'closed' then
        perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', unit_row.code),
          pg_catalog.format('the unit %s is closed: it takes no new location', unit_row.code));
      end if;
      unit_id := unit_row.id;
    elsif record ->> 'unit' is not null then
      perform kernel.invalid(pg_catalog.format(
        'account %s: only a location (a quantity account) belongs to a unit; a %s account belongs to the whole business',
        code, account_kind));
    end if;
    if exists (select 1 from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(code)) then
      perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'account', 'code', code),
        pg_catalog.format('the code %s is already used by an account', code));
    end if;
    begin
      insert into kernel.account (business_id, kind, code, name, currency, allow_negative, created_event_id, org_unit_id)
      values (b, account_kind, code, coalesce(record ->> 'name', code), currency, allow_negative, ev, unit_id)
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

-- A new journal takes its unit (write_entry of 0010, with the unit).
create or replace function kernel.write_entry(entry jsonb, resolves uuid) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  entry_kind text := entry ->> 'kind';
  effective timestamptz;
  entry_id uuid;
  line jsonb;
  n integer := 0;
  acc record;
  vid uuid;
  q numeric(28, 4);
  m bigint;
  cur text;
  off record;
  bal record;
  old_q numeric(28, 4);
  old_m bigint;
  sku_of text;
  pid uuid;
  for_whom text;
  is_pending boolean;
  expires timestamptz;
  old_pq numeric(28, 4);
  old_pm bigint;
  asked_q numeric(28, 4);
  asked_m bigint;
  short boolean;
  doc record;
  unit_code text;
begin
  begin
    is_pending := coalesce((entry ->> 'pending')::boolean, false);
  exception when others then
    perform kernel.invalid(pg_catalog.format('pending is %s: write true or false', entry ->> 'pending'));
  end;
  if entry ->> 'expires_at' is not null then
    if not is_pending then
      perform kernel.invalid('only a hold has a time limit: expires_at goes with pending');
    end if;
    begin
      expires := (entry ->> 'expires_at')::timestamptz;
    exception when others then
      perform kernel.invalid(pg_catalog.format('%s is not a time', entry ->> 'expires_at'));
    end;
  end if;
  if entry_kind is null or entry_kind not in ('money', 'quantity') then
    perform kernel.invalid('an entry is of kind money or quantity');
  end if;
  if pg_catalog.jsonb_typeof(entry -> 'lines') is distinct from 'array'
     or pg_catalog.jsonb_array_length(entry -> 'lines') < 2 then
    perform kernel.invalid('an entry needs at least two lines');
  end if;
  begin
    effective := coalesce((entry ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
  exception when others then
    perform kernel.invalid(pg_catalog.format('%s is not a time', entry ->> 'effective_at'));
  end;

  -- read and check every line before anything is written
  create temporary table if not exists pg_temp.entry_lines_m2 (
    line_no integer, account_id uuid, account_code text, allow_negative boolean,
    variant_id uuid, sku text, quantity numeric(28, 4), amount_minor bigint, currency text,
    party_id uuid, party_code text
  ) on commit drop;
  delete from pg_temp.entry_lines_m2;

  for line in select * from pg_catalog.jsonb_array_elements(entry -> 'lines') loop
    n := n + 1;
    select a.id, a.code, a.kind, a.currency, a.allow_negative into acc
      from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(line ->> 'account');
    if not found then
      perform kernel.invalid(pg_catalog.format('line %s: the account %s does not exist', n, coalesce(line ->> 'account', '(none)')));
    end if;
    vid := null; q := null; m := null; cur := null; pid := null;
    -- the party the line is kept under: the sub-ledger (who owes, whose leave)
    if line ->> 'party' is not null then
      -- a merged party leads to its survivor (M2, task 8)
      select coalesce(p.merged_into_id, p.id) into pid from kernel.party p
        where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(line ->> 'party');
      if not found then
        perform kernel.invalid(pg_catalog.format('line %s: the party %s does not exist', n, line ->> 'party'));
      end if;
    end if;
    if entry_kind = 'quantity' then
      select v.id into vid from kernel.item_variant v
        where v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(line ->> 'sku');
      if not found then
        perform kernel.invalid(pg_catalog.format('line %s: the sku %s does not exist', n, coalesce(line ->> 'sku', '(none)')));
      end if;
      if acc.kind = 'money' then
        perform kernel.invalid(pg_catalog.format('line %s: %s is a money account', n, acc.code));
      end if;
      begin
        q := (line ->> 'quantity')::numeric(28, 4);
      exception when others then
        perform kernel.invalid(pg_catalog.format('line %s: %s is not a quantity', n, line ->> 'quantity'));
      end;
      if q is null or q = 0 then
        perform kernel.invalid(pg_catalog.format('line %s: a quantity line moves something', n));
      end if;
    else
      if acc.kind <> 'money' then
        perform kernel.invalid(pg_catalog.format('line %s: %s is not a money account', n, acc.code));
      end if;
      begin
        m := (line ->> 'amount_minor')::bigint;
      exception when others then
        perform kernel.invalid(pg_catalog.format('line %s: %s is not an amount', n, line ->> 'amount_minor'));
      end;
      cur := line ->> 'currency';
      if m is null or m = 0 then
        perform kernel.invalid(pg_catalog.format('line %s: a money line moves something', n));
      end if;
      if cur is distinct from acc.currency then
        perform kernel.invalid(pg_catalog.format('line %s: %s holds %s, not %s', n, acc.code, acc.currency, coalesce(cur, '(none)')));
      end if;
    end if;
    insert into pg_temp.entry_lines_m2
    values (n, acc.id, acc.code, acc.allow_negative, vid, line ->> 'sku', q, m, cur, pid, line ->> 'party');
  end loop;

  -- an entry balances for each item and in each currency
  for off in
    select l.sku as what, null::text as currency, pg_catalog.sum(l.quantity)::text as off_by
      from pg_temp.entry_lines_m2 l where l.variant_id is not null
      group by l.variant_id, l.sku having pg_catalog.sum(l.quantity) <> 0
    union all
    select null, l.currency, pg_catalog.sum(l.amount_minor)::text
      from pg_temp.entry_lines_m2 l where l.variant_id is null
      group by l.currency having pg_catalog.sum(l.amount_minor) <> 0
  loop
    if off.currency is not null then
      perform kernel.refuse('entry.balances', pg_catalog.jsonb_build_object('currency', off.currency, 'off_by', off.off_by),
        pg_catalog.format('the entry does not balance in %s: it is off by %s', off.currency, off.off_by));
    else
      perform kernel.refuse('entry.balances', pg_catalog.jsonb_build_object('sku', off.what, 'off_by', off.off_by),
        pg_catalog.format('the entry does not balance for %s: it is off by %s', off.what, off.off_by));
    end if;
  end loop;

  -- every journal is a document: a new one takes the next number; the post of a hold belongs to the hold's document
  if entry ? 'reverses_entry_id' then
    -- a reversal: under the document of the entry it reverses (only kernel.reverse_event sets this; post_entry strips it)
    select d.id, d.number into doc from kernel.entry o join kernel.document d on d.business_id = o.business_id and d.id = o.document_id
     where o.business_id = b and o.id = (entry ->> 'reverses_entry_id')::uuid;
  elsif resolves is null then
    select * into doc from kernel.create_document('journal', case when is_pending then 'pending' else 'posted' end, effective,
                                                  kernel.unit_for_entry(entry));
  else
    select d.id, d.number into doc from kernel.entry h join kernel.document d on d.business_id = h.business_id and d.id = h.document_id
     where h.business_id = b and h.id = resolves;
  end if;
  insert into kernel.entry (business_id, event_id, kind, phase, effective_at, resolves_entry_id, expires_at, document_id,
                            reverses_entry_id)
  values (b, ev, entry_kind, case when is_pending then 'pending' else 'posted' end, effective, resolves, expires, doc.id,
          (entry ->> 'reverses_entry_id')::uuid)
  returning id into entry_id;
  insert into kernel.entry_line (business_id, entry_id, line_no, account_id, variant_id, quantity, amount_minor, currency, party_id)
  select b, entry_id, l.line_no, l.account_id, l.variant_id, l.quantity, l.amount_minor, l.currency, l.party_id
    from pg_temp.entry_lines_m2 l;

  -- the balances, under row locks taken in a fixed order (account, then variant or currency, then party), so that two entries
  -- touching the same balances cannot wait on each other
  for bal in
    select l.account_id, pg_catalog.min(l.account_code) as account_code, pg_catalog.bool_or(l.allow_negative) as allow_negative,
           l.variant_id, pg_catalog.min(l.sku) as sku, l.currency, l.party_id, pg_catalog.min(l.party_code) as party_code,
           coalesce(pg_catalog.sum(l.quantity), 0) as dq, coalesce(pg_catalog.sum(l.amount_minor), 0) as dm,
           coalesce(pg_catalog.sum(case when l.quantity < 0 then -l.quantity end), 0) as out_q,
           coalesce(pg_catalog.sum(case when l.amount_minor < 0 then -l.amount_minor end), 0) as out_m
      from pg_temp.entry_lines_m2 l
      group by l.account_id, l.variant_id, l.currency, l.party_id
      order by l.account_id, l.variant_id nulls first, l.currency nulls first, l.party_id nulls first
  loop
    select k.quantity_posted, k.amount_posted_minor, k.quantity_pending_out, k.amount_pending_out_minor
      into old_q, old_m, old_pq, old_pm
      from kernel.balance k
      where k.business_id = b and k.account_id = bal.account_id
        and k.variant_id is not distinct from bal.variant_id and k.currency is not distinct from bal.currency
        and k.party_id is not distinct from bal.party_id
      for update;
    if not found then
      old_q := 0; old_m := 0; old_pq := 0; old_pm := 0;
      insert into kernel.balance (business_id, account_id, variant_id, currency, party_id, quantity_posted, amount_posted_minor, updated_event_id)
      values (b, bal.account_id, bal.variant_id, bal.currency, bal.party_id, 0, 0, ev);
    end if;
    -- the floor is on what is available: posted minus what holds have reserved (M2, task 4). A hold asks for what its
    -- lines take out; a posted entry for what it moves.
    if is_pending then
      short := old_q - old_pq - bal.out_q < 0 or old_m - old_pm - bal.out_m < 0;
      asked_q := bal.out_q; asked_m := bal.out_m;
    else
      short := old_q + bal.dq - old_pq < 0 or old_m + bal.dm - old_pm < 0;
      asked_q := -bal.dq; asked_m := -bal.dm;
    end if;
    if not bal.allow_negative and short then
      for_whom := case when bal.party_code is null then '' else ' for ' || bal.party_code end;
      if bal.variant_id is not null then
        perform kernel.refuse('account.no-negative',
          pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('account', bal.account_code, 'sku', bal.sku,
            'available', (old_q - old_pq)::numeric(28, 4)::text, 'asked', asked_q::numeric(28, 4)::text, 'party', bal.party_code)),
          pg_catalog.format('%s has %s of %s%s available; the entry takes %s', bal.account_code, (old_q - old_pq)::numeric(28, 4),
            bal.sku, for_whom, asked_q::numeric(28, 4)));
      else
        perform kernel.refuse('account.no-negative',
          pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('account', bal.account_code, 'currency', bal.currency,
            'available', old_m - old_pm, 'asked', asked_m, 'party', bal.party_code)),
          pg_catalog.format('%s has %s %s%s available; the entry takes %s', bal.account_code, old_m - old_pm, bal.currency,
            for_whom, asked_m));
      end if;
    end if;
    update kernel.balance k
       set quantity_posted = k.quantity_posted + case when is_pending then 0 else bal.dq end,
           amount_posted_minor = k.amount_posted_minor + case when is_pending then 0 else bal.dm end,
           quantity_pending_out = k.quantity_pending_out + case when is_pending then bal.out_q else 0 end,
           amount_pending_out_minor = k.amount_pending_out_minor + case when is_pending then bal.out_m else 0 end,
           version = k.version + 1,
           updated_event_id = ev
     where k.business_id = b and k.account_id = bal.account_id
       and k.variant_id is not distinct from bal.variant_id and k.currency is not distinct from bal.currency
       and k.party_id is not distinct from bal.party_id;
  end loop;

  select u.code into unit_code from kernel.document d join foundation.org_unit u on u.business_id = d.business_id and u.id = d.org_unit_id
   where d.business_id = b and d.id = doc.id;
  return pg_catalog.jsonb_build_object('entry_id', entry_id, 'lines', n,
    'phase', case when is_pending then 'pending' else 'posted' end, 'document', doc.number, 'unit', unit_code);
end;
$$;

-- The four doors of the tree. Each locks the rows it judges, so that two changes cannot cross.
create function kernel.add_unit(unit jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := unit ->> 'code';
  parent record;
  new_id uuid := uuidv7();
begin
  if code is null or unit ->> 'name' is null then
    perform kernel.invalid('a unit needs a code and a name');
  end if;
  select u.id, u.code, u.path, u.status into parent from foundation.org_unit u
   where u.business_id = b and u.code = pg_catalog.upper(coalesce(unit ->> 'under', 'ROOT'))
   for share;
  if not found then
    perform kernel.invalid(pg_catalog.format('the unit %s does not exist', unit ->> 'under'));
  end if;
  if parent.status = 'closed' then
    perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', parent.code),
      pg_catalog.format('the unit %s is closed: nothing new goes under it', parent.code));
  end if;
  if exists (select 1 from foundation.org_unit u where u.business_id = b and u.code = pg_catalog.upper(code)) then
    perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'unit', 'code', code),
      pg_catalog.format('the code %s is already used by a unit', code));
  end if;
  begin
    insert into foundation.org_unit (business_id, id, code, name, kind, parent_id, path, created_event_id)
    values (b, new_id, code, unit ->> 'name', coalesce(unit ->> 'kind', 'unit'), parent.id, parent.path || new_id || '/', ev);
  exception when check_violation then
    perform kernel.invalid(pg_catalog.format(
      'unit %s is not well formed: a code is capital letters, digits and dashes; a kind is lower-case words', code));
  end;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_build_object('kind', 'unit', 'id', new_id, 'code', code, 'under', parent.code);
end;
$$;

create function kernel.update_unit(unit jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  found_unit record;
begin
  select u.id, u.code into found_unit from foundation.org_unit u
   where u.business_id = b and u.code = pg_catalog.upper(unit ->> 'unit') for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('the unit %s does not exist', unit ->> 'unit'));
  end if;
  begin
    update foundation.org_unit u
       set name = coalesce(unit ->> 'name', u.name), kind = coalesce(unit ->> 'kind', u.kind)
     where u.business_id = b and u.id = found_unit.id;
  exception when check_violation then
    perform kernel.invalid(pg_catalog.format('unit %s: a name is not empty; a kind is lower-case words', found_unit.code));
  end;
  return pg_catalog.jsonb_build_object('kind', 'unit', 'id', found_unit.id, 'code', found_unit.code);
end;
$$;

create function kernel.move_unit(unit jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  moved record;
  target record;
  old_parent text;
  new_path text;
begin
  -- both rows locked, always in the order of their ids, so two moves cannot wait on each other
  perform 1 from foundation.org_unit u
   where u.business_id = b and u.code in (pg_catalog.upper(unit ->> 'unit'), pg_catalog.upper(unit ->> 'under'))
   order by u.id for update;
  select u.* into moved from foundation.org_unit u where u.business_id = b and u.code = pg_catalog.upper(unit ->> 'unit');
  if not found then
    perform kernel.invalid(pg_catalog.format('the unit %s does not exist', unit ->> 'unit'));
  end if;
  if moved.parent_id is null then
    perform kernel.refuse('unit.root', pg_catalog.jsonb_build_object('unit', moved.code),
      pg_catalog.format('%s is the root: it is never moved or closed', moved.code));
  end if;
  select u.* into target from foundation.org_unit u where u.business_id = b and u.code = pg_catalog.upper(unit ->> 'under');
  if not found then
    perform kernel.invalid(pg_catalog.format('the unit %s does not exist', unit ->> 'under'));
  end if;
  if pg_catalog.starts_with(target.path, moved.path) then
    perform kernel.refuse('unit.no-cycle', pg_catalog.jsonb_build_object('unit', moved.code, 'under', target.code),
      pg_catalog.format('%s is %s or under it: a unit cannot move under itself', target.code, moved.code));
  end if;
  if target.status = 'closed' then
    perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', target.code),
      pg_catalog.format('the unit %s is closed: nothing new goes under it', target.code));
  end if;
  select u.code into old_parent from foundation.org_unit u where u.business_id = b and u.id = moved.parent_id;
  new_path := target.path || moved.id || '/';
  -- the moved unit and everything under it: their paths now begin under the new parent
  update foundation.org_unit u set path = new_path || pg_catalog.substr(u.path, pg_catalog.length(moved.path) + 1)
   where u.business_id = b and pg_catalog.starts_with(u.path, moved.path);
  update foundation.org_unit u set parent_id = target.id where u.business_id = b and u.id = moved.id;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_build_object('kind', 'unit', 'id', moved.id, 'code', moved.code, 'under', target.code,
    'was_under', old_parent);
end;
$$;

create function kernel.close_unit(unit jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  closing record;
  open_children integer;
  open_documents integer;
begin
  select u.* into closing from foundation.org_unit u
   where u.business_id = b and u.code = pg_catalog.upper(unit ->> 'unit') for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('the unit %s does not exist', unit ->> 'unit'));
  end if;
  if closing.parent_id is null then
    perform kernel.refuse('unit.root', pg_catalog.jsonb_build_object('unit', closing.code),
      pg_catalog.format('%s is the root: it is never moved or closed', closing.code));
  end if;
  if closing.status = 'closed' then
    return pg_catalog.jsonb_build_object('kind', 'unit', 'id', closing.id, 'code', closing.code, 'status', 'closed');
  end if;
  select pg_catalog.count(*) into open_children from foundation.org_unit c
   where c.business_id = b and c.parent_id = closing.id and c.status = 'open';
  if open_children > 0 then
    perform kernel.refuse('unit.open-children', pg_catalog.jsonb_build_object('unit', closing.code, 'open_units', open_children),
      pg_catalog.format('%s has %s open units under it: close them first', closing.code, open_children));
  end if;
  -- an open document, until documents of trade bring statuses of their own (M8): one that holds a hold not yet resolved
  select pg_catalog.count(distinct e.document_id) into open_documents from kernel.entry e
   where e.business_id = b and e.org_unit_id = closing.id and e.phase = 'pending'
     and not exists (select 1 from kernel.entry r where r.business_id = b and r.resolves_entry_id = e.id);
  if open_documents > 0 then
    perform kernel.refuse('unit.open-documents',
      pg_catalog.jsonb_build_object('unit', closing.code, 'open_documents', open_documents),
      pg_catalog.format('%s has %s open documents: resolve them first', closing.code, open_documents));
  end if;
  update foundation.org_unit u set status = 'closed' where u.business_id = b and u.id = closing.id;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_build_object('kind', 'unit', 'id', closing.id, 'code', closing.code, 'status', 'closed');
end;
$$;

drop function kernel.create_document(text, text, timestamptz);

grant execute on function kernel.add_unit(jsonb) to ledger_app;
grant execute on function kernel.update_unit(jsonb) to ledger_app;
grant execute on function kernel.move_unit(jsonb) to ledger_app;
grant execute on function kernel.close_unit(jsonb) to ledger_app;
