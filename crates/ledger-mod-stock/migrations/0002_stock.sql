-- The stock module's tables and functions (milestone M8, task 4; design `m8-shop-track.md`, sections 18.2.3 to
-- 18.2.9). The service reads the tables under row security; it writes them only through these functions, in the
-- command's own transaction, so a command is still one event. Each function that locks a row of this schema locks it
-- first, before any kernel lock (step 0 of the lock order, 18.2.9); no kernel function or trigger locks one.
-- The kernel's part of every document is kernel.record_stock (core migration 0063); the accounts it moves are the
-- stock pack's settings, read here in the command's transaction.

-- ---------------------------------------------------------------- the tables

-- The kinds of location: the module's own words, for every business.
create table mod_stock.location_kind (
  code  text primary key check (code ~ '^[a-z][a-z-]{0,30}$')
);
insert into mod_stock.location_kind (code) values ('shop'), ('stockroom'), ('in-transit');

-- A location's kind. A quantity account with no row is a shop.
create table mod_stock.location (
  business_id       uuid not null references foundation.business (id),
  account_id        uuid not null,
  kind              text not null references mod_stock.location_kind (code),
  created_event_id  uuid not null,
  primary key (business_id, account_id),
  foreign key (business_id, account_id) references kernel.account (business_id, id),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id) deferrable initially deferred
);

create table mod_stock.count (
  business_id          uuid not null references foundation.business (id),
  document_id          uuid not null,
  location_account_id  uuid not null,
  status               text not null check (status in ('open', 'posted', 'cancelled')),
  created_event_id     uuid not null,
  primary key (business_id, document_id),
  foreign key (business_id, document_id) references kernel.document (business_id, id),
  foreign key (business_id, location_account_id) references kernel.account (business_id, id),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id) deferrable initially deferred
);
-- one open count per location
create unique index count_one_open on mod_stock.count (business_id, location_account_id) where status = 'open';

-- append-only: a variant recorded twice keeps both rows; the post takes the latest
create table mod_stock.count_line (
  business_id        uuid not null references foundation.business (id),
  document_id        uuid not null,
  seq                bigint generated always as identity,
  variant_id         uuid not null,
  counted            numeric(28, 4) not null check (counted >= 0),
  on_hand_at_record  numeric(28, 4) not null,
  recorded_event_id  uuid not null,
  recorded_at        timestamptz not null default pg_catalog.clock_timestamp(),
  primary key (business_id, document_id, seq),
  foreign key (business_id, document_id) references mod_stock.count (business_id, document_id),
  foreign key (business_id, variant_id) references kernel.item_variant (business_id, id),
  foreign key (business_id, recorded_event_id) references kernel.event (business_id, id) deferrable initially deferred
);
create trigger count_line_unchangeable before update or delete or truncate on mod_stock.count_line
  for each statement execute function kernel.refuse_change();

create table mod_stock.transfer (
  business_id      uuid not null references foundation.business (id),
  document_id      uuid not null,
  from_account_id  uuid not null,
  to_account_id    uuid not null,
  primary key (business_id, document_id),
  foreign key (business_id, document_id) references kernel.document (business_id, id),
  foreign key (business_id, from_account_id) references kernel.account (business_id, id),
  foreign key (business_id, to_account_id) references kernel.account (business_id, id)
);

create table mod_stock.transfer_line (
  business_id  uuid not null references foundation.business (id),
  document_id  uuid not null,
  variant_id   uuid not null,
  sent         numeric(28, 4) not null check (sent > 0),
  arrived      numeric(28, 4) not null default 0 check (arrived >= 0),
  lost         numeric(28, 4) not null default 0 check (lost >= 0),
  primary key (business_id, document_id, variant_id),
  foreign key (business_id, document_id) references mod_stock.transfer (business_id, document_id),
  foreign key (business_id, variant_id) references kernel.item_variant (business_id, id),
  -- what is left in transit is never below zero
  check (sent - arrived - lost >= 0)
);

create table mod_stock.reorder_point (
  business_id          uuid not null references foundation.business (id),
  variant_id           uuid not null,
  location_account_id  uuid not null,
  min_qty              numeric(28, 4) not null check (min_qty > 0),
  target_qty           numeric(28, 4) not null,
  version              bigint not null default 1,
  updated_event_id     uuid not null,
  primary key (business_id, variant_id, location_account_id),
  foreign key (business_id, variant_id) references kernel.item_variant (business_id, id),
  foreign key (business_id, location_account_id) references kernel.account (business_id, id),
  foreign key (business_id, updated_event_id) references kernel.event (business_id, id) deferrable initially deferred,
  check (target_qty >= min_qty)
);

-- row security: by the business; a location's rows by its unit, so staff see their shop
create function mod_stock.sees_location(b uuid, account uuid) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select exists (select 1 from kernel.account a where a.business_id = b and a.id = account
                    and (a.org_unit_id is null or foundation.sees_unit(a.org_unit_id)))
