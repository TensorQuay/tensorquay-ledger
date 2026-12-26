-- A platform's orders (milestone M8, task 9a; design m8-shop-track.md, section 27): the name people call an order by, and
-- whether it was shipped; the look-up of an order by its name; what the import asks about the orders of a page, and what it
-- writes of them beside the sales: that they were shipped, and the questions a person answers.

insert into control.import_kind (business_id, kind, owner) select b.id, 'orders', 'sales' from foundation.business b;
create function mod_sales.ship_kinds() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into control.import_kind (business_id, kind, owner) values (new.id, 'orders', 'sales') on conflict do nothing;
  return new;
end;
$$;
revoke all on function mod_sales.ship_kinds() from public;
create trigger business_ships_sales_kinds after insert on foundation.business
  for each row execute function mod_sales.ship_kinds();

-- A name as it is compared: `#1042`, `1042` and ` #1042 ` are one.
create function mod_sales.order_key(name text) returns text
language sql
immutable
set search_path = pg_catalog, pg_temp
as $$
  select nullif(pg_catalog.upper(pg_catalog.btrim(pg_catalog.ltrim(pg_catalog.btrim(name), '#'))), '')
$$;

create table mod_sales.platform_order (
  business_id       uuid not null references foundation.business (id),
  document_id       uuid not null,
  source            text not null,
  name              text not null check (length(name) between 1 and 200),
  name_key          text not null generated always as (mod_sales.order_key(name)) stored,
  shipped_on        date,
  shipped_event_id  uuid,
  primary key (business_id, document_id),
  foreign key (business_id, document_id) references kernel.document (business_id, id),
  foreign key (business_id, shipped_event_id) references kernel.event (business_id, id) deferrable initially deferred,
  check (shipped_event_id is null or shipped_on is not null)
);
create index platform_order_name on mod_sales.platform_order (business_id, name_key, source);
alter table mod_sales.platform_order enable row level security;
-- seen with its sale
create policy platform_order_in_scope on mod_sales.platform_order for select to ledger_app
  using (foundation.session_business_is(business_id)
         and exists (select 1 from kernel.document d
                      where d.business_id = platform_order.business_id and d.id = platform_order.document_id));

-- The sale or invoice a word names: of the source, by the order's name, then by its id there; else by our own number. Three looks
-- in turn, each by an index, and the first that finds is the answer. Of two the one that stands; of two that were undone the last.
create function mod_sales.order_found(source text, word text) returns uuid
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  key text := mod_sales.order_key(word);
  made uuid;
begin
  if source is not null then
    select d.id into made from mod_sales.platform_order o join kernel.document d on d.business_id = o.business_id and d.id = o.document_id
     where o.business_id = b and o.name_key = key and o.source = source
     order by (d.status not in ('reversed', 'voided')) desc, d.id desc limit 1;
    if found then
      return made;
    end if;
    select d.id into made from kernel.document d
     where d.business_id = b and d.source = source and d.outside_ref = word and d.doc_type in ('sale', 'invoice')
     order by (d.status not in ('reversed', 'voided')) desc, d.id desc limit 1;
    if found then
      return made;
    end if;
  end if;
  select d.id into made from kernel.document d
   where d.business_id = b and d.number = pg_catalog.upper(pg_catalog.btrim(word)) and d.doc_type in ('sale', 'invoice');
  return made;
end;
$$;
revoke all on function mod_sales.order_found(text, text) from public;

