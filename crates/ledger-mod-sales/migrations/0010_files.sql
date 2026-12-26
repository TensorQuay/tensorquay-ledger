-- The platform's other files (milestone M8, task 9b; design m8-shop-track.md, section 30): its payouts row by row, the refunds a shop
-- keeps a list of, and the question about money a platform gave back that the books don't have.

insert into control.import_kind (business_id, kind, owner)
  select b.id, k, 'sales' from foundation.business b, pg_catalog.unnest(array['payout_transactions', 'refunds']) k;
create or replace function mod_sales.ship_kinds() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into control.import_kind (business_id, kind, owner)
  select new.id, k, 'sales' from pg_catalog.unnest(array['orders', 'payout_transactions', 'refunds']) k on conflict do nothing;
  return new;
end;
$$;

-- the platform's own word for a row: three kinds can't tell a chargeback from a subscription
alter table mod_sales.payout_transaction add column platform_type text check (platform_type is null or length(platform_type) between 1 and 100);
create index payout_transaction_order on mod_sales.payout_transaction (business_id, order_document_id) where order_document_id is not null;
-- what the orders file says was given back, the highest it ever said; and that the order was cancelled
alter table mod_sales.platform_order add column refunded_minor bigint not null default 0 check (refunded_minor >= 0);
alter table mod_sales.platform_order add column cancelled boolean not null default false;

create function mod_sales.number_of(number text) returns uuid
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select d.id from kernel.document d where d.business_id = foundation.current_business() and d.number = number_of.number
$$;
revoke all on function mod_sales.number_of(text) from public;

-- ---------------------------------------------------------------- money given back that the books don't have

-- What a sale's money back is, on both sides. The platform's: the larger of what the orders file says and what the payouts'
-- rows add up to, never their sum, as they are one refund seen twice. The books': what was paid back, so of an exchange only the
-- difference the shop paid: an even one must not hide a refund.
create function mod_sales.refund_state(sale uuid, refunded bigint, was_cancelled boolean) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with b as (select foundation.current_business() as id), platform as (
    select greatest(coalesce(refunded, 0), coalesce((select o.refunded_minor from mod_sales.platform_order o, b
                                                       where o.business_id = b.id and o.document_id = sale), 0),
                    coalesce((select -pg_catalog.sum(t.amount_minor) from mod_sales.payout_transaction t, b, kernel.document p
                               where t.business_id = b.id and t.order_document_id = sale and t.kind = 'refund'
                                 and p.business_id = b.id and p.id = t.document_id and p.status = 'posted'), 0))::bigint as minor
  ), books as (
    select coalesce(pg_catalog.sum(greatest(r.total_minor - coalesce(
             (select pg_catalog.sum(s.total_minor) from kernel.document_link x join kernel.document s on s.business_id = x.business_id
                                                                                                      and s.id = x.from_document_id
               where x.business_id = b.id and x.to_document_id = sale and x.kind = 'exchange_of'
                 and s.created_event_id = r.created_event_id), 0), 0)), 0)::bigint as minor
      from b join kernel.document_link k on k.business_id = b.id and k.to_document_id = sale and k.kind = 'refund_of'
             join kernel.document r on r.business_id = b.id and r.id = k.from_document_id and r.status = 'posted'
  )
  select pg_catalog.jsonb_build_object('number', d.number, 'name', o.name, 'platform_minor', platform.minor, 'books_minor', books.minor,
           'asks', d.doc_type = 'sale' and d.status not in ('reversed', 'voided')
                   and (platform.minor > books.minor
                        or (platform.minor = 0 and (coalesce(was_cancelled, false) or coalesce(o.cancelled, false)) and kernel.refund_left(d.id) > 0)))
    from b join kernel.document d on d.business_id = b.id and d.id = sale
    left join mod_sales.platform_order o on o.business_id = d.business_id and o.document_id = d.id, platform, books
$$;
revoke all on function mod_sales.refund_state(uuid, bigint, boolean) from public;

-- The question about a sale, in words, when there is one to ask: not when a person closed one with a figure as high.
create function mod_sales.refund_asks(sale uuid, refunded bigint, was_cancelled boolean) returns text
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  s jsonb := mod_sales.refund_state(sale, refunded, was_cancelled);
  today date;
  named text;