$$;

alter table mod_stock.location enable row level security;
alter table mod_stock.count enable row level security;
alter table mod_stock.count_line enable row level security;
alter table mod_stock.transfer enable row level security;
alter table mod_stock.transfer_line enable row level security;
alter table mod_stock.reorder_point enable row level security;
create policy location_in_scope on mod_stock.location for select to ledger_app
  using (foundation.session_business_is(business_id) and mod_stock.sees_location(business_id, account_id));
create policy count_in_scope on mod_stock.count for select to ledger_app
  using (foundation.session_business_is(business_id) and mod_stock.sees_location(business_id, location_account_id));
create policy count_line_in_scope on mod_stock.count_line for select to ledger_app
  using (foundation.session_business_is(business_id)
         and exists (select 1 from mod_stock.count c where c.business_id = count_line.business_id
                                                       and c.document_id = count_line.document_id));
create policy transfer_in_scope on mod_stock.transfer for select to ledger_app
  using (foundation.session_business_is(business_id)
         and (mod_stock.sees_location(business_id, from_account_id) or mod_stock.sees_location(business_id, to_account_id)));
create policy transfer_line_in_scope on mod_stock.transfer_line for select to ledger_app
  using (foundation.session_business_is(business_id)
         and exists (select 1 from mod_stock.transfer t where t.business_id = transfer_line.business_id
                                                         and t.document_id = transfer_line.document_id));
create policy reorder_point_in_scope on mod_stock.reorder_point for select to ledger_app
  using (foundation.session_business_is(business_id) and mod_stock.sees_location(business_id, location_account_id));
grant select on all tables in schema mod_stock to ledger_app;
grant execute on function mod_stock.sees_location(uuid, uuid) to ledger_app;

-- ---------------------------------------------------------------- helpers

-- A setting of the stock pack, today.
create function mod_stock.setting(code text) returns text
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select control.setting_on(code, (pg_catalog.now() at time zone x.time_zone)::date) ->> 'value'
    from foundation.business x where x.id = foundation.current_business()
$$;

-- The accounts a stock document moves: the stock pack's settings.
create function mod_stock.accounts() returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.jsonb_build_object(
    'inventory', mod_stock.setting('stock.inventory_account'),
    'received', mod_stock.setting('stock.received_account'),
    'losses', mod_stock.setting('stock.losses_account'),
    'supplier_boundary', mod_stock.setting('stock.supplier_boundary'),
    'adjust_boundary', mod_stock.setting('stock.adjust_boundary'),
    'transit', mod_stock.setting('stock.transit_location'))
$$;

-- A location's kind: a shop when it has no row.
create function mod_stock.kind_of(b uuid, account uuid) returns text
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce((select l.kind from mod_stock.location l where l.business_id = b and l.account_id = account), 'shop')
$$;

-- A document of a type named by its number or by the key of the command that made it (the world names a count by the
-- key of its stockcount.open); invalid input naming it otherwise. A number carries its type's prefix, so the two
-- never collide.
create function mod_stock.document_named(doc_type text, name text) returns kernel.document
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  d kernel.document;
begin
  select * into d from kernel.document x where x.business_id = b and x.doc_type = doc_type and x.number = name;
  if found then
    return d;
  end if;
  select x.* into d from kernel.document x
    join kernel.event e on e.business_id = x.business_id and e.id = x.created_event_id
   where x.business_id = b and x.doc_type = doc_type and e.idempotency_key = name
   order by x.number limit 1;
  if found then
    return d;
  end if;
  perform kernel.invalid(pg_catalog.format('there is no %s %s: name it by its number or by the key of the command that made it',
    pg_catalog.replace(doc_type, '_', ' '), coalesce(name, '(none)')));
  return d;
end;
$$;

-- On hand at a location, posted, as committed now.
create function mod_stock.on_hand_at(b uuid, account uuid, variant uuid) returns numeric
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.sum(k.quantity_posted), 0) from kernel.balance k
   where k.business_id = b and k.account_id = account and k.variant_id = variant
$$;

-- What is on its way to a location: what is left of the transfers in transit to it.
create function mod_stock.in_transit_to(b uuid, account uuid, variant uuid) returns numeric
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.sum(l.sent - l.arrived - l.lost), 0) from mod_stock.transfer t
    join mod_stock.transfer_line l on l.business_id = t.business_id and l.document_id = t.document_id
    join kernel.document d on d.business_id = t.business_id and d.id = t.document_id
   where t.business_id = b and t.to_account_id = account and l.variant_id = variant and d.status = 'in_transit'
$$;

-- The units a stock command lands in, which the actor's grants must reach (answer 3 of task 4): a sending lands where
-- it leaves, an arrival where it arrives; the transit location's unit never counts.
create function mod_stock.landing(command text, m jsonb) returns text[]
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  t record;
  code text;