-- 0004's, with what an order of a platform has beside a sale.
create or replace function mod_sales.record(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  done jsonb;
  taken text;
  differs bigint;
begin
  if m ->> 'order_name' is not null then
    if m ->> 'source' is null then
      perform kernel.invalid('order_name goes with a source and its outside_ref');
    end if;
    if mod_sales.order_key(m ->> 'order_name') is null then
      perform kernel.invalid('order_name: the order''s name has a letter or a digit');
    end if;
    -- one standing sale a name: two tables say it, so no index can; the gate holds the business's write lock
    select d.number into taken from mod_sales.platform_order o
      join kernel.document d on d.business_id = o.business_id and d.id = o.document_id
     where o.business_id = b and o.source = m ->> 'source' and o.name_key = mod_sales.order_key(m ->> 'order_name')
       and d.status not in ('reversed', 'voided') and d.outside_ref is distinct from m ->> 'outside_ref' limit 1;
    if found then
      perform kernel.refuse('sale.order-name-taken', pg_catalog.jsonb_build_object('source', m ->> 'source', 'order_name', m ->> 'order_name'),
        pg_catalog.format('%s %s is another order already: two orders of one source don''t share a name', m ->> 'source', m ->> 'order_name'));
    end if;
  end if;
  done := kernel.record_sale(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'location', m ->> 'location', 'lines', m -> 'lines', 'order_discount', m ->> 'order_discount',
    'payments', m -> 'payments', 'party', m ->> 'party', 'source', m ->> 'source',
    'outside_ref', m ->> 'outside_ref', 'effective_at', mod_sales.not_future(m ->> 'effective_at'),
    'shipping', m ->> 'shipping', 'shipping_tax_code', m ->> 'shipping_tax_code', 'tax_stated', m ->> 'tax_stated',
    'again', m ->> 'again')));
  if m ->> 'order_name' is not null then
    insert into mod_sales.platform_order (business_id, document_id, source, name)
    values (b, (done ->> 'document_id')::uuid, m ->> 'source', pg_catalog.btrim(m ->> 'order_name'));
  end if;
  differs := (done ->> 'tax_differs_minor')::bigint;
  -- a cent is rounding; more is a question for a person, and the platform's figure stays booked
  if pg_catalog.abs(differs) > 1 then
    perform control.open_task('flag', pg_catalog.jsonb_build_object('document', done ->> 'document', 'tax_differs_minor', differs),
      'sales.tax:' || (done ->> 'document'),
      pg_catalog.format('%s (%s %s) is booked with the tax the platform states, %s; by its tax codes it is %s. Look at the codes', done ->> 'document',
                        m ->> 'source', coalesce(m ->> 'order_name', m ->> 'outside_ref'), kernel.sale_money((done ->> 'tax_minor')::bigint),
                        kernel.sale_money((done ->> 'tax_minor')::bigint - differs)));
  end if;
  return done - 'document_id';
end;
$$;

-- 0005's, with its orders found by name.
create or replace function mod_sales.payout(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  today date;
  r jsonb;
  t jsonb;
  found_id uuid;
  unmatched text[] := '{}';
begin
  select (pg_catalog.now() at time zone x.time_zone)::date into today from foundation.business x where x.id = b;
  if m ->> 'paid_on' ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}$' and (m ->> 'paid_on')::date > today then
    perform kernel.invalid(pg_catalog.format('paid_on: %s is in the future (today is %s): record it when it is paid',
                                             m ->> 'paid_on', today));
  end if;
  r := kernel.record_payout(pg_catalog.jsonb_build_object(
    'reference', m ->> 'reference', 'paid_on', m ->> 'paid_on', 'transactions', m -> 'transactions',
    'net', m ->> 'net', 'source', m ->> 'source', 'currency', m ->> 'currency', 'again', m ->> 'again'));
  for t in select * from pg_catalog.jsonb_array_elements(r -> 'rows') loop
    found_id := null;
    if t ->> 'order' is not null then
      found_id := mod_sales.order_found(m ->> 'source', t ->> 'order');
      if found_id is null and not (t ->> 'order' = any (unmatched)) then
        unmatched := unmatched || (t ->> 'order');
      end if;
    end if;
    insert into mod_sales.payout_transaction (business_id, document_id, line_no, kind, order_ref, amount_minor,
                                              fee_minor, net_minor, order_document_id)
    values (b, (r ->> 'document_id')::uuid, (t ->> 'line')::integer, t ->> 'kind', t ->> 'order',
            (t ->> 'amount_minor')::bigint, (t ->> 'fee_minor')::bigint, (t ->> 'net_minor')::bigint, found_id);
  end loop;
  return (r - 'document_id' - 'rows' - 'source')
         || pg_catalog.jsonb_build_object('unmatched', pg_catalog.to_jsonb(unmatched));
end;
$$;

-- ---------------------------------------------------------------- the import of orders