begin
  if not coalesce((s ->> 'asks')::boolean, false) or exists (
       select 1 from control.task t join kernel.event e on e.business_id = t.business_id and e.id = t.closed_event_id
        where t.business_id = b and t.kind = 'flag' and t.subject_key = 'sales.refund:' || sale and t.status = 'closed'
          and e.command = 'task.close' and (t.subject ->> 'platform_minor')::bigint >= (s ->> 'platform_minor')::bigint) then
    return null;
  end if;
  select (pg_catalog.now() at time zone x.time_zone)::date into today from foundation.business x where x.id = b;
  named := coalesce('Order ' || (s ->> 'name') || ' (' || (s ->> 'number') || ')', s ->> 'number');
  if (s ->> 'platform_minor')::bigint = 0 then
    return pg_catalog.format('%s was cancelled and nothing was given back. If the goods never left, record what goes back on the shelf; '
                             'if the sale stands, leave it', named);
  end if;
  return pg_catalog.format(
    '%s: %s was given back, the books have %s. Which goods, and did they come back? tql refund record --of %s. If no goods came back '
    'into it (a late delivery, a lower price), post %s out of %s into the account of your refunds (%s if you have none), '
    'its tax as it was', named, kernel.sale_money((s ->> 'platform_minor')::bigint), kernel.sale_money((s ->> 'books_minor')::bigint),
    s ->> 'number', kernel.sale_money((s ->> 'platform_minor')::bigint - (s ->> 'books_minor')::bigint),
    coalesce(kernel.sale_setting('sales.payout_clearing_account', today), 'the clearing account'),
    coalesce(kernel.sale_setting('sales.sales_account', today), 'the sales account'));
end;
$$;
revoke all on function mod_sales.refund_asks(uuid, bigint, boolean) from public;

-- Brings a sale's question up to date, in the event that changed one of its sides: opened, said anew with other figures, or
-- closed when the books have it all.
create function mod_sales.refund_settle(sale uuid) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  s jsonb;
  words text;
  about jsonb;
begin
  if sale is null then
    return;
  end if;
  s := mod_sales.refund_state(sale, null, null);
  if not coalesce((s ->> 'asks')::boolean, false) then
    update control.task t set status = 'closed', closed_event_id = kernel.current_event_id(), note = 'the books have it'
     where t.business_id = b and t.kind = 'flag' and t.subject_key = 'sales.refund:' || sale and t.status = 'open';
    return;
  end if;
  words := mod_sales.refund_asks(sale, null, null);
  if words is null then
    return;
  end if;
  about := pg_catalog.jsonb_build_object('document', s ->> 'number', 'order', s ->> 'name', 'platform_minor', s -> 'platform_minor',
                                         'books_minor', s -> 'books_minor');
  update control.task t set sentence = words, subject = about
   where t.business_id = b and t.kind = 'flag' and t.subject_key = 'sales.refund:' || sale and t.status = 'open';
  if not found then
    perform control.open_task('flag', about, 'sales.refund:' || sale, words);
  end if;
end;
$$;
revoke all on function mod_sales.refund_settle(uuid) from public;

-- The rows of a payout file nobody can place, and their one task: a row that names an order the books don't have (a charge without
-- its sale leaves the clearing account below zero), and an adjustment, which moves the bank while nothing else says what it was.
-- The platform's reserve is still the shop's money. Opened with the payout; brought up to date, or closed, when an order comes.
-- A row recorded by hand has no word of the platform's: who records it reads the answer.
create index payout_transaction_waits on mod_sales.payout_transaction (business_id, (mod_sales.order_key(order_ref)))
  where order_document_id is null and order_ref is not null;
create function mod_sales.payout_settle(payout uuid, opening boolean) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  number text := (select d.number from kernel.document d where d.business_id = b and d.id = payout);
  asked text;
  words text;
  about jsonb;