begin
  if m ->> 'of' is not null then
    begin
      select tr.from_account_id, tr.to_account_id into t from mod_stock.transfer tr
       where tr.business_id = b and tr.document_id = (mod_stock.document_named('stock_move', m ->> 'of')).id;
    exception when others then
      return '{}';
    end;
    return array[(select a.org_unit_id::text from kernel.account a where a.business_id = b
                    and a.id = case when command = 'stock.move' then t.to_account_id else t.from_account_id end)];
  end if;
  -- a count lands at its location
  if m ->> 'count' is not null then
    begin
      return array(select a.org_unit_id::text from mod_stock.count c
                     join kernel.account a on a.business_id = c.business_id and a.id = c.location_account_id
                    where c.business_id = b and c.document_id = (mod_stock.document_named('stock_count', m ->> 'count')).id);
    exception when others then
      return '{}';
    end;
  end if;
  code := case when command = 'stock.move' then m ->> 'from'
               when command = 'location.add' then m ->> 'code'
               else m ->> 'location' end;
  return coalesce(array(select a.org_unit_id::text from kernel.account a
                         where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(code)
                           and a.org_unit_id is not null), '{}');
end;
$$;

-- ---------------------------------------------------------------- locations

create function mod_stock.add_location(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  added jsonb;
  a kernel.account;
begin
  if not exists (select 1 from mod_stock.location_kind k where k.code = m ->> 'kind') then
    perform kernel.invalid(pg_catalog.format('%s is not a kind of location: the kinds are %s', coalesce(m ->> 'kind', '(none)'),
      (select pg_catalog.string_agg(k.code, ', ' order by k.code) from mod_stock.location_kind k)));
  end if;
  added := kernel.add_account(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'code', m ->> 'code', 'name', m ->> 'name', 'kind', 'quantity', 'unit', m ->> 'unit',
    'allow_negative', coalesce((m ->> 'back_orders')::boolean, false))));
  select * into a from kernel.account x where x.business_id = b and x.id = (added ->> 'id')::uuid;
  insert into mod_stock.location (business_id, account_id, kind, created_event_id)
  values (b, a.id, m ->> 'kind', kernel.current_event_id());
  return pg_catalog.jsonb_build_object('location', a.code, 'kind', m ->> 'kind', 'back_orders', a.allow_negative,
    'unit', (select u.code from foundation.org_unit u where u.business_id = b and u.id = a.org_unit_id));
end;
$$;

create function mod_stock.set_location(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  a kernel.account;
  kind text;
  done jsonb;
begin
  if m ->> 'back_orders' is null then
    perform kernel.invalid('location.set takes back_orders, true or false');
  end if;
  select * into a from kernel.account x
   where x.business_id = b and pg_catalog.upper(x.code) = pg_catalog.upper(m ->> 'location') and x.kind = 'quantity';
  if not found then
    perform kernel.stock_location(m ->> 'location');
  end if;
  -- step 0: its location row, made the first time (a quantity account made before the module is a shop)
  insert into mod_stock.location (business_id, account_id, kind, created_event_id)
  values (b, a.id, 'shop', kernel.current_event_id()) on conflict do nothing;
  select l.kind into kind from mod_stock.location l where l.business_id = b and l.account_id = a.id for update;
  done := kernel.set_location_negative(a.code, (m ->> 'back_orders')::boolean);
  return done || pg_catalog.jsonb_build_object('kind', kind);
end;
$$;

-- ---------------------------------------------------------------- receive, move, adjust

create function mod_stock.receive(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  return kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'receipt', 'accounts', mod_stock.accounts(),
    'location', m ->> 'location', 'supplier', m ->> 'supplier', 'delivery_ref', m ->> 'delivery_ref',
    'lines', m -> 'lines')) - 'document_id';
end;
$$;

-- The transit location the settings name, or refused (stock.no-transit) naming the setting and its value.
create function mod_stock.transit() returns kernel.account
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  named text := mod_stock.setting('stock.transit_location');
  a kernel.account;
begin
  select * into a from kernel.account x
   where x.business_id = b and pg_catalog.upper(x.code) = pg_catalog.upper(named) and x.kind = 'quantity';
  if not found or mod_stock.kind_of(b, a.id) <> 'in-transit' then
    perform kernel.refuse('stock.no-transit', pg_catalog.jsonb_build_object('setting', 'stock.transit_location', 'value', named),
      pg_catalog.format('the setting stock.transit_location names %s, which is not an in-transit location: add one '
                        '(location.add --kind in-transit) or set the setting', coalesce(named, '(nothing)')));
  end if;
  return a;
end;
$$;

