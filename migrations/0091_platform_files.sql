-- What the other files of a platform need of the kernel (milestone M8, task 9b; design m8-shop-track.md, section 30): stock that
-- comes in before its cost is known, and a refund with the platform's own reference.

-- the look for a payout under every source: the one typed differently yesterday
create index document_payout_ref on kernel.document (business_id, outside_ref) where doc_type = 'payout';

-- 0076's, with cost_later: units without a cost, worth nothing until it is given.
create or replace function kernel.open_stock(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  effective timestamptz;
  inv kernel.account;
  loc kernel.account;
  line jsonb;
  skus jsonb := '[]'::jsonb;
  codes text[] := '{}';
  q numeric(28, 4);
  cost bigint;
  amount bigint;
  total bigint := 0;
  variant record;
  have numeric(28, 4);
  never boolean;
  doc record;
  qlines jsonb := '[]'::jsonb;
  mlines jsonb := '[]'::jsonb;
  answer jsonb := '[]'::jsonb;
  other record;
  missing text;
  sold jsonb;
  later boolean := coalesce((m ->> 'cost_later')::boolean, false);
begin
  begin
    effective := coalesce((m ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
  exception when others then
    perform kernel.invalid(pg_catalog.format('effective_at: %s is not a time', m ->> 'effective_at'));
  end;
  if effective > pg_catalog.clock_timestamp() then
    perform kernel.invalid(pg_catalog.format('effective_at: %s is in the future: stock is opened when it is there', m ->> 'effective_at'));
  end if;
  if pg_catalog.jsonb_typeof(m -> 'lines') is distinct from 'array' or pg_catalog.jsonb_array_length(m -> 'lines') = 0 then
    perform kernel.invalid('opening stock has at least one line');
  end if;
  select n.code into missing from pg_catalog.unnest(array['BND-OPENING', 'OPENING']) n(code)
   where not exists (select 1 from kernel.account a where a.business_id = b and a.code = n.code);
  if found then
    perform kernel.invalid(pg_catalog.format(
      'there is no account %s: opening stock comes from BND-OPENING, against OPENING. The guided set-up makes both (tql setup)', missing));
  end if;
  inv := kernel.stock_location_money(m -> 'accounts' ->> 'inventory');
  -- every line, before anything is locked
  for line in select * from pg_catalog.jsonb_array_elements(m -> 'lines') loop
    loc := kernel.stock_location(line ->> 'location');
    if not exists (select 1 from kernel.item_variant x
                    where x.business_id = b and pg_catalog.upper(x.sku) = pg_catalog.upper(line ->> 'sku')) then
      perform kernel.invalid(pg_catalog.format('the sku %s does not exist', coalesce(line ->> 'sku', '(none)')));
    end if;
    begin
      q := (line ->> 'quantity')::numeric(28, 4);
      cost := (line ->> 'unit_cost_minor')::bigint;
    exception when others then
      perform kernel.invalid(pg_catalog.format('%s: a quantity and a unit cost are numbers', line ->> 'sku'));
    end;
    if q is null or q <= 0 then
      perform kernel.invalid(pg_catalog.format('%s: a quantity above zero', line ->> 'sku'));
    end if;
    if later and cost is not null then
      perform kernel.invalid(pg_catalog.format('%s has a unit cost: cost_later is for goods whose cost is not known yet', line ->> 'sku'));
    end if;
    if not later and (cost is null or cost <= 0) then
      perform kernel.refuse('stock.unit-cost', pg_catalog.jsonb_build_object('sku', line ->> 'sku'),
        pg_catalog.format('%s: opening stock gives each line''s unit cost, above zero', line ->> 'sku'));
    end if;
    if pg_catalog.upper(loc.code || '/' || (line ->> 'sku')) = any (codes) then
      perform kernel.invalid(pg_catalog.format('%s at %s is on two lines: opening stock names each once', line ->> 'sku', loc.code));
    end if;
    codes := codes || pg_catalog.upper(loc.code || '/' || (line ->> 'sku'));
    skus := skus || pg_catalog.jsonb_build_array(line ->> 'sku');
  end loop;

  perform kernel.lock_valuations(skus);
  select * into doc from kernel.make_document(pg_catalog.jsonb_build_object(
    'doc_type', 'stock_receipt', 'status', 'posted', 'effective_at', effective,
    'unit', kernel.entry_lands(null, array(select l ->> 'location' from pg_catalog.jsonb_array_elements(m -> 'lines') l))));
  for line in select * from pg_catalog.jsonb_array_elements(m -> 'lines') loop
    loc := kernel.stock_location(line ->> 'location');
    q := (line ->> 'quantity')::numeric(28, 4);
    select v.id, v.sku into variant from kernel.item_variant v
     where v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(line ->> 'sku');
    -- never valued: nothing of it ever came in with a cost
    select k.amount_before = 0 and x.last_receipt_cost_minor is null into never
      from pg_temp.valuation_book k join kernel.valuation x on x.business_id = b and x.variant_id = k.variant_id
     where k.variant_id = variant.id;
    -- the loop itself gives costs: what was there before it is what the book was opened with
    never := never or exists (select 1 from pg_catalog.jsonb_array_elements(answer) a
                               where a ->> 'sku' = variant.sku and (a ->> 'never')::boolean);
    select coalesce(pg_catalog.sum(k.quantity_posted), 0) into have from kernel.balance k
     where k.business_id = b and k.account_id = loc.id and k.variant_id = variant.id;
    if later then
      -- worth nothing until their cost is given: only for goods that never had one, and once at each place. What came in and was
      -- reversed did not come in
      if exists (select 1 from kernel.entry_line l join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
                  where l.business_id = b and l.account_id = loc.id and l.variant_id = variant.id and e.phase = 'posted'
                    and e.reverses_entry_id is null
                    and not exists (select 1 from kernel.entry u where u.business_id = b and u.reverses_entry_id = e.id)) then
        perform kernel.refuse('stock.open-after-movements',
          pg_catalog.jsonb_build_object('location', loc.code, 'sku', variant.sku),
          pg_catalog.format('%s is at %s already: stock is opened once, before anything moves. Its cost is given with stock open, or '
                            'the product file; what is counted now is a count (stockcount open)', variant.sku, loc.code));
      end if;
      if not never then
        perform kernel.refuse('stock.has-cost', pg_catalog.jsonb_build_object('sku', variant.sku),
          pg_catalog.format('%s has a cost already: units without one beside them would halve it. Give theirs', variant.sku));
      end if;
    elsif never and have <> 0 then
      if have <> q then
        perform kernel.refuse('stock.open-other-quantity',
          pg_catalog.jsonb_build_object('location', loc.code, 'sku', variant.sku, 'on_hand', have::text, 'asked', q::text),
          pg_catalog.format('%s holds %s of %s, counted before its stock had a cost: opening gives the cost of what is there, and %s was given',
                            loc.code, pg_catalog.trim_scale(have), variant.sku, pg_catalog.trim_scale(q)));
      end if;
    elsif not never and exists (select 1 from kernel.entry_line l join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
                                 where l.business_id = b and l.account_id = loc.id and l.variant_id = variant.id
                                   and e.phase = 'posted') then
      perform kernel.refuse('stock.open-after-movements',
        pg_catalog.jsonb_build_object('location', loc.code, 'sku', variant.sku),
        pg_catalog.format('%s has moved at %s already: stock is opened once, before anything moves. What is counted now is a count (stockcount open)',
                          variant.sku, loc.code));
    end if;
    amount := case when later then 0 else pg_catalog.round(q * (line ->> 'unit_cost_minor')::bigint)::bigint end;
    if have <> 0 and never and not later then
      -- they are there, and in this event's book: taken out of it here, so that the line that values them, which is a
      -- receipt's, puts them back with their cost. They cross nothing, and the book is told so
      update pg_temp.valuation_book k set on_hand = k.on_hand - q, crossed_units = k.crossed_units + q
       where k.variant_id = variant.id;
    else
      qlines := qlines || pg_catalog.jsonb_build_array(
        pg_catalog.jsonb_build_object('account', 'BND-OPENING', 'sku', variant.sku, 'quantity', (-q)::text),
        pg_catalog.jsonb_build_object('account', loc.code, 'sku', variant.sku, 'quantity', q::text));
    end if;
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', inv.code, 'amount_minor', amount, 'currency', inv.currency,
      -- without a cost they come in as goods put back do: a receipt would set their last cost, to nothing
      'values', pg_catalog.jsonb_build_object('sku', variant.sku, 'quantity', q::text, 'restock', later)));
    total := total + amount;
    answer := answer || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'location', loc.code, 'sku', variant.sku, 'quantity', q::text, 'was_there', never and have <> 0, 'never', never));
  end loop;
  -- a cost is an average over all the business holds: units without one elsewhere would halve it
  for other in
    select a.code, v.sku, k.quantity_posted as q, coalesce(foundation.sees_unit(a.org_unit_id), false) as seen
      from (select distinct x ->> 'sku' as sku from pg_catalog.jsonb_array_elements(answer) x where (x ->> 'never')::boolean) n
      join kernel.item_variant v on v.business_id = b and v.sku = n.sku
      join kernel.balance k on k.business_id = b and k.variant_id = v.id and k.quantity_posted <> 0
      join kernel.account a on a.business_id = b and a.id = k.account_id and a.kind = 'quantity'
     where not later and not pg_catalog.upper(a.code || '/' || v.sku) = any (codes)
     order by a.code, v.sku limit 1
  loop
    perform kernel.refuse('stock.open-elsewhere',
      pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('sku', other.sku, 'location', case when other.seen then other.code end)),
      pg_catalog.format('%s is at %s too, without a cost: open it at every location that holds it in one command',
                        other.sku, case when other.seen then other.code else 'another location' end));
  end loop;
  -- what was sold of them before, at nothing: it stays so, and the answer says what is missing
  select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', x.sku, 'quantity', x.units::text,
           'missing_minor', pg_catalog.round(x.units * x.each)::bigint) order by x.sku) into sold
    from (select v.sku, kernel.sold_at_no_cost(v.id, true) as units, n.each
            from (select z.sku, pg_catalog.sum((l ->> 'quantity')::numeric * (l ->> 'unit_cost_minor')::bigint)
                                               / pg_catalog.sum((l ->> 'quantity')::numeric) as each
                    from (select distinct y ->> 'sku' as sku from pg_catalog.jsonb_array_elements(answer) y
                           where (y ->> 'never')::boolean and not later) z
                    join pg_catalog.jsonb_array_elements(m -> 'lines') l on pg_catalog.upper(l ->> 'sku') = pg_catalog.upper(z.sku)
                   group by z.sku) n
            join kernel.item_variant v on v.business_id = b and v.sku = n.sku) x
   where x.units > 0;
  if qlines <> '[]'::jsonb then
    perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'lines', qlines, 'document_id', doc.id,
                                                             'effective_at', effective), null);
  end if;
  if total <> 0 then
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', 'OPENING', 'amount_minor', -total, 'currency', inv.currency));
  end if;
  perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'money', 'lines', mlines, 'document_id', doc.id,
                                                           'effective_at', effective), null);
  return pg_catalog.jsonb_build_object('document', doc.number, 'status', 'posted', 'amount_minor', total,
    'lines', (select pg_catalog.jsonb_agg(x - 'never') from pg_catalog.jsonb_array_elements(answer) x))
    || case when later then pg_catalog.jsonb_build_object('cost_later', true) else '{}'::jsonb end
    || case when sold is null then '{}'::jsonb else pg_catalog.jsonb_build_object('sold_at_no_cost', sold) end;
end;
$$;

-- 0088's, with a source and its reference, taken once.
create or replace function kernel.record_refund(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  effective timestamptz;
  today date;
  orig kernel.document;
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
    'doc_type', 'refund', 'status', coalesce(status, 'posted'), 'unit', orig.org_unit_id, 'party', party_code,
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
  perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'money', 'lines', mlines, 'document_id', doc.id,
                                                           'effective_at', effective), null);
  -- 5. an invoice moves by the kernel: by what it owes, or credited when every line is given back
  answer := pg_catalog.jsonb_build_object(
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