begin
  select pg_catalog.string_agg(t.words, ', ' order by t.place) filter (where t.place <= 10)
         || case when pg_catalog.count(*) > 10 then pg_catalog.format(' and %s more', pg_catalog.count(*) - 10) else '' end into asked
    from (select pg_catalog.concat_ws(' ', x.platform_type, x.order_ref, kernel.sale_money(x.amount_minor)) as words,
                 pg_catalog.row_number() over (order by x.line_no) as place
            from mod_sales.payout_transaction x
           where x.business_id = b and x.document_id = payout and x.platform_type is not null and x.platform_type <> 'reserved_funds'
             and (x.kind = 'adjustment' or (x.order_ref is not null and x.order_document_id is null))) t;
  if asked is null then
    update control.task t set status = 'closed', closed_event_id = kernel.current_event_id(), note = 'every row has its order'
     where t.business_id = b and t.kind = 'flag' and t.subject_key = 'sales.payout:' || number and t.status = 'open';
    return;
  end if;
  words := pg_catalog.format('%s has rows nobody can place: %s. An order the books don''t have: bring in its file. Anything else: what was it? '
                             'Until it is booked where it belongs, the clearing account keeps it', number, asked);
  about := pg_catalog.jsonb_build_object('document', number, 'rows', asked);
  if opening then
    perform control.open_task('flag', about, 'sales.payout:' || number, words);
  else
    update control.task t set sentence = words, subject = about
     where t.business_id = b and t.kind = 'flag' and t.subject_key = 'sales.payout:' || number and t.status = 'open';
  end if;
end;
$$;
revoke all on function mod_sales.payout_settle(uuid, boolean) from public;

-- An order came in: the payout rows of its platform that waited for it are its own now, and so are those of the sale it takes the
-- place of. So the order of the files doesn't matter.
create function mod_sales.order_came(sale uuid, instead_of uuid) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  o mod_sales.platform_order;
  ref text;
  payout uuid;
  payouts uuid[];
begin
  select x.* into o from mod_sales.platform_order x where x.business_id = b and x.document_id = sale;
  select d.outside_ref into ref from kernel.document d where d.business_id = b and d.id = sale;
  if instead_of is not null then
    update mod_sales.platform_order x set refunded_minor = greatest(x.refunded_minor, was.refunded_minor), cancelled = x.cancelled or was.cancelled
      from mod_sales.platform_order was
     where x.business_id = b and x.document_id = sale and was.business_id = b and was.document_id = instead_of;
    update mod_sales.payout_transaction t set order_document_id = sale where t.business_id = b and t.order_document_id = instead_of;
  end if;
  with taken as (
    update mod_sales.payout_transaction t set order_document_id = sale
      from kernel.document p
     where t.business_id = b and t.order_document_id is null and t.order_ref is not null
       and mod_sales.order_key(t.order_ref) in (o.name_key, mod_sales.order_key(ref))
       and p.business_id = b and p.id = t.document_id and p.source = o.source || '-payouts' and p.status = 'posted'
    returning t.document_id
  )
  select pg_catalog.array_agg(distinct x.document_id) into payouts from taken x;
  for payout in select u from pg_catalog.unnest(payouts) u order by u loop
    perform mod_sales.payout_settle(payout, false);
  end loop;
  perform mod_sales.refund_settle(instead_of);
  perform mod_sales.refund_settle(sale);
end;
$$;
revoke all on function mod_sales.order_came(uuid, uuid) from public;

-- 0008's, with the payout rows that waited for the order.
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
    perform mod_sales.order_came((done ->> 'document_id')::uuid, mod_sales.number_of(pg_catalog.upper(pg_catalog.btrim(m ->> 'again'))));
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

-- 0004's, with the platform's own id of the refund, and the question it answers.
create or replace function mod_sales.refund(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  done jsonb;
begin
  if (m ->> 'source' is null) <> (m ->> 'outside_ref' is null) then
    perform kernel.invalid('source and outside_ref come together: the platform and its own id of the refund');
  end if;
  done := kernel.record_refund(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'of', m ->> 'of', 'lines', m -> 'lines', 'restock', m ->> 'restock', 'location', m ->> 'location',
    'payments', coalesce(m -> 'payments', '[]'::jsonb),
    'effective_at', mod_sales.not_future(m ->> 'effective_at'),
    'source', (m ->> 'source') || '-refunds', 'outside_ref', m ->> 'outside_ref', 'again', m ->> 'again')));
  perform mod_sales.refund_settle(mod_sales.number_of(done ->> 'of'));
  return done - 'document_id';
end;
$$;

