-- What a closed shop has sold (milestone M8, after 0088). Its customers come back after it closed: every refund was refused, as the
-- refund is the paper of the unit that sold, and so was every payment of an invoice it had issued.
--
-- - A refund, or an exchange, of a closed unit's sale or invoice is the paper of the shop that takes the goods: its unit, its people,
--   its limits. Without a location, which only a refund without a restock may be, it is the whole business's. The paper is found by its
--   number, as the customer holds it, also by who does not see the closed unit; the answer says of it what stands on it, and names
--   the closed unit.
-- - A payment of a closed unit's invoice is the paper of the nearest open unit above it. The answer names the closed one.
-- - An invoice of a closed unit is not voided where its goods would go back there: it is refunded.
-- - kernel.open_unit: a unit closed by mistake is opened again. Nothing between is changed.
-- - Who is refused at a closed unit's location reads how an earlier paper of it is put right.
-- kernel.refund_of_named, record_refund, record_exchange, record_payment, void_invoice and lines_keep_units_open are restated with these
-- changes alone.

-- The code of a unit that is closed; none of an open one.
create function kernel.unit_closed(unit uuid) returns text
language sql stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select u.code from foundation.org_unit u
   where u.business_id = foundation.current_business() and u.id = unit and u.status = 'closed'
$$;

-- The unit itself while it is open, else the nearest open one above it: the root is never closed.
create function kernel.open_above(unit uuid) returns uuid
language sql stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select above.id
    from foundation.org_unit u
    join foundation.org_unit above on above.business_id = u.business_id and pg_catalog.starts_with(u.path, above.path)
   where u.business_id = foundation.current_business() and u.id = unit and above.status = 'open'
   order by pg_catalog.length(above.path) desc limit 1
$$;
revoke all on function kernel.unit_closed(uuid), kernel.open_above(uuid) from public;

create function kernel.open_unit(unit jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  opening record;
  above text;
  since timestamptz;
begin
  select u.* into opening from foundation.org_unit u
   where u.business_id = b and u.code = pg_catalog.upper(unit ->> 'unit') for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('the unit %s does not exist', unit ->> 'unit'));
  end if;
  if opening.status = 'open' then
    return pg_catalog.jsonb_build_object('kind', 'unit', 'id', opening.id, 'code', opening.code, 'status', 'open');
  end if;
  above := kernel.unit_closed(opening.parent_id);
  if above is not null then
    perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', above),
      pg_catalog.format('%s is under %s, which is closed: open that first', opening.code, above));
  end if;
  -- the first close since it was last opened: one that is closed already may be closed again, which changes nothing
  select e.recorded_at into since from kernel.event e
   where e.business_id = b and e.command = 'unit.close' and e.result ->> 'id' = opening.id::text
     and e.seq > coalesce((select pg_catalog.max(o.seq) from kernel.event o
                            where o.business_id = b and o.command = 'unit.open' and o.result ->> 'id' = opening.id::text), 0)
   order by e.seq limit 1;
  update foundation.org_unit u set status = 'open' where u.business_id = b and u.id = opening.id;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_build_object('kind', 'unit', 'id', opening.id, 'code', opening.code, 'status', 'open',
    'closed_since', since);
end;
$$;
revoke all on function kernel.open_unit(jsonb) from public;
grant execute on function kernel.open_unit(jsonb) to ledger_app;

create or replace function kernel.refund_of_named(name text) returns kernel.document
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  d kernel.document;
begin
  select * into d from kernel.document x
   where x.business_id = b and pg_catalog.upper(x.number) = pg_catalog.upper(name) for update;
  if not found then
    select x.* into d from kernel.document x
      join kernel.event e on e.business_id = x.business_id and e.id = x.created_event_id
     where x.business_id = b and e.idempotency_key = name and x.doc_type in ('sale', 'invoice')
     order by x.number limit 1;
    if found then
      select * into d from kernel.document x where x.business_id = b and x.id = d.id for update;
    end if;
  end if;
  -- a paper of a closed shop is found by whoever holds it: by its number, never by the key of the command (0112)
  if d.id is null
     or not (kernel.in_reach(d)
             or (d.doc_type in ('sale', 'invoice') and pg_catalog.upper(d.number) = pg_catalog.upper(name)
                 and kernel.unit_closed(d.org_unit_id) is not null)) then
    perform kernel.invalid(pg_catalog.format(
      'there is no sale or invoice %s: name it by its number or by the key of the command that made it',
      coalesce(name, '(none)')));
  end if;
  if d.doc_type = 'refund' then
    perform kernel.refuse('refund.of-not-open',
      pg_catalog.jsonb_build_object('document', d.number, 'status', d.status, 'doc_type', d.doc_type),
      pg_catalog.format('%s is a refund: a refund is undone by refund.reverse, not refunded', d.number));
  end if;
  if d.doc_type not in ('sale', 'invoice') then
    perform kernel.invalid(pg_catalog.format('%s is a %s: a refund gives back a sale or an invoice', d.number, d.doc_type));
  end if;
  if (d.doc_type = 'sale' and d.status <> 'posted')
     or (d.doc_type = 'invoice' and d.status not in ('issued', 'part_paid', 'paid')) then
    perform kernel.refuse('refund.of-not-open',
      pg_catalog.jsonb_build_object('document', d.number, 'status', d.status, 'doc_type', d.doc_type),
      pg_catalog.format('%s is %s: it takes no refund', d.number, d.status));
  end if;
  return d;