-- What the business holds of the orders of a page, and what the page is read with. m: {source, orders: [{id, name, total_minor}]},
-- answered in their order: the document that stands, else the last undone; its goods; what is left of it, line by line; whether it
-- was shipped. Of one it doesn't hold: the sale that has the same id, name and total under another source, which was typed
-- differently that day. All three, as two platforms may both have an order 1001.
-- As an import's duplicates are the whole business's to say, so are these; a number only where it is in reach.
create function mod_sales.orders_known(m jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  one jsonb;
  d kernel.document;
  other_source text;
  other_number text;
  found_orders jsonb := '[]'::jsonb;
begin
  for one in select * from pg_catalog.jsonb_array_elements(m -> 'orders') loop
    d := null;
    select x.* into d from kernel.document x
     where x.business_id = b and x.source = m ->> 'source' and x.outside_ref = one ->> 'id' and x.doc_type in ('sale', 'invoice')
     order by (x.status not in ('reversed', 'voided')) desc, x.id desc limit 1;
    other_source := null;
    other_number := null;
    if d.id is null then
      select x.source, case when kernel.in_reach(x) then x.number end as number into other_source, other_number
        from mod_sales.platform_order o join kernel.document x on x.business_id = o.business_id and x.id = o.document_id
       where o.business_id = b and o.name_key = mod_sales.order_key(one ->> 'name') and o.source is distinct from m ->> 'source'
         and x.outside_ref = one ->> 'id' and x.total_minor = (one ->> 'total_minor')::bigint and x.status not in ('reversed', 'voided')
       order by x.id limit 1;
    end if;
    found_orders := found_orders || pg_catalog.jsonb_build_array(case when d.id is null then
      pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('elsewhere', other_source, 'document', other_number)) else
      pg_catalog.jsonb_build_object(
        'known', true, 'document', case when kernel.in_reach(d) then d.number end, 'undone', d.status in ('reversed', 'voided'),
        'total_minor', d.total_minor, 'left_minor', kernel.refund_left(d.id),
        'shipped_on', (select o.shipped_on from mod_sales.platform_order o where o.business_id = b and o.document_id = d.id),
        -- the id is another order's: its name, or an empty one where the reader doesn't see that shop
        'other_name', (select case when kernel.in_reach(d) then o.name else '' end from mod_sales.platform_order o
                        where o.business_id = b and o.document_id = d.id and o.name_key <> mod_sales.order_key(one ->> 'name')),
        'goods', (select coalesce(pg_catalog.jsonb_object_agg(g.sku, g.units), '{}'::jsonb)
                    from (select v.sku, pg_catalog.trim_scale(pg_catalog.sum(l.quantity))::text as units from kernel.document_line l
                            join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
                           where l.business_id = b and l.document_id = d.id group by v.sku) g),
        'left', (select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
                          'line', l.line_no, 'sku', v.sku, 'quantity', pg_catalog.trim_scale(l.quantity - g.units)::text))
                          order by l.line_no), '[]'::jsonb)
                   from kernel.document_line l
                   left join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
                  cross join lateral (select coalesce(pg_catalog.sum(x.quantity), 0) as units
                                        from kernel.document_link k
                                        join kernel.document r on r.business_id = k.business_id and r.id = k.from_document_id
                                        join kernel.document_line x on x.business_id = r.business_id and x.document_id = r.id
                                       where k.business_id = b and k.to_document_id = d.id and k.kind = 'refund_of'
                                         and r.status = 'posted' and x.of_line_no = l.line_no) g
                  where l.business_id = b and l.document_id = d.id and l.quantity > g.units)) end);
  end loop;
  return pg_catalog.jsonb_build_object('orders', found_orders, 'currency',
    (select a.currency from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(kernel.sale_setting(
       'sales.sales_account', (select (pg_catalog.now() at time zone x.time_zone)::date from foundation.business x where x.id = b)))));
end;
$$;
revoke all on function mod_sales.orders_known(jsonb) from public;
grant execute on function mod_sales.orders_known(jsonb) to ledger_app;