-- 0006's, with the question it may answer.
create or replace function mod_sales.exchange(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  given_at text := mod_sales.not_future(m ->> 'effective_at');
  zone text;
  day date;
  sale kernel.document;
  sold_on date;
  window_days text;
  given_back text[];
  taken text;
  done jsonb;
begin
  select z.time_zone into zone from foundation.business z where z.id = b;
  -- 1. the exchange's day: its moment in the business's zone, else today
  day := (coalesce(given_at::timestamptz, pg_catalog.clock_timestamp()) at time zone zone)::date;
  -- 2. the sale, its row locked first, as the kernel then locks it again (the lock order of 5c); its day, the same way
  sale := kernel.refund_of_named(m ->> 'of');
  sold_on := (sale.effective_at at time zone zone)::date;
  -- 3. the window, as it was on the exchange's day
  window_days := kernel.sale_setting('sales.exchange_window_days', day);
  if coalesce(window_days, '') <> '' and day - sold_on > window_days::integer then
    perform kernel.refuse('exchange.window',
      pg_catalog.jsonb_build_object('sale', sale.number, 'sold_on', sold_on, 'exchanged_on', day,
                                    'days', day - sold_on, 'window', window_days::integer),
      pg_catalog.format('%s was sold on %s, %s days before this exchange: the window is %s days. Record a refund '
                        'instead, if the shop agrees.', sale.number, sold_on, day - sold_on, window_days));
  end if;
  -- 4. the same item: each return's item is its sale line's, named by line or by SKU; every new line's must be one
  if kernel.sale_setting('sales.exchange_same_item', day) = 'true'
     and pg_catalog.jsonb_typeof(m -> 'returns') = 'array' and pg_catalog.jsonb_typeof(m -> 'lines') = 'array' then
    given_back := array(
      select i.code from pg_catalog.jsonb_array_elements(m -> 'returns') r
        join kernel.document_line l on l.business_id = b and l.document_id = sale.id
        join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
        join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
       where case when r ->> 'line' is not null then l.line_no::text = r ->> 'line'
                  else pg_catalog.upper(v.sku) = pg_catalog.upper(r ->> 'sku') end
       group by i.code order by i.code);
    -- returns that name no line of the sale are the kernel's to refuse, in its words
    if pg_catalog.cardinality(given_back) > 0 then
      select i.code into taken
        from pg_catalog.jsonb_array_elements(m -> 'lines') with ordinality x (line, n)
        join kernel.item_variant v on v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(x.line ->> 'sku')
        join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
       where not i.code = any (given_back)
       order by x.n limit 1;
      if taken is not null then
        perform kernel.refuse('exchange.another-item',
          pg_catalog.jsonb_build_object('given_back', pg_catalog.to_jsonb(given_back), 'taken', taken),
          pg_catalog.format('an exchange is for the same item: %s is not what was given back (%s). Record a refund '
                            'and a sale.', taken, pg_catalog.array_to_string(given_back, ', ')));
      end if;
    end if;
  end if;
  done := kernel.record_exchange(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'of', m ->> 'of', 'returns', m -> 'returns', 'lines', m -> 'lines', 'location', m ->> 'location',
    'payments', m -> 'payments', 'effective_at', given_at)));
  perform mod_sales.refund_settle(sale.id);
  return done;
end;
$$;

-- 0004's: what is not given back any more is asked about again.
create or replace function mod_sales.unrefund(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  done jsonb;
begin
  done := kernel.reverse_refund(pg_catalog.jsonb_build_object('refund', m ->> 'refund'));
  perform mod_sales.refund_settle((select mod_sales.number_of(done ->> 'of')));
  return done;
end;
$$;

-- 0008's, with the platform's word for each row and what it asks a person.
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
  matched uuid[] := '{}';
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
                                              fee_minor, net_minor, order_document_id, platform_type)
    values (b, (r ->> 'document_id')::uuid, (t ->> 'line')::integer, t ->> 'kind', t ->> 'order',
            (t ->> 'amount_minor')::bigint, (t ->> 'fee_minor')::bigint, (t ->> 'net_minor')::bigint, found_id,
            m -> 'transactions' -> ((t ->> 'line')::integer - 1) ->> 'platform_type');
    if t ->> 'kind' = 'refund' and found_id is not null then
      matched := matched || found_id;
    end if;
  end loop;
  -- what the platform gave back and the books did not: a person says which goods
  for found_id in select distinct u from pg_catalog.unnest(matched) u order by u loop
    perform mod_sales.refund_settle(found_id);
  end loop;
  perform mod_sales.payout_settle((r ->> 'document_id')::uuid, true);
  return (r - 'document_id' - 'rows' - 'source')
         || pg_catalog.jsonb_build_object('unmatched', pg_catalog.to_jsonb(unmatched));
end;
$$;