create function mod_stock.move(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  transit kernel.account;
  done jsonb;
  doc uuid;
  line jsonb;
begin
  if m ->> 'of' is not null then
    return mod_stock.transfer_arrive(m);
  end if;
  if not coalesce((m ->> 'by_transit')::boolean, false) then
    return kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'move', 'from', m ->> 'from', 'to', m ->> 'to',
                                                             'lines', m -> 'lines')) - 'document_id';
  end if;
  -- a transfer: to the transit location, kept as the module's transfer
  transit := mod_stock.transit();
  if pg_catalog.upper(m ->> 'to') = pg_catalog.upper(transit.code) or pg_catalog.upper(m ->> 'from') = pg_catalog.upper(transit.code) then
    perform kernel.invalid('a transfer goes from one location to another, through transit: name the two ends');
  end if;
  perform kernel.stock_location(m ->> 'to');
  if pg_catalog.upper(m ->> 'from') = pg_catalog.upper(m ->> 'to') then
    perform kernel.refuse('stock.same-location', pg_catalog.jsonb_build_object('location', m ->> 'from'),
      pg_catalog.format('%s is both where the stock leaves and where it goes', m ->> 'from'));
  end if;
  done := kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'move', 'from', m ->> 'from', 'to', transit.code,
                                                            'transfer', true, 'lines', m -> 'lines'));
  doc := (done ->> 'document_id')::uuid;
  insert into mod_stock.transfer (business_id, document_id, from_account_id, to_account_id)
  select b, doc, (kernel.stock_location(m ->> 'from')).id, (kernel.stock_location(m ->> 'to')).id;
  insert into mod_stock.transfer_line (business_id, document_id, variant_id, sent)
  select b, doc, v.id, pg_catalog.sum((l ->> 'quantity')::numeric)
    from pg_catalog.jsonb_array_elements(m -> 'lines') l
    join kernel.item_variant v on v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(l ->> 'sku')
   group by v.id;
  return done - 'document_id';
end;
$$;

-- The lines asked of a transfer (all that is left, by default), checked against what is left: refused
-- (stock.transfer-beyond) naming the SKU and what is left.
create function mod_stock.transfer_take(doc uuid, lines jsonb, how text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  asked jsonb := '[]'::jsonb;
  x record;
begin
  if lines is null or pg_catalog.jsonb_typeof(lines) <> 'array' or pg_catalog.jsonb_array_length(lines) = 0 then
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', v.sku, 'quantity', (t.sent - t.arrived - t.lost)::text)
                                         order by v.sku), '[]'::jsonb)
      into asked from mod_stock.transfer_line t
      join kernel.item_variant v on v.business_id = t.business_id and v.id = t.variant_id
     where t.business_id = b and t.document_id = doc and t.sent - t.arrived - t.lost > 0;
    return asked;
  end if;
  for x in select v.id, v.sku, (l ->> 'quantity')::numeric as q,
                  coalesce((select t.sent - t.arrived - t.lost from mod_stock.transfer_line t
                             where t.business_id = b and t.document_id = doc and t.variant_id = v.id), 0) as left_over
             from pg_catalog.jsonb_array_elements(lines) l
             left join kernel.item_variant v on v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(l ->> 'sku') loop
    if x.id is null then
      perform kernel.invalid('a line of the transfer names a sku that does not exist');
    end if;
    if x.q > x.left_over then
      perform kernel.refuse('stock.transfer-beyond',
        pg_catalog.jsonb_build_object('sku', x.sku, 'left', x.left_over::text, 'asked', x.q::text),
        pg_catalog.format('%s: %s of the transfer is left in transit, so %s cannot %s', x.sku,
                          pg_catalog.trim_scale(x.left_over), pg_catalog.trim_scale(x.q), how));
    end if;
  end loop;
  return lines;
end;
$$;

-- Whether nothing of the transfer is left once these lines are taken.
create function mod_stock.transfer_done(doc uuid, lines jsonb) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select not exists (
    select 1 from mod_stock.transfer_line t
     where t.business_id = foundation.current_business() and t.document_id = doc
       and t.sent - t.arrived - t.lost - coalesce((select pg_catalog.sum((l ->> 'quantity')::numeric)
                                                     from pg_catalog.jsonb_array_elements(lines) l
                                                     join kernel.item_variant v on v.business_id = t.business_id
                                                      and v.id = t.variant_id and pg_catalog.upper(v.sku) = pg_catalog.upper(l ->> 'sku')), 0) > 0)
$$;

create function mod_stock.transfer_arrive(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  d kernel.document;
  t mod_stock.transfer;
  lines jsonb;
  done jsonb;
begin
  d := mod_stock.document_named('stock_move', m ->> 'of');
  -- step 0: the transfer's row, before any kernel lock (an arrival's)
  select * into t from mod_stock.transfer x where x.document_id = d.id and x.business_id = b for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('%s is a move, not a transfer through transit', d.number));
  end if;
  perform kernel.stock_status_is((select x from kernel.document x where x.business_id = b and x.id = d.id), 'in_transit');
  lines := mod_stock.transfer_take(d.id, m -> 'lines', 'arrive');
  done := kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'arrival', 'of', d.number, 'accounts', mod_stock.accounts(),
    'to', (select a.code from kernel.account a where a.business_id = b and a.id = t.to_account_id),
    'close_of', mod_stock.transfer_done(d.id, lines), 'lines', lines));
  update mod_stock.transfer_line x set arrived = x.arrived + l.q
    from (select v.id, pg_catalog.sum((j ->> 'quantity')::numeric) as q from pg_catalog.jsonb_array_elements(lines) j
            join kernel.item_variant v on v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(j ->> 'sku')
           group by v.id) l
   where x.business_id = b and x.document_id = d.id and x.variant_id = l.id;
  return (done - 'document_id') || pg_catalog.jsonb_build_object('transfer', d.number);