end;
$$;

create or replace function kernel.record_refund(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  effective timestamptz;
  written jsonb;
  today date;
  orig kernel.document;
  closed text;
  lands uuid;
  restock boolean;
  loc kernel.account;
  sales_acc kernel.account;
  customers kernel.account;
  tax_acc kernel.account;
  inv kernel.account;
  cost_code text;
  pay_acc kernel.account;
  owing record;
  party_code text;
  asked jsonb;
  ol record;
  n integer := 0;
  i integer;
  q numeric(28, 4);
  r_units numeric(28, 4);
  g record;
  given jsonb := '[]'::jsonb;
  skus text[] := '{}';
  qtys numeric[] := '{}';
  costs bigint[] := '{}';
  total bigint := 0;
  tax bigint := 0;
  cost_sum bigint := 0;
  line_total bigint;
  line_tax bigint;
  line_cost bigint;
  all_back boolean := true;
  owed bigint;
  credited bigint := 0;
  paid_back bigint;
  pay jsonb;
  method text;
  amount bigint;
  paid bigint := 0;
  by_account jsonb := '{}'::jsonb;
  payments_answer jsonb := '[]'::jsonb;
  acc_line jsonb;
  status text;
  doc record;
  qlines jsonb := '[]'::jsonb;
  mlines jsonb := '[]'::jsonb;
  locked jsonb := '[]'::jsonb;
  standing text;
  answer jsonb;
  goods integer := 0;
  gave_net bigint := 0;
  ship_acc kernel.account;
begin
  begin
    effective := coalesce((r ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
  exception when others then
    perform kernel.invalid(pg_catalog.format('effective_at: %s is not a time', r ->> 'effective_at'));
  end;
  select (pg_catalog.now() at time zone x.time_zone)::date into today from foundation.business x where x.id = b;
  if r ->> 'restock' is null or r ->> 'restock' not in ('true', 'false') then
    perform kernel.invalid(pg_catalog.format('restock: say whether the goods go back on the shelf, true or false, not %s',
                                             coalesce(r ->> 'restock', 'nothing')));
  end if;
  restock := (r ->> 'restock') = 'true';
  -- 0. the document's row, and what is left read under it, before the valuations and the counter (23.2.1)
  orig := kernel.refund_of_named(r ->> 'of');
  if pg_catalog.jsonb_typeof(r -> 'lines') is distinct from 'array' or pg_catalog.jsonb_array_length(r -> 'lines') = 0 then
    perform kernel.invalid('a refund names the lines it gives back: goodwill credits and price changes are later');
  end if;

  -- ------------------------------------------------------------ each line given back at its own written figures
  for asked in select * from pg_catalog.jsonb_array_elements(r -> 'lines') loop
    n := n + 1;
    if asked ->> 'line' is not null then
      -- a line of goods, or a charge, which has no SKU and is named by its number alone
      select l.*, v.sku into ol from kernel.document_line l
        left join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
       where l.business_id = b and l.document_id = orig.id and l.line_no = (asked ->> 'line')::integer;
      if not found or (asked ->> 'sku' is not null and pg_catalog.upper(ol.sku) is distinct from pg_catalog.upper(asked ->> 'sku')) then
        perform kernel.invalid(pg_catalog.format('refund line %s: %s has no line %s of %s', n, orig.number,
                                                 asked ->> 'line', coalesce(asked ->> 'sku', '(no sku)')));
      end if;
    else
      if (select pg_catalog.count(*) from kernel.document_line l
            join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
           where l.business_id = b and l.document_id = orig.id
             and pg_catalog.upper(v.sku) = pg_catalog.upper(asked ->> 'sku')) > 1 then
        perform kernel.invalid(pg_catalog.format('refund line %s: %s has %s on lines %s: name the line', n, orig.number,
          asked ->> 'sku',
          (select pg_catalog.string_agg(l.line_no::text, ', ' order by l.line_no) from kernel.document_line l
             join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
            where l.business_id = b and l.document_id = orig.id
              and pg_catalog.upper(v.sku) = pg_catalog.upper(asked ->> 'sku'))));
      end if;
      select l.*, v.sku into ol from kernel.document_line l
        join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
       where l.business_id = b and l.document_id = orig.id and pg_catalog.upper(v.sku) = pg_catalog.upper(asked ->> 'sku');
      if not found then
        perform kernel.invalid(pg_catalog.format('refund line %s: %s is not on %s; its SKUs are %s', n,
          coalesce(asked ->> 'sku', '(none)'), orig.number,
          (select pg_catalog.string_agg(v.sku, ', ' order by l.line_no) from kernel.document_line l
             join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
            where l.business_id = b and l.document_id = orig.id)));
      end if;
    end if;
    if given @> pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object('line', ol.line_no)) then
      perform kernel.invalid(pg_catalog.format('refund line %s: line %s of %s is named twice', n, ol.line_no, orig.number));
    end if;
    -- a price or a tax code given is the line's: a wrong line is caught
    if asked ->> 'unit_price' is not null
       and kernel.sale_minor(asked ->> 'unit_price', pg_catalog.format('refund line %s: unit_price', n)) <> ol.unit_price_minor then
      perform kernel.refuse('refund.line-differs',
        pg_catalog.jsonb_build_object('document', orig.number, 'line', ol.line_no, 'sku', ol.sku,
          'unit_price_minor', ol.unit_price_minor, 'given_minor', kernel.sale_minor(asked ->> 'unit_price', 'unit_price')),
        pg_catalog.format('line %s of %s (%s) was sold at %s, not %s', ol.line_no, orig.number, ol.sku,
          kernel.sale_money(ol.unit_price_minor), kernel.sale_money(kernel.sale_minor(asked ->> 'unit_price', 'unit_price'))));
    end if;
    if asked ->> 'tax_code' is not null and asked ->> 'tax_code' is distinct from ol.tax_code then
      perform kernel.refuse('refund.line-differs',
        pg_catalog.jsonb_build_object('document', orig.number, 'line', ol.line_no, 'sku', ol.sku,
          'tax_code', ol.tax_code, 'given', asked ->> 'tax_code'),
        pg_catalog.format('line %s of %s (%s) was sold under %s, not %s', ol.line_no, orig.number, ol.sku, ol.tax_code,
          asked ->> 'tax_code'));
    end if;
    begin
      q := coalesce(asked ->> 'quantity', case when ol.variant_id is null then '1' end)::numeric(28, 4);
    exception when others then
      q := null;
    end;
    if q is null or q <= 0 then
      perform kernel.invalid(pg_catalog.format('refund line %s (%s): a quantity above zero, not %s', n, ol.sku,
                                               coalesce(asked ->> 'quantity', 'none')));
    end if;
    if ol.variant_id is null and q <> ol.quantity then
      perform kernel.refuse('refund.charge-whole',
        pg_catalog.jsonb_build_object('document', orig.number, 'line', ol.line_no, 'quantity', q::text),
        pg_catalog.format('line %s of %s is %s, %s: it is given back whole or not at all', ol.line_no, orig.number, ol.description,
                          kernel.sale_money(ol.total_minor)));
    end if;
    if ol.cost_minor is null and ol.variant_id is not null then
      perform kernel.invalid(pg_catalog.format('%s cannot be refunded: its line costs can''t be read (line %s)',
                                               orig.number, ol.line_no));
    end if;
    -- what posted refunds gave back of the line
    select coalesce(pg_catalog.sum(x.quantity), 0) as units, coalesce(pg_catalog.sum(x.total_minor), 0) as total,
           coalesce(pg_catalog.sum(x.tax_minor), 0) as tax, coalesce(pg_catalog.sum(x.cost_minor), 0) as cost,
           coalesce(pg_catalog.sum(x.discount_minor), 0) as discount,
           coalesce(pg_catalog.sum(x.order_discount_minor), 0) as share
      into g
      from kernel.document_link k
      join kernel.document d on d.business_id = k.business_id and d.id = k.from_document_id
      join kernel.document_line x on x.business_id = d.business_id and x.document_id = d.id
     where k.business_id = b and k.to_document_id = orig.id and k.kind = 'refund_of' and d.status = 'posted'
       and x.of_line_no = ol.line_no;
    r_units := g.units;
    if q > ol.quantity - r_units then
      perform kernel.refuse('refund.over',
        pg_catalog.jsonb_build_object('document', orig.number, 'line', ol.line_no, 'sku', ol.sku,
          'left_quantity', (ol.quantity - r_units)::text, 'quantity', q::text, 'left_minor', kernel.refund_left(orig.id)),
        pg_catalog.format('%s has %s of %s left on line %s, not %s; %s is left of it', orig.number,
          pg_catalog.trim_scale(ol.quantity - r_units), coalesce(ol.sku, ol.description), ol.line_no, pg_catalog.trim_scale(q),
          kernel.sale_money(kernel.refund_left(orig.id))));
    end if;
    -- part of a line rounds cumulatively: round(F × (r + q) ÷ Q) less what posted refunds gave back
    line_total := pg_catalog.round(ol.total_minor * (r_units + q) / ol.quantity)::bigint - g.total;
    line_tax := pg_catalog.round(coalesce(ol.tax_minor, 0) * (r_units + q) / ol.quantity)::bigint - g.tax;
    line_cost := pg_catalog.round(ol.cost_minor * (r_units + q) / ol.quantity)::bigint - g.cost;
    if r_units + q < ol.quantity then
      all_back := false;
    end if;
    given := given || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'line', ol.line_no, 'of_line_no', ol.line_no, 'sku', ol.sku, 'quantity', q::text,
      'unit_price_minor', ol.unit_price_minor, 'total_minor', line_total, 'tax_code', ol.tax_code,
      'tax_rate', ol.tax_rate, 'tax_minor', line_tax,
      'discount_minor', pg_catalog.round(ol.discount_minor * (r_units + q) / ol.quantity)::bigint - g.discount,
      'order_discount_minor', pg_catalog.round(ol.order_discount_minor * (r_units + q) / ol.quantity)::bigint - g.share,
      'cost_minor', line_cost)
      || case when ol.variant_id is null then pg_catalog.jsonb_build_object('description', ol.description) else '{}'::jsonb end);
    if ol.variant_id is null then
      gave_net := gave_net + line_total - line_tax;
    else
      goods := goods + 1;
      skus := skus || ol.sku;
      qtys := qtys || q::numeric;
      costs := costs || line_cost;
      cost_sum := cost_sum + line_cost;
    end if;
    total := total + line_total;
    tax := tax + line_tax;
  end loop;
  -- a charge alone puts nothing back on a shelf
  restock := restock and goods > 0;
  -- the refund is the paper of the shop that sold; of a closed one, of the shop that takes the goods, or of the business (0112)
  lands := orig.org_unit_id;
  closed := kernel.unit_closed(orig.org_unit_id);
  if closed is not null then
    if r ->> 'location' is not null then
      lands := (kernel.stock_location(r ->> 'location')).org_unit_id;
    elsif restock then
      perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', closed, 'document', orig.number),
        pg_catalog.format('the unit %s, which sold %s, is closed: name the location that takes the goods back', closed, orig.number));
    else
      lands := kernel.root_unit(b);
    end if;
  end if;
  -- every line of the document given back in full (with what posted refunds gave)
  if all_back then
    all_back := not exists (
      select 1 from kernel.document_line l
       where l.business_id = b and l.document_id = orig.id
         and l.quantity > coalesce((select pg_catalog.sum(x.quantity) from kernel.document_link k
                                      join kernel.document d on d.business_id = k.business_id and d.id = k.from_document_id
                                      join kernel.document_line x on x.business_id = d.business_id and x.document_id = d.id
                                     where k.business_id = b and k.to_document_id = orig.id and k.kind = 'refund_of'
                                       and d.status = 'posted' and x.of_line_no = l.line_no), 0)
                          + coalesce((select (e ->> 'quantity')::numeric from pg_catalog.jsonb_array_elements(given) e
                                       where (e ->> 'line')::integer = l.line_no), 0));
  end if;

  -- ------------------------------------------------------------ a credit note settles what is owed first
  if orig.doc_type = 'invoice' then
    select * into owing from kernel.invoice_owing(orig.id);
    owed := kernel.invoice_owed(orig.id);
    credited := least(total, owed);
  end if;
  paid_back := total - credited;

  -- ------------------------------------------------------------ the payments: what is paid back, by any way
  if r ->> 'pay_by' is not null then
    -- an exchange's refund: paid back by its payment's way (record_exchange checks the difference)
    r := r || pg_catalog.jsonb_build_object('payments', case when paid_back = 0 then '[]'::jsonb else
           pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object('method', r ->> 'pay_by',
                                                                       'amount', kernel.sale_money(paid_back))) end);
  end if;
  for pay in select * from pg_catalog.jsonb_array_elements(coalesce(r -> 'payments', '[]'::jsonb)) loop
    method := pay ->> 'method';
    if method is null or not exists (select 1 from control.setting_def w
                                      where w.business_id = b and w.code = 'sales.method.' || method) then
      perform kernel.invalid(pg_catalog.format('%s is not a way to pay of the business: its ways are %s',
        coalesce(method, '(none)'),
        (select coalesce(pg_catalog.string_agg(pg_catalog.substr(d.code, 14), ', ' order by d.code), 'none')
           from control.setting_def d
          where d.business_id = b and d.code like 'sales.method.%'
            and kernel.sale_setting(d.code, today) is not null)));
    end if;
    pay_acc := kernel.sale_account(pg_catalog.format('sales.method.%s', method), today);
    amount := kernel.sale_minor(pay ->> 'amount', pg_catalog.format('payment %s: amount', method));
    if amount is null or amount <= 0 then
      perform kernel.invalid(pg_catalog.format('payment %s: an amount above zero', method));
    end if;
    by_account := by_account || pg_catalog.jsonb_build_object(pay_acc.code, pg_catalog.jsonb_build_object(
      'amount', coalesce((by_account -> pay_acc.code ->> 'amount')::bigint, 0) + amount, 'currency', pay_acc.currency));
    paid := paid + amount;
  end loop;
  if paid <> paid_back then
    perform kernel.refuse('refund.payments',
      pg_catalog.jsonb_build_object('total_minor', total, 'credited_minor', credited, 'paid_back_minor', paid_back,
                                    'payments_minor', paid, 'difference_minor', paid - paid_back),
      pg_catalog.format('the refund pays back %s%s; its payments add up to %s: %s %s', kernel.sale_money(paid_back),
        case when credited > 0 then pg_catalog.format(' (%s less %s to what %s owes)', kernel.sale_money(total),
                                                      kernel.sale_money(credited), orig.number) else '' end,
        kernel.sale_money(paid), kernel.sale_money(pg_catalog.abs(paid - paid_back)),
        case when paid < paid_back then 'short' else 'over' end));
  end if;

  -- ------------------------------------------------------------ the accounts, the place, the party
  sales_acc := kernel.sale_account('sales.sales_account', today);
  if gave_net <> 0 then
    ship_acc := kernel.sale_account('sales.shipping_account', today);
  end if;
  if tax <> 0 then
    tax_acc := kernel.sale_account('tax.output_account', today);
  end if;
  if restock then
    customers := kernel.sale_account('sales.customers_boundary', today);
    inv := kernel.sale_inventory(today);
    select c.code into cost_code from kernel.account c where c.business_id = b and c.id = inv.cost_account_id;
    if cost_code is null then
      perform kernel.invalid(pg_catalog.format('%s names no cost account: a restock takes its cost back from it', inv.code));
    end if;
    if r ->> 'location' is not null then
      loc := kernel.stock_location(r ->> 'location');
    else
      loc := kernel.refund_location(orig.id);
      if loc.id is null then
        perform kernel.invalid(pg_catalog.format('%s moved no goods: give the location they go back to', orig.number));
      end if;
    end if;
  end if;
  select p.code into party_code from kernel.party p where p.business_id = b and p.id = orig.party_id;
  select x.first_status into status from kernel.numbering x where x.business_id = b and x.doc_type = 'refund';

  -- ------------------------------------------------------------ 1. the valuations of the variants restocked
  if restock then
    locked := kernel.lock_valuations(pg_catalog.to_jsonb(skus));
  end if;
  -- 2. the number, in the document's unit, to its party
  select * into doc from kernel.make_document(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'doc_type', 'refund', 'status', coalesce(status, 'posted'), 'unit', lands, 'party', party_code,
    'effective_at', effective, 'total_minor', total, 'tax_minor', tax, 'currency', sales_acc.currency,
    'source', r ->> 'source', 'outside_ref', r ->> 'outside_ref', 'again', r ->> 'again')));
  perform kernel.write_document_lines(doc.id, (select pg_catalog.jsonb_agg(e - 'line') from pg_catalog.jsonb_array_elements(given) e));
  perform kernel.link_documents(doc.id, orig.id, 'refund_of');
  -- 3. the goods back on the shelf
  if restock then
    for i in 1 .. goods loop
      qlines := qlines || pg_catalog.jsonb_build_array(
        pg_catalog.jsonb_build_object('account', customers.code, 'sku', skus[i], 'quantity', (-qtys[i])::text),
        pg_catalog.jsonb_build_object('account', loc.code, 'sku', skus[i], 'quantity', qtys[i]::text));
    end loop;
    perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'lines', qlines, 'document_id', doc.id,
                                                             'effective_at', effective), null);
  end if;
  -- 4. the money entry: paid back by method, what is owed credited, sales and tax given back, the restock at cost
  for acc_line in select pg_catalog.jsonb_build_object('account', e.key, 'amount', e.value -> 'amount',
                                                      'currency', e.value -> 'currency')
             from pg_catalog.jsonb_each(by_account) e order by e.key loop
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', acc_line ->> 'account', 'amount_minor', -(acc_line ->> 'amount')::bigint,
      'currency', acc_line ->> 'currency'));
    payments_answer := payments_answer || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', acc_line ->> 'account', 'amount_minor', (acc_line ->> 'amount')::bigint));
  end loop;
  if credited > 0 then
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', owing.code, 'amount_minor', -credited, 'currency', owing.currency, 'party', owing.party));
  end if;
  if total - tax - gave_net <> 0 then
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', sales_acc.code, 'amount_minor', total - tax - gave_net, 'currency', sales_acc.currency));
  end if;
  if gave_net <> 0 then
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', ship_acc.code, 'amount_minor', gave_net, 'currency', ship_acc.currency));
  end if;
  if tax <> 0 then
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', tax_acc.code, 'amount_minor', tax, 'currency', tax_acc.currency));
  end if;
  if restock then
    for i in 1 .. goods loop
      mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
        'account', inv.code, 'currency', inv.currency, 'amount_minor', costs[i],
        'values', pg_catalog.jsonb_build_object('sku', skus[i], 'quantity', qtys[i]::text, 'restock', true)));
    end loop;
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', cost_code, 'amount_minor', -cost_sum, 'currency', inv.currency));
  end if;
  written := kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'money', 'lines', mlines, 'document_id', doc.id,
                                                              'effective_at', effective), null);
  -- the cost its sale took may be that of a delivery undone since
  if restock and goods > 0 then
    perform kernel.put_right(array[(written ->> 'entry_id')::uuid], effective);
  end if;
  -- 5. an invoice moves by the kernel: by what it owes, or credited when every line is given back
  answer := pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('closed_unit', closed)) || pg_catalog.jsonb_build_object(
    'document', doc.number, 'document_id', doc.id, 'of', orig.number, 'status', coalesce(status, 'posted'),
    'total_minor', total, 'tax_minor', tax, 'credited_minor', credited, 'paid_back_minor', paid_back,
    'lines', (select pg_catalog.jsonb_agg(case when restock then e else e - 'cost_minor' end
                                            - 'unit_price_minor' - 'of_line_no' - 'tax_rate')
                from pg_catalog.jsonb_array_elements(given) e),
    'payments', payments_answer, 'left_minor', kernel.refund_left(orig.id),
    'valuations_locked', pg_catalog.jsonb_array_length(locked));
  if orig.doc_type = 'invoice' then
    standing := kernel.invoice_standing(orig.id, all_back);
    if standing <> orig.status then
      perform kernel.move_document(orig.id, standing, true);
    end if;
    answer := answer || pg_catalog.jsonb_build_object('owed_minor', kernel.invoice_owed(orig.id), 'invoice_status', standing);
  end if;
  return answer;