-- The first order of a file whose tax was added on top of its total: its prices don't include tax, so none of the file is
-- booked. Read over the whole file, whatever page is asked. m: {batch, name, subtotal, shipping, taxes, total}: the columns,
-- numbered from 1.
create function mod_sales.tax_on_top(m jsonb) returns text
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select f.name
    from control.import_row r
   cross join lateral (select r.cells ->> ((m ->> 'name')::int - 1) as name, r.cells ->> ((m ->> 'subtotal')::int - 1) as subtotal,
                              coalesce(nullif(r.cells ->> ((m ->> 'shipping')::int - 1), ''), '0') as shipping,
                              r.cells ->> ((m ->> 'taxes')::int - 1) as taxes, r.cells ->> ((m ->> 'total')::int - 1) as total) f
   where r.business_id = foundation.current_business() and r.batch_code = m ->> 'batch'
     and case when f.subtotal ~ '^[0-9]{1,12}(\.[0-9]+)?$' and f.shipping ~ '^[0-9]{1,12}(\.[0-9]+)?$'
                   and f.taxes ~ '^[0-9]{1,12}(\.[0-9]+)?$' and f.total ~ '^[0-9]{1,12}(\.[0-9]+)?$'
              then f.taxes::numeric > 0 and f.subtotal::numeric + f.shipping::numeric + f.taxes::numeric = f.total::numeric
              else false end
   order by r.row_no limit 1
$$;
revoke all on function mod_sales.tax_on_top(jsonb) from public;
grant execute on function mod_sales.tax_on_top(jsonb) to ledger_app;

-- The places the tills of a file stand in: the platform's own column Location, which only a sale at a till fills. Read over the
-- whole file by its header, as no mapping has it: the mapping's location is one for all of them.
create function mod_sales.till_places(batch text) returns text[]
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.array_agg(p.place order by p.first_row), '{}')
    from (select pg_catalog.min(pg_catalog.btrim(r.cells ->> (h.n::int - 1))) as place, pg_catalog.min(r.row_no) as first_row
            from control.import_batch i
           cross join lateral pg_catalog.jsonb_array_elements_text(i.headers) with ordinality h(header, n)
            join control.import_row r on r.business_id = i.business_id and r.batch_code = i.code
           where i.business_id = foundation.current_business() and i.code = batch
             and pg_catalog.lower(pg_catalog.btrim(h.header)) = 'location' and pg_catalog.btrim(coalesce(r.cells ->> (h.n::int - 1), '')) <> ''
           group by pg_catalog.upper(pg_catalog.btrim(r.cells ->> (h.n::int - 1)))) p
$$;
revoke all on function mod_sales.till_places(text) from public;
grant execute on function mod_sales.till_places(text) to ledger_app;

-- What applying a page writes of its orders beside their sales, in the event of import.apply. m: {source, orders: [{id, name,
-- shipped_on?, ask?: {figures, sentence}}]}. An order newly shipped is marked, once. A question is asked once: while it is
-- open, and after a person closed it, the same figures ask nobody.
create function mod_sales.settle_orders(m jsonb) returns integer
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  one jsonb;
  key text;
  asked integer := 0;
begin
  for one in select * from pg_catalog.jsonb_array_elements(m -> 'orders') loop
    if one ->> 'shipped_on' is not null then
      update mod_sales.platform_order o set shipped_on = (one ->> 'shipped_on')::date, shipped_event_id = kernel.current_event_id()
        from kernel.document d
       where o.business_id = b and o.source = m ->> 'source' and o.shipped_on is null and d.business_id = b and d.id = o.document_id
         and d.outside_ref = one ->> 'id' and d.status not in ('reversed', 'voided');
    end if;
    if one -> 'ask' is not null then
      -- a digest: an order's id is the platform's, and may be as long as it likes
      key := 'sales.order:' || pg_catalog.encode(pg_catalog.sha256(pg_catalog.convert_to((m ->> 'source') || '|' || (one ->> 'id'), 'UTF8')), 'hex');
      if not exists (select 1 from control.task t where t.business_id = b and t.kind = 'flag' and t.subject_key = key
                                                    and t.subject -> 'figures' = one -> 'ask' -> 'figures') then
        -- other figures than those asked about: the open question is asked anew
        update control.task t set status = 'closed', closed_event_id = kernel.current_event_id(), note = 'the export has other figures now'
         where t.business_id = b and t.kind = 'flag' and t.subject_key = key and t.status = 'open';
        perform control.open_task('flag', pg_catalog.jsonb_build_object('source', m ->> 'source', 'order', one ->> 'name',
                                    'figures', one -> 'ask' -> 'figures'), key, one -> 'ask' ->> 'sentence');
        asked := asked + 1;
      end if;
    end if;
  end loop;
  return asked;
end;
$$;
revoke all on function mod_sales.settle_orders(jsonb) from public;
grant execute on function mod_sales.settle_orders(jsonb) to ledger_app;