end;
$$;

create function mod_stock.transfer_loss(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  d kernel.document;
  t mod_stock.transfer;
  lines jsonb;
  done jsonb;
  transit kernel.account;
begin
  d := mod_stock.document_named('stock_move', m ->> 'of');
  -- step 0: the transfer's row, before any kernel lock
  select * into t from mod_stock.transfer x where x.business_id = b and x.document_id = d.id for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('%s is a move, not a transfer through transit', d.number));
  end if;
  transit := mod_stock.transit();
  if m ->> 'location' is not null and pg_catalog.upper(m ->> 'location') <> pg_catalog.upper(transit.code) then
    perform kernel.invalid(pg_catalog.format('a loss of transfer %s is at the transit location, %s', d.number, transit.code));
  end if;
  perform kernel.stock_status_is((select x from kernel.document x where x.business_id = b and x.id = d.id), 'in_transit');
  lines := mod_stock.transfer_take(d.id, m -> 'lines', 'be lost');
  done := kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'adjustment', 'reason', 'lost', 'location', transit.code,
    'accounts', mod_stock.accounts(), 'of', d.number, 'close_of', mod_stock.transfer_done(d.id, lines),
    'lines', (select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', l ->> 'sku',
                                                                        'quantity', (-(l ->> 'quantity')::numeric)::text))
                from pg_catalog.jsonb_array_elements(lines) l)));
  update mod_stock.transfer_line x set lost = x.lost + l.q
    from (select v.id, pg_catalog.sum((j ->> 'quantity')::numeric) as q from pg_catalog.jsonb_array_elements(lines) j
            join kernel.item_variant v on v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(j ->> 'sku')
           group by v.id) l
   where x.business_id = b and x.document_id = d.id and x.variant_id = l.id;
  return (done - 'document_id') || pg_catalog.jsonb_build_object('transfer', d.number);
end;
$$;

create function mod_stock.adjust(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  reason text := m ->> 'reason';
begin
  if coalesce(reason, '') not in ('damaged', 'lost', 'found') then
    perform kernel.invalid('an adjustment''s reason is damaged, lost or found');
  end if;
  if m ->> 'of' is not null then
    if reason <> 'lost' then
      perform kernel.invalid('a transfer''s units are lost in transit: reason lost');
    end if;
    return mod_stock.transfer_loss(m);
  end if;
  return kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'adjustment', 'reason', reason,
    'location', m ->> 'location', 'accounts', mod_stock.accounts(),
    'lines', (select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', l ->> 'sku',
                'quantity', (case when reason = 'found' then 1 else -1 end * (l ->> 'quantity')::numeric)::text))
                from pg_catalog.jsonb_array_elements(m -> 'lines') l))) - 'document_id';
end;
$$;

-- ---------------------------------------------------------------- counts

create function mod_stock.count_open(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  loc kernel.account;
  done jsonb;
  open_number text;
begin
  loc := kernel.stock_location(m ->> 'location');
  select d.number into open_number from mod_stock.count c
    join kernel.document d on d.business_id = c.business_id and d.id = c.document_id
   where c.business_id = b and c.location_account_id = loc.id and c.status = 'open';
  if found then
    perform kernel.refuse('stockcount.open-already', pg_catalog.jsonb_build_object('location', loc.code, 'count', open_number),
      pg_catalog.format('%s is being counted already: %s is open', loc.code, open_number));
  end if;
  done := kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'count_open', 'location', loc.code));
  begin
    insert into mod_stock.count (business_id, document_id, location_account_id, status, created_event_id)
    values (b, (done ->> 'document_id')::uuid, loc.id, 'open', kernel.current_event_id());
  exception when unique_violation then
    -- another opened one meanwhile, and has committed
    select d.number into open_number from mod_stock.count c
      join kernel.document d on d.business_id = c.business_id and d.id = c.document_id
     where c.business_id = b and c.location_account_id = loc.id and c.status = 'open';
    perform kernel.refuse('stockcount.open-already', pg_catalog.jsonb_build_object('location', loc.code, 'count', open_number),
      pg_catalog.format('%s is being counted already: %s is open', loc.code, open_number));
  end;
  return pg_catalog.jsonb_build_object('count', done ->> 'document', 'location', loc.code, 'status', 'open');