end;
$$;

create or replace function kernel.record_exchange(x jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  orig kernel.document;
  pay jsonb;
  method text;
  amount bigint;
  skus jsonb;
  loc kernel.account;
  party_code text;
  refunded jsonb;
  returned bigint;
  worked jsonb;
  sold bigint;
  made jsonb;
  today date;
  day date;
  effective timestamptz;
begin
  begin
    effective := coalesce((x ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
  exception when others then
    perform kernel.invalid(pg_catalog.format('effective_at: %s is not a time', x ->> 'effective_at'));
  end;
  select (effective at time zone z.time_zone)::date, (pg_catalog.now() at time zone z.time_zone)::date into day, today
    from foundation.business z where z.id = b;
  -- 0. the sale's row, and what is left read under it
  orig := kernel.refund_of_named(x ->> 'of');
  if orig.doc_type <> 'sale' then
    perform kernel.invalid(pg_catalog.format('%s is an invoice: an exchange is of a sale paid at once', orig.number));
  end if;
  if pg_catalog.jsonb_typeof(x -> 'returns') is distinct from 'array' or pg_catalog.jsonb_array_length(x -> 'returns') = 0 then
    perform kernel.invalid('an exchange names what is given back: its returns');
  end if;
  if pg_catalog.jsonb_typeof(x -> 'lines') is distinct from 'array' or pg_catalog.jsonb_array_length(x -> 'lines') = 0 then
    perform kernel.invalid('an exchange names what is taken instead: its lines');
  end if;
  if pg_catalog.jsonb_typeof(x -> 'payments') is distinct from 'array' or pg_catalog.jsonb_array_length(x -> 'payments') <> 1 then
    perform kernel.invalid('an exchange has one payment: the difference, by one way (below zero the shop pays back)');
  end if;
  pay := x -> 'payments' -> 0;
  method := pay ->> 'method';
  amount := kernel.sale_minor(pay ->> 'amount', 'payment: amount');
  if method is null or amount is null then
    perform kernel.invalid('an exchange''s payment names a way and an amount (0.00 when the prices are the same)');
  end if;
  -- the new lines worked out first, at the exchange's day's rate: the valuations of both sides locked in one call
  worked := kernel.sale_lines('sale', x -> 'lines', null, true, kernel.sale_setting('tax.rounding', today), day);
  sold := (worked ->> 'total_minor')::bigint;
  select pg_catalog.jsonb_agg(s) into skus from (
    select v.sku as s from kernel.document_line l join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
     where l.business_id = b and l.document_id = orig.id
       and pg_catalog.upper(v.sku) in (select pg_catalog.upper(e ->> 'sku') from pg_catalog.jsonb_array_elements(x -> 'returns') e)
    union
    select e ->> 'sku' from pg_catalog.jsonb_array_elements(worked -> 'lines') e) u;
  -- 1. the valuations of returned and new variants, one call
  perform kernel.lock_valuations(skus);
  -- 2. R-: the returns, restocked at their lines' figures and cost, paid back by the payment's way
  refunded := kernel.record_refund(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'of', orig.number, 'lines', x -> 'returns', 'restock', 'true', 'location', x ->> 'location', 'pay_by', method,
    'effective_at', effective)));
  returned := (refunded ->> 'total_minor')::bigint;
  if amount <> sold - returned then
    perform kernel.refuse('exchange.payments',
      pg_catalog.jsonb_build_object('returned_minor', returned, 'sold_minor', sold, 'difference_minor', sold - returned,
                                    'payment_minor', amount),
      pg_catalog.format('%s is given back and %s taken: the payment is the difference, %s, not %s',
        kernel.sale_money(returned), kernel.sale_money(sold), kernel.sale_money(sold - returned), kernel.sale_money(amount)));
  end if;
  -- 3. S-: the new lines, a sale's, paid by the payment's way
  if x ->> 'location' is not null then
    loc := kernel.stock_location(x ->> 'location');
  else
    loc := kernel.refund_location(orig.id);
  end if;
  select p.code into party_code from kernel.party p where p.business_id = b and p.id = orig.party_id;
  made := kernel.record_sale(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'location', loc.code, 'lines', x -> 'lines', 'party', party_code, 'effective_at', effective,
    'payments', pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object('method', method,
                                                                           'amount', kernel.sale_money(sold))))));
  perform kernel.link_documents((made ->> 'document_id')::uuid, orig.id, 'exchange_of');
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('closed_unit', refunded -> 'closed_unit'))
    || pg_catalog.jsonb_build_object('document', refunded ->> 'document', 'refund', refunded ->> 'document',
    'sale', made ->> 'document', 'of', orig.number, 'returned_minor', returned, 'sold_minor', sold,
    'difference_minor', sold - returned, 'left_minor', kernel.refund_left(orig.id),
    'returns', refunded -> 'lines', 'lines', made -> 'lines');