-- 0008's, with the question about money given back.
create or replace function mod_sales.orders_known(m jsonb) returns jsonb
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
        -- the words name the order, its number and both figures: who doesn't see that shop is told that there is a question
        'asks', case when kernel.in_reach(d) then mod_sales.refund_asks(d.id, (one ->> 'refunded_minor')::bigint, (one ->> 'cancelled')::boolean)
                     when mod_sales.refund_asks(d.id, (one ->> 'refunded_minor')::bigint, (one ->> 'cancelled')::boolean) is not null
                       then 'Money was given back of this order, and the books don''t have it: who sees its shop is asked' end,
        -- the id is another order's: its name, or an empty one where the reader doesn't see that shop
        'other_name', (select case when kernel.in_reach(d) then o.name else '' end from mod_sales.platform_order o
                        where o.business_id = b and o.document_id = d.id and o.name_key <> mod_sales.order_key(one ->> 'name')),
        'shipped_on', (select o.shipped_on from mod_sales.platform_order o where o.business_id = b and o.document_id = d.id),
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

create or replace function mod_sales.settle_orders(m jsonb) returns integer
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  one jsonb;
  key text;
  sale uuid;
  asked integer := 0;
begin
  for one in select * from pg_catalog.jsonb_array_elements(m -> 'orders') loop
    if one ->> 'shipped_on' is not null then
      update mod_sales.platform_order o set shipped_on = (one ->> 'shipped_on')::date, shipped_event_id = kernel.current_event_id()
        from kernel.document d
       where o.business_id = b and o.source = m ->> 'source' and o.shipped_on is null and d.business_id = b and d.id = o.document_id
         and d.outside_ref = one ->> 'id' and d.status not in ('reversed', 'voided');
    end if;
    if one ->> 'refunded_minor' is not null then
      update mod_sales.platform_order o set refunded_minor = greatest(o.refunded_minor, (one ->> 'refunded_minor')::bigint),
             cancelled = o.cancelled or coalesce((one ->> 'cancelled')::boolean, false)
        from kernel.document d
       where o.business_id = b and o.source = m ->> 'source' and d.business_id = b and d.id = o.document_id
         and d.outside_ref = one ->> 'id' and d.status not in ('reversed', 'voided')
      returning o.document_id into sale;
      if found then
        perform mod_sales.refund_settle(sale);
      end if;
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

-- ---------------------------------------------------------------- the import of payouts and of refunds

-- One payout as the books have it, for a file to be compared with.
create function mod_sales.payout_said(payout uuid) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.jsonb_build_object('document', case when kernel.in_reach(d) then d.number end, 'source', d.source,
           'undone', d.status in ('reversed', 'voided'), 'rows', t.rows, 'amount_minor', t.amount, 'fee_minor', t.fee, 'net_minor', t.net)
    from kernel.document d
   cross join lateral (select pg_catalog.count(*) as rows, coalesce(pg_catalog.sum(x.amount_minor), 0) as amount, coalesce(pg_catalog.sum(x.fee_minor), 0) as fee,
                              coalesce(pg_catalog.sum(x.net_minor), 0) as net
                         from mod_sales.payout_transaction x where x.business_id = d.business_id and x.document_id = d.id) t
   where d.business_id = foundation.current_business() and d.id = payout
$$;
revoke all on function mod_sales.payout_said(uuid) from public;