end;
$$;

-- The count named, its row locked (step 0) and open, or refused (stock.document-status) naming it and its status.
create function mod_stock.count_locked(name text) returns mod_stock.count
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  d kernel.document;
  c mod_stock.count;
begin
  d := mod_stock.document_named('stock_count', name);
  select * into c from mod_stock.count x where x.business_id = b and x.document_id = d.id for update;
  if c.status <> 'open' then
    perform kernel.refuse('stock.document-status', pg_catalog.jsonb_build_object('document', d.number, 'status', c.status),
      pg_catalog.format('%s is %s, not open', d.number, c.status));
  end if;
  return c;
end;
$$;

create function mod_stock.count_record(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  c mod_stock.count;
  line jsonb;
  v record;
  counted numeric(28, 4);
  have numeric(28, 4);
  answer jsonb := '[]'::jsonb;
begin
  c := mod_stock.count_locked(m ->> 'count');
  if pg_catalog.jsonb_typeof(m -> 'lines') is distinct from 'array' or pg_catalog.jsonb_array_length(m -> 'lines') = 0 then
    perform kernel.invalid('a count is recorded line by line');
  end if;
  for line in select * from pg_catalog.jsonb_array_elements(m -> 'lines') loop
    select x.id, x.sku into v from kernel.item_variant x
     where x.business_id = b and pg_catalog.upper(x.sku) = pg_catalog.upper(line ->> 'sku');
    if not found then
      perform kernel.invalid(pg_catalog.format('the sku %s does not exist', coalesce(line ->> 'sku', '(none)')));
    end if;
    begin
      counted := (line ->> 'counted')::numeric(28, 4);
    exception when others then
      counted := null;
    end;
    if counted is null or counted < 0 then
      perform kernel.invalid(pg_catalog.format('%s: counted is a quantity, zero or more', v.sku));
    end if;
    -- on hand as committed at the moment of the record: no lock
    have := mod_stock.on_hand_at(b, c.location_account_id, v.id);
    insert into mod_stock.count_line (business_id, document_id, variant_id, counted, on_hand_at_record, recorded_event_id)
    values (b, c.document_id, v.id, counted, have, kernel.current_event_id());
    answer := answer || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'sku', v.sku, 'counted', counted::text, 'on_hand', have::text));
  end loop;
  return pg_catalog.jsonb_build_object('count',
    (select d.number from kernel.document d where d.business_id = b and d.id = c.document_id), 'lines', answer);
end;
$$;

create function mod_stock.count_post(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  -- step 0: the count's row, before any kernel lock
  c mod_stock.count := mod_stock.count_locked(m ->> 'count');
  number text;
  lines jsonb;
  done jsonb;
  answer jsonb := '[]'::jsonb;
  r record;
begin
  select d.number into number from kernel.document d where d.business_id = b and d.id = c.document_id;
  -- per variant, its latest record: the difference is counted - on hand at that record
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', l.sku, 'quantity', l.difference::text)
                                       order by l.sku) filter (where l.difference <> 0), '[]'::jsonb)
    into lines
    from (select distinct on (cl.variant_id) v.sku, cl.counted - cl.on_hand_at_record as difference
            from mod_stock.count_line cl
            join kernel.item_variant v on v.business_id = cl.business_id and v.id = cl.variant_id
           where cl.business_id = b and cl.document_id = c.document_id
           order by cl.variant_id, cl.seq desc) l;
  if pg_catalog.jsonb_array_length(lines) = 0 then
    -- nothing different: the count posts, and nothing is written of stock
    done := kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'count_close', 'count', number, 'status', 'posted'));
    update mod_stock.count x set status = 'posted' where x.business_id = b and x.document_id = c.document_id;
    return pg_catalog.jsonb_build_object('count', number, 'status', 'posted', 'adjustment', null, 'lines', '[]'::jsonb,
                                         'valuations_locked', 0);
  end if;
  done := kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'adjustment', 'reason', 'counted',
    'location', (select a.code from kernel.account a where a.business_id = b and a.id = c.location_account_id),
    'accounts', mod_stock.accounts(), 'count', number, 'may_go_below', true, 'lines', lines));
  update mod_stock.count x set status = 'posted' where x.business_id = b and x.document_id = c.document_id;
  for r in select l.value as line from pg_catalog.jsonb_array_elements(done -> 'lines') l loop
    answer := answer || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'sku', r.line ->> 'sku', 'difference', r.line ->> 'quantity', 'value_minor', r.line -> 'value_minor'));
  end loop;
  return pg_catalog.jsonb_build_object('count', number, 'status', 'posted', 'adjustment', done ->> 'document',
                                       'lines', answer, 'valuations_locked', done -> 'valuations_locked');
end;
$$;