end;
$$;

create or replace function kernel.record_payment(p jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  today date;
  invoice kernel.document;
  owed bigint;
  method text := p ->> 'method';
  pay_acc kernel.account;
  amount bigint;
  owing record;
  status text;
  doc record;
  left_owed bigint;
  moved_to text;
begin
  select (pg_catalog.now() at time zone x.time_zone)::date into today from foundation.business x where x.id = b;
  -- 0. the invoice's row, and what it owes read under it, before the payment's counter (22.2.4)
  invoice := kernel.sale_document_named('invoice', p ->> 'invoice');
  if invoice.status not in ('issued', 'part_paid') then
    perform kernel.refuse('payment.invoice-not-open',
      pg_catalog.jsonb_build_object('invoice', invoice.number, 'status', invoice.status),
      pg_catalog.format('%s is %s: it takes no payment', invoice.number, invoice.status));
  end if;
  owed := kernel.invoice_owed(invoice.id);
  -- the way to pay: one of the business's, as a sale's
  if method is null or not exists (select 1 from control.setting_def d
                                    where d.business_id = b and d.code = 'sales.method.' || method) then
    perform kernel.invalid(pg_catalog.format('%s is not a way to pay of the business: its ways are %s',
      coalesce(method, '(none)'),
      (select coalesce(pg_catalog.string_agg(pg_catalog.substr(d.code, 14), ', ' order by d.code), 'none')
         from control.setting_def d
        where d.business_id = b and d.code like 'sales.method.%'
          and kernel.sale_setting(d.code, today) is not null)));
  end if;
  pay_acc := kernel.sale_account('sales.method.' || method, today);
  amount := kernel.sale_minor(p ->> 'amount', 'amount');
  if amount is null or amount <= 0 then
    perform kernel.invalid(pg_catalog.format('a payment of %s is an amount above zero', invoice.number));
  end if;
  if amount > owed then
    perform kernel.refuse('payment.over',
      pg_catalog.jsonb_build_object('invoice', invoice.number, 'owed_minor', owed, 'amount_minor', amount,
                                    'over_minor', amount - owed),
      pg_catalog.format('%s owes %s; a payment of %s is over by %s (what was paid is what was kept)', invoice.number,
                        kernel.sale_money(owed), kernel.sale_money(amount), kernel.sale_money(amount - owed)));
  end if;
  -- what is owed is credited where the invoice wrote it, under its party
  select a.code, a.currency, x.code as party into owing
    from kernel.entry e
    join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
    join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
    join kernel.party x on x.business_id = l.business_id and x.id = l.party_id
   where e.business_id = b and e.document_id = invoice.id and e.kind = 'money' and e.reverses_entry_id is null
   order by e.id, l.line_no limit 1;
  if not found then
    perform kernel.invalid(pg_catalog.format('%s has no line of what is owed', invoice.number));
  end if;
  select x.first_status into status from kernel.numbering x where x.business_id = b and x.doc_type = 'payment';
  -- 1. the number, in the invoice's unit, or the open one above it (0112), to its party
  select * into doc from kernel.make_document(pg_catalog.jsonb_build_object(
    'doc_type', 'payment', 'status', coalesce(status, 'posted'), 'unit', kernel.open_above(invoice.org_unit_id), 'party', owing.party,
    'total_minor', amount, 'tax_minor', 0, 'currency', owing.currency));
  perform kernel.write_document_lines(doc.id, pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
    'description', pg_catalog.format('%s by %s', invoice.number, method), 'total_minor', amount, 'tax_minor', 0)));
  perform kernel.link_documents(doc.id, invoice.id, 'payment_for');
  -- 2. the money entry: the method's account debited, the receivable credited under the party
  perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'money', 'document_id', doc.id,
    'lines', pg_catalog.jsonb_build_array(
      pg_catalog.jsonb_build_object('account', pay_acc.code, 'amount_minor', amount, 'currency', pay_acc.currency),
      pg_catalog.jsonb_build_object('account', owing.code, 'amount_minor', -amount, 'currency', owing.currency,
                                    'party', owing.party))), null);
  -- 3. the invoice moves by the kernel: part paid, or paid
  left_owed := owed - amount;
  moved_to := case when left_owed = 0 then 'paid' else 'part_paid' end;
  if moved_to <> invoice.status then
    perform kernel.move_document(invoice.id, moved_to, true);
  end if;
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('closed_unit', kernel.unit_closed(invoice.org_unit_id)))
    || pg_catalog.jsonb_build_object('document', doc.number, 'document_id', doc.id, 'status', coalesce(status, 'posted'),
    'invoice', invoice.number, 'amount_minor', amount, 'owed_minor', left_owed, 'invoice_status', moved_to);