-- What the books hold of the payouts of a page. m: {batch, column, source, payouts: [reference], orders: [the orders their rows
-- name]}: each payout of the source, the one that stands first; the same reference under other sources or none, typed differently that day or
-- recorded by hand; and the orders nobody finds. `payouts_in_file` counts the payouts of the whole file: what the bank received
-- can be said of one alone.
create function mod_sales.payouts_known(m jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ours text := (m ->> 'source') || '-payouts';
  reference text;
  here uuid;
  held jsonb := '[]'::jsonb;
begin
  for reference in select * from pg_catalog.jsonb_array_elements_text(m -> 'payouts') loop
    here := null;
    select d.id into here from kernel.document d
     where d.business_id = b and d.doc_type = 'payout' and d.source = ours
       and d.outside_ref = any (array[reference, pg_catalog.upper(reference), pg_catalog.lower(reference)])
     order by (d.status not in ('reversed', 'voided')) desc, d.id desc limit 1;
    held := held || pg_catalog.jsonb_build_array(coalesce(mod_sales.payout_said(here) || '{"known": true}'::jsonb, '{}'::jsonb)
      || pg_catalog.jsonb_build_object('elsewhere', (select coalesce(pg_catalog.jsonb_agg(mod_sales.payout_said(d.id) order by d.id), '[]'::jsonb)
           from kernel.document d
          where d.business_id = b and d.doc_type = 'payout' and d.source is distinct from ours and d.status not in ('reversed', 'voided')
            and d.outside_ref = any (array[reference, pg_catalog.upper(reference), pg_catalog.lower(reference)]))));
  end loop;
  return pg_catalog.jsonb_build_object('payouts', held,
    'payouts_in_file', case when m ->> 'column' is null then 1 else
      (select pg_catalog.count(distinct pg_catalog.upper(nullif(pg_catalog.btrim(r.cells ->> ((m ->> 'column')::int - 1)), '')))
         from control.import_row r where r.business_id = b and r.batch_code = m ->> 'batch') end,
    'currency', (select a.currency from kernel.account a join foundation.business x on x.id = a.business_id
                  where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(
                        kernel.sale_setting('sales.payout_clearing_account', (pg_catalog.now() at time zone x.time_zone)::date))),
    'unfound', (select coalesce(pg_catalog.jsonb_agg(distinct w.word), '[]'::jsonb) from pg_catalog.jsonb_array_elements_text(m -> 'orders') w(word)
                 where mod_sales.order_found(m ->> 'source', w.word) is null));
end;
$$;
revoke all on function mod_sales.payouts_known(jsonb) from public;
grant execute on function mod_sales.payouts_known(jsonb) to ledger_app;

-- What the books hold of the refunds of a page. m: {source, refunds: [{id, order}]}: the refund, when it is there, with its total and its sale;
-- the sale it gives back, what is left of it, and the last refund that left nothing; and what was given back of that sale beside this list,
-- by hand or by a list of another source: it may be this very refund.
create function mod_sales.refunds_known(m jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  one jsonb;
  r kernel.document;
  d kernel.document;
  its uuid;
  answer jsonb := '[]'::jsonb;
begin
  for one in select * from pg_catalog.jsonb_array_elements(m -> 'refunds') loop
    r := null;
    d := null;
    select x.* into r from kernel.document x
     where x.business_id = b and x.source = (m ->> 'source') || '-refunds'
       and x.outside_ref = any (array[one ->> 'id', pg_catalog.upper(one ->> 'id'), pg_catalog.lower(one ->> 'id')])
     order by (x.status not in ('reversed', 'voided')) desc, x.id desc limit 1;
    select x.* into d from kernel.document x where x.business_id = b and x.id = mod_sales.order_found(m ->> 'source', one ->> 'order');
    select k.to_document_id into its from kernel.document_link k where k.business_id = b and k.from_document_id = r.id and k.kind = 'refund_of';
    answer := answer || pg_catalog.jsonb_build_array(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
      'refund', case when r.id is not null and kernel.in_reach(r) then r.number end, 'known', case when r.id is not null then true end,
      'undone', case when r.id is not null then r.status in ('reversed', 'voided') end,
      'total_minor', r.total_minor, 'same_sale', case when r.id is not null and d.id is not null then its = d.id end,
      'its_sale', (select x.number from kernel.document x where x.business_id = b and x.id = its and kernel.in_reach(x)),
      'beside', (select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('refund', case when kernel.in_reach(x) then x.number end,
                                                                          'total_minor', x.total_minor) order by x.id)
                   from kernel.document_link k join kernel.document x on x.business_id = k.business_id and x.id = k.from_document_id
                  where k.business_id = b and k.to_document_id = d.id and k.kind = 'refund_of' and x.doc_type = 'refund' and x.status = 'posted'
                    and x.source is distinct from (m ->> 'source') || '-refunds'),
      'of', case when d.id is not null and kernel.in_reach(d) then d.number end,
      'left_minor', case when d.id is not null then kernel.refund_left(d.id) end,
      'last', (select x.number from kernel.document_link k join kernel.document x on x.business_id = k.business_id and x.id = k.from_document_id
                where k.business_id = b and k.to_document_id = d.id and k.kind = 'refund_of' and x.status = 'posted' and kernel.in_reach(x)
                order by x.id desc limit 1))));
  end loop;
  return answer;
end;
$$;
revoke all on function mod_sales.refunds_known(jsonb) from public;
grant execute on function mod_sales.refunds_known(jsonb) to ledger_app;