create function mod_stock.count_cancel(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  c mod_stock.count;
  number text;
begin
  -- step 0: the count's row, before any kernel lock
  c := mod_stock.count_locked(m ->> 'count');
  select d.number into number from kernel.document d where d.business_id = b and d.id = c.document_id;
  perform kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'count_close', 'count', number, 'status', 'cancelled'));
  update mod_stock.count x set status = 'cancelled' where x.business_id = b and x.document_id = c.document_id;
  return pg_catalog.jsonb_build_object('count', number, 'status', 'cancelled');
end;
$$;

-- ---------------------------------------------------------------- reorder points and their tasks

create function mod_stock.reorder_set(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  loc kernel.account;
  v record;
  low numeric(28, 4);
  target numeric(28, 4);
  p mod_stock.reorder_point;
begin
  loc := kernel.stock_location(m ->> 'location');
  select x.id, x.sku into v from kernel.item_variant x
   where x.business_id = b and pg_catalog.upper(x.sku) = pg_catalog.upper(m ->> 'sku');
  if not found then
    perform kernel.invalid(pg_catalog.format('the sku %s does not exist', coalesce(m ->> 'sku', '(none)')));
  end if;
  -- step 0: its reorder point
  select * into p from mod_stock.reorder_point x
   where x.business_id = b and x.variant_id = v.id and x.location_account_id = loc.id for update;
  if m ->> 'min_qty' is null then
    delete from mod_stock.reorder_point x where x.business_id = b and x.variant_id = v.id and x.location_account_id = loc.id;
    return pg_catalog.jsonb_build_object('sku', v.sku, 'location', loc.code, 'removed', true);
  end if;
  begin
    low := (m ->> 'min_qty')::numeric(28, 4);
    target := coalesce((m ->> 'target_qty')::numeric(28, 4), low);
  exception when others then
    perform kernel.invalid('min_qty and target_qty are quantities');
  end;
  if low <= 0 then
    perform kernel.invalid(pg_catalog.format('%s at %s: min_qty is above zero; no min_qty removes the point', v.sku, loc.code));
  end if;
  if target < low then
    perform kernel.invalid(pg_catalog.format('%s at %s: target_qty is at least min_qty', v.sku, loc.code));
  end if;
  insert into mod_stock.reorder_point as x (business_id, variant_id, location_account_id, min_qty, target_qty, updated_event_id)
  values (b, v.id, loc.id, low, target, kernel.current_event_id())
  on conflict (business_id, variant_id, location_account_id) do update
    set min_qty = excluded.min_qty, target_qty = excluded.target_qty, version = x.version + 1,
        updated_event_id = excluded.updated_event_id
  returning * into p;
  return pg_catalog.jsonb_build_object('sku', v.sku, 'location', loc.code, 'min_qty', p.min_qty::text,
                                       'target_qty', p.target_qty::text, 'version', p.version);
end;
$$;

-- The reorder points, with on hand, in transit and the open task: those below their minimum, or all (the job's), of a
-- location or of every location the reader sees, or only the pairs an event moved. Run as the reader: row security
-- keeps staff to their shop.
create function mod_stock.low(location text, every boolean, event_seq bigint) returns jsonb
language sql
stable
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'sku', r.sku, 'location', r.code, 'on_hand', r.on_hand::text, 'min_qty', r.min_qty::text,
           'target_qty', r.target_qty::text, 'in_transit', r.in_transit::text,
           'below', r.on_hand < r.min_qty, 'task', r.task) order by r.code, r.sku), '[]'::jsonb)
    from (select v.sku, a.code, p.min_qty, p.target_qty,
                 mod_stock.on_hand_at(p.business_id, p.location_account_id, p.variant_id) as on_hand,
                 mod_stock.in_transit_to(p.business_id, p.location_account_id, p.variant_id) as in_transit,
                 (select t.id from control.task t where t.business_id = p.business_id and t.kind = 'reorder'
                     and t.status = 'open' and t.subject_key = p.variant_id || '/' || p.location_account_id) as task
            from mod_stock.reorder_point p
            join kernel.account a on a.business_id = p.business_id and a.id = p.location_account_id
            join kernel.item_variant v on v.business_id = p.business_id and v.id = p.variant_id
           where foundation.session_business_is(p.business_id)
             and (location is null or pg_catalog.upper(a.code) = pg_catalog.upper(location))
             and (event_seq is null or exists (
                   select 1 from kernel.event e
                     join kernel.entry n on n.business_id = e.business_id and n.event_id = e.id
                     join kernel.entry_line l on l.business_id = n.business_id and l.entry_id = n.id
                    where e.business_id = p.business_id and e.seq = event_seq
                      and l.account_id = p.location_account_id and l.variant_id = p.variant_id))) r
   where every or r.on_hand < r.min_qty
$$;
grant execute on function mod_stock.low(text, boolean, bigint), mod_stock.on_hand_at(uuid, uuid, uuid),
  mod_stock.in_transit_to(uuid, uuid, uuid) to ledger_app;