end;
$$;

create or replace function kernel.void_invoice(i jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  invoice kernel.document;
  paid bigint;
  refunded_by text;
begin
  -- 0. the invoice's row, as a payment locks it (22.2.4)
  invoice := kernel.sale_document_named('invoice', i ->> 'invoice');
  refunded_by := kernel.refund_posted(invoice.id);
  if refunded_by is not null then
    perform kernel.refuse('invoice.void-refunded',
      pg_catalog.jsonb_build_object('invoice', invoice.number, 'refund', refunded_by),
      pg_catalog.format('%s has a refund posted, %s: it is not voided', invoice.number, refunded_by));
  end if;
  paid := kernel.invoice_paid(invoice.id);
  if paid > 0 then
    perform kernel.refuse('invoice.void-paid',
      pg_catalog.jsonb_build_object('invoice', invoice.number, 'paid_minor', paid),
      pg_catalog.format('%s has %s paid: it is not voided; refund it instead', invoice.number, kernel.sale_money(paid)));
  end if;
  -- its goods would go back into a shop that is closed: a refund takes them where they are now, and credits what is owed (0112)
  if kernel.unit_closed(invoice.org_unit_id) is not null and (kernel.refund_location(invoice.id)).id is not null then
    perform kernel.refuse('unit.closed',
      pg_catalog.jsonb_build_object('unit', kernel.unit_closed(invoice.org_unit_id), 'invoice', invoice.number),
      pg_catalog.format('the unit %s, which issued %s, is closed: its goods can''t go back there. Refund it instead, with the location '
                        'that takes them, or without a restock where they are gone: nothing is owed then',
                        kernel.unit_closed(invoice.org_unit_id), invoice.number));
  end if;
  perform kernel.reverse_entries(invoice.created_event_id, null);
  perform kernel.move_document(invoice.id, 'voided', true);
  return pg_catalog.jsonb_build_object('document', invoice.number, 'status', 'voided',
    'returned', (select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', v.sku,
                                   'quantity', l.quantity::text) order by l.line_no), '[]'::jsonb)
                   from kernel.document_line l
                   join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
                  where l.business_id = invoice.business_id and l.document_id = invoice.id));
end;
$$;

create or replace function kernel.lines_keep_units_open() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  the_unit record;
  location text;
begin
  for the_unit in
    select u.id, u.business_id, u.code, u.status from foundation.org_unit u
     where (u.business_id, u.id) in (select a.business_id, a.org_unit_id
                                       from new_lines l
                                       join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
                                      where l.variant_id is not null and a.org_unit_id is not null)
     order by u.id
  loop
    if the_unit.status = 'closed' then
      select pg_catalog.min(a.code) into location from new_lines l
        join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
       where a.business_id = the_unit.business_id and a.org_unit_id = the_unit.id;
      perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', the_unit.code, 'account', location),
        pg_catalog.format('the unit %s is closed: nothing goes into or out of its location %s. To put right an earlier paper of it, '
                          'open it, undo that paper and close it again', the_unit.code, location));
    end if;
  end loop;
  return null;
end;
$$;