-- The job's command: one open reorder task per pair, kept by the index of control.task (0060).
create function mod_stock.reorder_flag(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  loc kernel.account;
  v record;
  p mod_stock.reorder_point;
  have numeric(28, 4);
  coming numeric(28, 4);
begin
  loc := kernel.stock_location(m ->> 'location');
  select x.id, x.sku into v from kernel.item_variant x
   where x.business_id = b and pg_catalog.upper(x.sku) = pg_catalog.upper(m ->> 'sku');
  if not found then
    perform kernel.invalid(pg_catalog.format('the sku %s does not exist', coalesce(m ->> 'sku', '(none)')));
  end if;
  select * into p from mod_stock.reorder_point x where x.business_id = b and x.variant_id = v.id and x.location_account_id = loc.id;
  if not found then
    perform kernel.invalid(pg_catalog.format('%s at %s has no reorder point', v.sku, loc.code));
  end if;
  have := mod_stock.on_hand_at(b, loc.id, v.id);
  coming := mod_stock.in_transit_to(b, loc.id, v.id);
  return control.open_task('reorder',
    pg_catalog.jsonb_build_object('sku', v.sku, 'location', loc.code, 'on_hand', have::text, 'min_qty', p.min_qty::text,
                                  'to_order', greatest(p.target_qty - have - coming, 0)::text),
    v.id || '/' || loc.id,
    pg_catalog.format('Reorder %s for %s: %s on hand, below its minimum of %s; order %s', v.sku, loc.code,
      pg_catalog.trim_scale(have), pg_catalog.trim_scale(p.min_qty),
      pg_catalog.trim_scale(greatest(p.target_qty - have - coming, 0))));
end;
$$;

-- ---------------------------------------------------------------- what a business holds of the module

create function mod_stock.held() returns text[]
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select array_remove(array[
    (select pg_catalog.format('%s open count(s): %s', pg_catalog.count(*), pg_catalog.string_agg(d.number, ', ' order by d.number))
       from mod_stock.count c join kernel.document d on d.business_id = c.business_id and d.id = c.document_id
      where c.business_id = foundation.current_business() and c.status = 'open' having pg_catalog.count(*) > 0),
    (select pg_catalog.format('%s transfer(s) in transit: %s', pg_catalog.count(*), pg_catalog.string_agg(d.number, ', ' order by d.number))
       from mod_stock.transfer t join kernel.document d on d.business_id = t.business_id and d.id = t.document_id
      where t.business_id = foundation.current_business() and d.status = 'in_transit' having pg_catalog.count(*) > 0),
    (select pg_catalog.format('%s reorder point(s)', pg_catalog.count(*)) from mod_stock.reorder_point p
      where p.business_id = foundation.current_business() having pg_catalog.count(*) > 0)], null)
$$;

-- ---------------------------------------------------------------- grants

grant execute on function mod_stock.landing(text, jsonb), mod_stock.add_location(jsonb), mod_stock.set_location(jsonb),
  mod_stock.receive(jsonb), mod_stock.move(jsonb), mod_stock.transfer_arrive(jsonb), mod_stock.transfer_loss(jsonb),
  mod_stock.adjust(jsonb), mod_stock.count_open(jsonb), mod_stock.count_record(jsonb), mod_stock.count_post(jsonb),
  mod_stock.count_cancel(jsonb), mod_stock.reorder_set(jsonb), mod_stock.reorder_flag(jsonb), mod_stock.held()
  to ledger_app;

-- ---------------------------------------------------------------- the job's kinds and rights

-- The consumer `stock.low` and the nightly check: their kinds; their rights (the core's job holds none of them),
-- given when the role `job` is made, as the test module of task 2c does, and to the businesses there are.
create function mod_stock.ship_jobs(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.job_kind (business_id, kind, owner)
  values (b, 'stock.low', 'stock'), (b, 'stock.reorder-night', 'stock') on conflict do nothing;
$$;

create function mod_stock.grant_job(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.permission (business_id, role_code, resource, scope_kind)
  values (b, 'job', 'command:reorder.flag', 'all'), (b, 'job', 'command:task.close', 'all'),
         (b, 'job', 'read:event.list', 'all'), (b, 'job', 'read:stock.low', 'all')
  on conflict do nothing;
$$;

create function mod_stock.role_gets_stock() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  perform mod_stock.grant_job(new.business_id);
  return null;
end;
$$;
create trigger job_role_gets_stock after insert on control.role
  for each row when (new.code = 'job') execute function mod_stock.role_gets_stock();
select mod_stock.grant_job(r.business_id) from control.role r where r.code = 'job';

create function mod_stock.business_gets_jobs() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  perform mod_stock.ship_jobs(new.id);
  return null;
end;
$$;
create trigger business_ships_stock_jobs after insert on foundation.business
  for each row execute function mod_stock.business_gets_jobs();
select mod_stock.ship_jobs(f.id) from foundation.business f;
