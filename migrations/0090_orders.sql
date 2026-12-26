-- An order of a platform (milestone M8, task 9a; design m8-shop-track.md, section 27): its shipping is a charge line of the
-- sale, and can be given back; the tax it states is booked; a reference whose document was undone can be recorded once more,
-- by who says so; and the rows of one group of an import are read together, wherever they stand in the file.

-- ---------------------------------------------------------------- a reference is taken by the document that stands

drop index kernel.document_outside_ref;
create unique index document_outside_ref on kernel.document (business_id, source, outside_ref)
  where source is not null and status not in ('reversed', 'voided');
-- the look for every document of a reference, standing or not, before each new one: the unique index serves only a query that
-- names the status
create index document_outside_ref_all on kernel.document (business_id, source, outside_ref) where source is not null;

-- 0083's, with a reference whose document was undone.
create or replace function kernel.make_document(doc jsonb) returns table (id uuid, number text)
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  doc_type text := doc ->> 'doc_type';
  status text := coalesce(doc ->> 'status', 'posted');
  effective timestamptz;
  unit uuid;
  the_unit record;
  total bigint;
  tax bigint;
  doc_id uuid;
  doc_number text;
  violated text;
  first_number text;
  party uuid;
  earlier kernel.document;
  again text := doc ->> 'again';
begin
  if doc_type is null or doc_type !~ '^[a-z][a-z0-9_]{0,30}$' then
    perform kernel.invalid('a document needs a type');
  end if;
  begin
    effective := coalesce((doc ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
    unit := (doc ->> 'unit')::uuid;
    total := (doc ->> 'total_minor')::bigint;
    tax := (doc ->> 'tax_minor')::bigint;
  exception when others then
    perform kernel.invalid('a document has a time, a unit and whole amounts in minor units');
  end;
  if (total is null) <> (tax is null) or (total is not null and doc ->> 'currency' is null) then
    perform kernel.invalid('a document''s total, tax and currency come together');
  end if;
  if (doc ->> 'source' is null) <> (doc ->> 'outside_ref' is null) then
    perform kernel.invalid('a document''s source and outside reference come together');
  end if;
  -- a reference whose document was undone is not taken, and is not free either: an order reversed on purpose would come back
  -- with the next export. Who means it says so, and names the document it takes the place of. The gate holds the business's
  -- write lock, so nothing is reversed between this look and the row
  if again is not null and doc ->> 'source' is null then
    perform kernel.invalid('again goes with a source and its reference');
  end if;
  if doc ->> 'source' is not null then
    select x.* into earlier from kernel.document x
     where x.business_id = b and x.source = doc ->> 'source' and x.outside_ref = doc ->> 'outside_ref'
     order by (x.status not in ('reversed', 'voided')) desc, x.id desc limit 1;
    if again is not null and (earlier.id is null or not kernel.in_reach(earlier) or pg_catalog.upper(earlier.number) <> pg_catalog.upper(again)) then
      perform kernel.invalid(pg_catalog.format('again: %s is not the document of %s %s', again, doc ->> 'source', doc ->> 'outside_ref'));
    end if;
    if earlier.status in ('reversed', 'voided') and again is null then
      perform kernel.refuse('document.outside-ref-undone',
        pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('source', doc ->> 'source', 'outside_ref', doc ->> 'outside_ref',
          'document', case when kernel.in_reach(earlier) then earlier.number end)),
        case when kernel.in_reach(earlier)
             then pg_catalog.format('%s %s was recorded as %s, which is %s: to record it once more, say so (again %s)', doc ->> 'source',
                                    doc ->> 'outside_ref', earlier.number, earlier.status, earlier.number)
             else pg_catalog.format('%s %s was recorded and undone: who may see it can record it once more', doc ->> 'source',
                                    doc ->> 'outside_ref') end);
    end if;
  end if;
  -- a merged party leads to its survivor, as the kernel's lines do
  if doc ->> 'party' is not null then
    select coalesce(p.merged_into_id, p.id) into party from kernel.party p
     where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(doc ->> 'party');
    if party is null then
      perform kernel.invalid(pg_catalog.format('the party %s does not exist', doc ->> 'party'));
    end if;
  end if;
  if unit is null then
    select u.id into unit from foundation.org_unit u where u.business_id = b and u.parent_id is null;
  end if;
  select u.code, u.status into the_unit from foundation.org_unit u where u.business_id = b and u.id = unit for share;
  if not found then
    perform kernel.invalid('a document needs a unit');
  end if;
  if 'closed' = the_unit.status then
    perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', the_unit.code),
      pg_catalog.format('the unit %s is closed: it takes no new document', the_unit.code));
  end if;
  doc_number := kernel.next_number(doc_type);
  begin
    insert into kernel.document (business_id, doc_type, number, status, effective_at, created_event_id, org_unit_id,
                                 currency, total_minor, tax_minor, source, outside_ref, party_id)
    values (b, doc_type, doc_number, status, effective, ev, unit,
            doc ->> 'currency', total, tax, doc ->> 'source', doc ->> 'outside_ref', party)
    returning document.id into doc_id;
  exception when unique_violation then
    get stacked diagnostics violated = constraint_name;
    if violated is distinct from 'document_outside_ref' then
      raise;
    end if;
    -- the first to take the reference has committed: it is seen now. Its number is told to who may see it; that the
    -- reference is taken is told to all, as it is recorded once in the business
    select d.number into first_number from kernel.document d
     where d.business_id = b and d.source = doc ->> 'source' and d.outside_ref = doc ->> 'outside_ref'
       and d.status not in ('reversed', 'voided') and kernel.in_reach(d);
    if first_number is null then
      perform kernel.refuse('document.outside-ref-taken',
        pg_catalog.jsonb_build_object('source', doc ->> 'source', 'outside_ref', doc ->> 'outside_ref'),
        pg_catalog.format('%s %s is already recorded', doc ->> 'source', doc ->> 'outside_ref'));
    end if;
    perform kernel.refuse('document.outside-ref-taken',
      pg_catalog.jsonb_build_object('source', doc ->> 'source', 'outside_ref', doc ->> 'outside_ref', 'document', first_number),
      pg_catalog.format('%s %s is already recorded as %s', doc ->> 'source', doc ->> 'outside_ref', first_number));
  end;
  insert into kernel.document_status (business_id, document_id, seq, status, event_id)
  values (b, doc_id, 1, status, ev);
  return query select doc_id, doc_number;
end;
$$;

-- ---------------------------------------------------------------- a sale with shipping, and with the tax a platform states

-- 0065's, with a charge after the goods.
create or replace function kernel.sale_lines(kind text, lines jsonb, order_discount_text text, inclusive boolean, rounding text,
                                  day date)
returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  line jsonb;
  n integer := 0;
  k integer;
  i integer;
  j integer;
  q numeric(28, 4);
  price bigint;
  discount bigint;
  gross bigint;
  v record;
  t kernel.tax_code;
  skus text[] := '{}';
  qtys numeric[] := '{}';
  prices bigint[] := '{}';
  discounts bigint[] := '{}';
  nets bigint[] := '{}';
  codes text[] := '{}';
  rates numeric[] := '{}';
  shares bigint[];
  charge text;
  goods integer := 0;
  totals bigint[] := '{}';
  taxes bigint[] := '{}';
  group_idx integer[];
  group_totals bigint[];
  group_tax bigint;
  spread bigint[];
  order_discount bigint;
  net_sum bigint := 0;
  total bigint := 0;
  tax bigint := 0;
  taxed boolean := false;
  out_lines jsonb := '[]'::jsonb;
begin
  -- ------------------------------------------------------------ the lines: their values and their codes
  if pg_catalog.jsonb_typeof(lines) is distinct from 'array' or pg_catalog.jsonb_array_length(lines) = 0 then
    perform kernel.invalid(pg_catalog.format('a %s has at least one line', kind));
  end if;
  for line in select * from pg_catalog.jsonb_array_elements(lines) loop
    n := n + 1;
    select x.sku, x.status into v from kernel.item_variant x
     where x.business_id = b and pg_catalog.upper(x.sku) = pg_catalog.upper(line ->> 'sku');
    if line ->> 'charge' is not null then
      -- a charge is no goods: one of it, at its amount, after every line of goods
      if charge is not null then
        perform kernel.invalid(pg_catalog.format('a %s has one charge, its last line', kind));
      end if;
      charge := line ->> 'charge';
    elsif charge is not null then
      perform kernel.invalid(pg_catalog.format('line %s: goods come before the charge', n));
    elsif v.sku is null then
      perform kernel.invalid(pg_catalog.format('line %s: the sku %s does not exist', n, coalesce(line ->> 'sku', '(none)')));
    end if;
    if v.status = 'closed' then
      perform kernel.invalid(pg_catalog.format('line %s: the variant %s is closed', n, coalesce(v.sku, charge)));
    end if;
    begin
      q := (line ->> 'quantity')::numeric(28, 4);
    exception when others then
      q := null;
    end;
    if coalesce(q, 0) <= 0 then
      perform kernel.invalid(pg_catalog.format('line %s (%s): a quantity above zero, not %s (a return is a refund)', n,
                                               coalesce(v.sku, charge), coalesce(line ->> 'quantity', 'none')));
    end if;
    price := kernel.sale_minor(line ->> 'unit_price', pg_catalog.format('line %s (%s): unit_price', n, coalesce(v.sku, charge)));
    if price is null or price < 0 then
      perform kernel.invalid(pg_catalog.format('line %s (%s): a price at or above zero', n, coalesce(v.sku, charge)));
    end if;
    discount := coalesce(kernel.sale_minor(line ->> 'discount', pg_catalog.format('line %s (%s): discount', n, coalesce(v.sku, charge))), 0);
    gross := pg_catalog.round(q * price)::bigint;
    if discount < 0 or discount > gross then
      perform kernel.invalid(pg_catalog.format('line %s (%s): its discount %s is not between zero and its value %s', n,
                                               coalesce(v.sku, charge), kernel.sale_money(discount), kernel.sale_money(gross)));
    end if;
    -- the line's tax code: the business's, for sales (task 3 left this check to its first writer)
    select * into t from kernel.tax_code x where x.business_id = b and x.code = line ->> 'tax_code';
    if not found then
      perform kernel.refuse('sale.tax-code', pg_catalog.jsonb_build_object('tax_code', line ->> 'tax_code'),
        pg_catalog.format('line %s: %s is not a tax code of the business; its codes for sales are %s', n,
          coalesce(line ->> 'tax_code', '(none)'),
          (select coalesce(pg_catalog.string_agg(x.code, ', ' order by x.code), 'none') from kernel.tax_code x
            where x.business_id = b and x.applies_to in ('sale', 'both'))));
    end if;
    if t.applies_to = 'purchase' then
      perform kernel.refuse('sale.tax-code-side', pg_catalog.jsonb_build_object('tax_code', t.code),
        pg_catalog.format('line %s: %s is a tax code for purchases, not sales', n, t.code));
    end if;
    if charge is null then
      goods := n;
    end if;
    skus := pg_catalog.array_append(skus, v.sku);
    qtys := qtys || q::numeric;
    prices := prices || price;
    discounts := discounts || discount;
    nets := nets || (gross - discount);
    codes := codes || t.code;
    -- the rate on the document's own day; none for a code with no rate table (exempt, out of scope)
    rates := rates || case when t.rate_table is null then null else kernel.tax_rate_on(t.code, day) end;
    if charge is null then
      net_sum := net_sum + (gross - discount);
    end if;
  end loop;

  -- ------------------------------------------------------------ the order discount, spread by value
  order_discount := coalesce(kernel.sale_minor(order_discount_text, 'order_discount'), 0);
  if order_discount < 0 or order_discount > net_sum then
    perform kernel.invalid(pg_catalog.format('order_discount: %s is not between zero and the order''s value %s',
                                             kernel.sale_money(order_discount), kernel.sale_money(net_sum)));
  end if;
  -- over the goods: a discount on the order takes nothing off a charge
  shares := kernel.sale_spread(order_discount, nets[1:goods]);
  if charge is not null then
    shares[n] := 0;
  end if;
  for i in 1 .. n loop
    totals[i] := nets[i] - shares[i];
    total := total + totals[i];
    taxes[i] := 0;
    if rates[i] is not null and rates[i] > 0 then
      taxed := true;
    end if;
  end loop;

  -- ------------------------------------------------------------ tax, per line or per document, in the price or on it
  if taxed then
    if rounding is null then
      perform kernel.refuse('tax.rounding-unset', pg_catalog.jsonb_build_object('setting', 'tax.rounding'),
        'the setting tax.rounding is not set: tax is rounded per line or per document, as the country''s pack says');
    end if;
    if rounding = 'document' then
      -- per code: the tax of the sum of its lines' values, spread back over them by value
      for v in select distinct c as code from pg_catalog.unnest(codes) c loop
        group_idx := '{}';
        group_totals := '{}';
        for i in 1 .. n loop
          if codes[i] = v.code and rates[i] is not null and rates[i] > 0 then
            group_idx := group_idx || i;
            group_totals := group_totals || totals[i];
          end if;
        end loop;
        k := coalesce(pg_catalog.array_length(group_idx, 1), 0);
        if k > 0 then
          group_tax := 0;
          for j in 1 .. k loop
            group_tax := group_tax + group_totals[j];
          end loop;
          if inclusive then
            group_tax := pg_catalog.round(group_tax * rates[group_idx[1]] / (100 + rates[group_idx[1]]))::bigint;
          else
            group_tax := pg_catalog.round(group_tax * rates[group_idx[1]] / 100)::bigint;
          end if;
          spread := kernel.sale_spread(group_tax, group_totals);
          for j in 1 .. k loop
            taxes[group_idx[j]] := spread[j];
          end loop;
        end if;
      end loop;
    else
      for i in 1 .. n loop
        if rates[i] is not null and rates[i] > 0 then
          if inclusive then
            taxes[i] := pg_catalog.round(totals[i] * rates[i] / (100 + rates[i]))::bigint;
          else
            taxes[i] := pg_catalog.round(totals[i] * rates[i] / 100)::bigint;
          end if;
        end if;
      end loop;
    end if;
  end if;
  for i in 1 .. n loop
    tax := tax + taxes[i];
  end loop;
  -- before tax, a line's total is its value and its tax: the document's total always includes the tax
  if not inclusive then
    for i in 1 .. n loop
      totals[i] := totals[i] + taxes[i];
    end loop;
    total := total + tax;
  end if;
  for i in 1 .. n loop
    out_lines := out_lines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'sku', skus[i], 'quantity', qtys[i]::text, 'unit_price_minor', prices[i], 'total_minor', totals[i],
      'tax_code', codes[i], 'tax_rate', rates[i], 'tax_minor', taxes[i], 'discount_minor', discounts[i],
      'order_discount_minor', shares[i])
      || case when i > goods then pg_catalog.jsonb_build_object('description', charge) else '{}'::jsonb end);
  end loop;
  return pg_catalog.jsonb_build_object('lines', out_lines, 'total_minor', total, 'tax_minor', tax);
end;
$$;

-- 0066's, with shipping and tax_stated.
create or replace function kernel.record_sale(s jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  effective timestamptz;
  day date;
  today date;
  loc kernel.account;
  sales_acc kernel.account;
  customers kernel.account;
  tax_acc kernel.account;
  inv kernel.account;
  pay_acc kernel.account;
  worked jsonb;
  line jsonb;
  n integer := 0;
  i integer;
  skus text[] := '{}';
  qtys numeric[] := '{}';
  total bigint;
  tax bigint;
  pay jsonb;
  method text;
  amount bigint;
  paid bigint := 0;
  by_account jsonb := '{}'::jsonb;
  party_code text;
  status text;
  doc record;
  dlines jsonb;
  costed jsonb := '[]'::jsonb;
  qlines jsonb := '[]'::jsonb;
  mlines jsonb := '[]'::jsonb;
  written jsonb;
  locked jsonb;
  answer jsonb := '[]'::jsonb;
  payments_answer jsonb := '[]'::jsonb;
  pay_written bigint := 0;
  tax_written bigint := 0;
  acc_line jsonb;
  given_lines jsonb := s -> 'lines';
  shipping bigint;
  ship_acc kernel.account;
  ship_net bigint := 0;
  stated bigint;
  worked_tax bigint;
  weights bigint[] := '{}';
  taxed integer[] := '{}';
  shares bigint[];
  differs bigint;
begin
  -- the sale's moment: now, or an imported order's own time (task 9a), or a back-dated sale's (task 5c)
  begin
    effective := coalesce((s ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
  exception when others then
    perform kernel.invalid(pg_catalog.format('effective_at: %s is not a time', s ->> 'effective_at'));
  end;
  -- the rate is the sale's own day's; the settings (accounts, ways to pay, rounding) are the business's as recorded
  select (effective at time zone x.time_zone)::date, (pg_catalog.now() at time zone x.time_zone)::date into day, today
    from foundation.business x where x.id = b;
  loc := kernel.stock_location(s ->> 'location');

  -- ------------------------------------------------------------ the lines, their shares, tax and totals (21.2.2)
  -- prices include tax: a sale entered is a consumer's; only a quote accepted as a sale may say otherwise (22.2.1)
  -- its shipping is its last line: a charge, with its own tax code
  shipping := kernel.sale_minor(s ->> 'shipping', 'shipping');
  if shipping is null and s ->> 'shipping_tax_code' is not null then
    perform kernel.invalid('shipping_tax_code goes with shipping');
  end if;
  if shipping < 0 then
    perform kernel.invalid('shipping: an amount at or above zero');
  end if;
  if shipping > 0 and pg_catalog.jsonb_typeof(given_lines) = 'array' then
    given_lines := given_lines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'charge', 'shipping', 'quantity', '1', 'unit_price', s ->> 'shipping', 'tax_code', s ->> 'shipping_tax_code'));
  end if;
  worked := kernel.sale_lines('sale', given_lines, s ->> 'order_discount', kernel.sale_inclusive(s ->> 'prices_include_tax'),
                              kernel.sale_setting('tax.rounding', today), day);
  dlines := worked -> 'lines';
  total := (worked ->> 'total_minor')::bigint;
  tax := (worked ->> 'tax_minor')::bigint;
  -- the tax a platform states is what its customer was told: it is booked, spread over the taxed lines by value
  if s ->> 'tax_stated' is not null then
    if s ->> 'source' is null then
      perform kernel.refuse('sale.tax-stated-needs-source', '{}'::jsonb,
        'tax_stated is an order''s of a platform, with its source and outside_ref: at a counter the tax is worked out');
    end if;
    stated := kernel.sale_minor(s ->> 'tax_stated', 'tax_stated');
    for i in 1 .. pg_catalog.jsonb_array_length(dlines) loop
      if (dlines -> (i - 1) ->> 'tax_rate')::numeric > 0 then
        taxed := taxed || i;
        weights := weights || (dlines -> (i - 1) ->> 'total_minor')::bigint;
      end if;
    end loop;
    if stated < 0 or stated > coalesce((select pg_catalog.sum(w) from pg_catalog.unnest(weights) w), 0) then
      perform kernel.refuse('sale.tax-stated', pg_catalog.jsonb_build_object('tax_stated_minor', stated, 'worked_out_minor', tax),
        case when taxed = '{}' then pg_catalog.format('the order states %s of tax, and none of its lines is taxed: look at their tax codes',
                                                      kernel.sale_money(stated))
             else pg_catalog.format('tax_stated: %s is not between zero and what the taxed lines cost', kernel.sale_money(stated)) end);
    end if;
    worked_tax := tax;
    shares := kernel.sale_spread(stated, weights);
    for i in 1 .. coalesce(pg_catalog.array_length(taxed, 1), 0) loop
      dlines := pg_catalog.jsonb_set(dlines, array[(taxed[i] - 1)::text, 'tax_minor'], pg_catalog.to_jsonb(shares[i]));
    end loop;
    tax := stated;
    if stated <> worked_tax then
      differs := stated - worked_tax;
    end if;
  end if;
  for line in select * from pg_catalog.jsonb_array_elements(dlines) loop
    if line ->> 'sku' is null then
      ship_net := (line ->> 'total_minor')::bigint - (line ->> 'tax_minor')::bigint;
      continue;
    end if;
    n := n + 1;
    skus := skus || (line ->> 'sku');
    qtys := qtys || (line ->> 'quantity')::numeric;
  end loop;
  if total = 0 then
    perform kernel.refuse('sale.zero', pg_catalog.jsonb_build_object('total_minor', 0),
      'a sale of 0.00 is not a sale: goods given away are a stock adjustment');
  end if;

  -- ------------------------------------------------------------ the payments, by method's account
  if pg_catalog.jsonb_typeof(s -> 'payments') is distinct from 'array' or pg_catalog.jsonb_array_length(s -> 'payments') = 0 then
    perform kernel.invalid('a sale is paid at once: give its payments');
  end if;
  for pay in select * from pg_catalog.jsonb_array_elements(s -> 'payments') loop
    method := pay ->> 'method';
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
    amount := kernel.sale_minor(pay ->> 'amount', pg_catalog.format('payment %s: amount', method));
    if amount is null or amount <= 0 then
      perform kernel.invalid(pg_catalog.format('payment %s: an amount above zero', method));
    end if;
    -- two payments to one account are one line
    by_account := by_account || pg_catalog.jsonb_build_object(pay_acc.code, pg_catalog.jsonb_build_object(
      'amount', coalesce((by_account -> pay_acc.code ->> 'amount')::bigint, 0) + amount, 'currency', pay_acc.currency));
    paid := paid + amount;
  end loop;
  if paid <> total then
    perform kernel.refuse('sale.payments',
      pg_catalog.jsonb_build_object('total_minor', total, 'payments_minor', paid, 'difference_minor', paid - total),
      pg_catalog.format('the sale''s total is %s; its payments add up to %s: %s %s (what was paid is what was kept)',
        kernel.sale_money(total), kernel.sale_money(paid), kernel.sale_money(pg_catalog.abs(paid - total)),
        case when paid < total then 'short' else 'over' end));
  end if;

  -- ------------------------------------------------------------ the accounts, from the settings
  sales_acc := kernel.sale_account('sales.sales_account', today);
  customers := kernel.sale_account('sales.customers_boundary', today);
  if tax > 0 then
    tax_acc := kernel.sale_account('tax.output_account', today);
  end if;
  if ship_net <> 0 then
    ship_acc := kernel.sale_account('sales.shipping_account', today);
  end if;
  inv := kernel.sale_inventory(today);
  if s ->> 'party' is not null then
    select q2.code into party_code from kernel.party p join kernel.party q2
        on q2.business_id = p.business_id and q2.id = coalesce(p.merged_into_id, p.id)
     where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(s ->> 'party');
    if party_code is null then
      perform kernel.invalid(pg_catalog.format('the party %s does not exist', s ->> 'party'));
    end if;
  end if;
  select x.first_status into status from kernel.numbering x where x.business_id = b and x.doc_type = 'sale';

  -- ------------------------------------------------------------ 1. the valuations of the variants sold
  locked := kernel.lock_valuations(pg_catalog.to_jsonb(skus));
  -- 2. the number, in the numbering's first status, in the location's unit
  select * into doc from kernel.make_document(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'doc_type', 'sale', 'status', coalesce(status, 'posted'), 'unit', loc.org_unit_id, 'party', s ->> 'party',
    'effective_at', effective, 'total_minor', total, 'tax_minor', tax, 'currency', sales_acc.currency,
    'source', s ->> 'source', 'outside_ref', s ->> 'outside_ref', 'again', s ->> 'again')));
  for i in 1 .. n loop
    qlines := qlines || pg_catalog.jsonb_build_array(
      pg_catalog.jsonb_build_object('account', loc.code, 'sku', skus[i], 'quantity', (-qtys[i])::text),
      pg_catalog.jsonb_build_object('account', customers.code, 'sku', skus[i], 'quantity', qtys[i]::text));
  end loop;
  -- 3. the quantity entry: the location's back-order flag decides (account.no-negative)
  perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'lines', qlines, 'document_id', doc.id,
                                                           'effective_at', effective), null);
  -- 4. the money entry: the payments, sales, output tax, and each line's goods at cost
  for acc_line in select pg_catalog.jsonb_build_object('account', e.key, 'amount', e.value -> 'amount',
                                                      'currency', e.value -> 'currency')
             from pg_catalog.jsonb_each(by_account) e order by e.key loop
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', acc_line ->> 'account', 'amount_minor', (acc_line ->> 'amount')::bigint,
      'currency', acc_line ->> 'currency'));
    payments_answer := payments_answer || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', acc_line ->> 'account', 'amount_minor', (acc_line ->> 'amount')::bigint));
    pay_written := pay_written + (acc_line ->> 'amount')::bigint;
  end loop;
  if total - tax - ship_net <> 0 then
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', sales_acc.code, 'amount_minor', -(total - tax - ship_net), 'currency', sales_acc.currency));
  end if;
  if ship_net <> 0 then
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', ship_acc.code, 'amount_minor', -ship_net, 'currency', ship_acc.currency));
  end if;
  if tax > 0 then
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', tax_acc.code, 'amount_minor', -tax, 'currency', tax_acc.currency));
    tax_written := tax;
  end if;
  for i in 1 .. n loop
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', inv.code, 'currency', inv.currency,
      'values', pg_catalog.jsonb_build_object('sku', skus[i], 'quantity', (-qtys[i])::text)));
  end loop;
  written := kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'money', 'lines', mlines, 'document_id', doc.id,
                                                              'effective_at', effective), null);
  -- 5. the lines, each with the cost its goods left at (the valued lines, in line order)
  for i in 1 .. n loop
    costed := costed || pg_catalog.jsonb_build_array((dlines -> (i - 1)) || pg_catalog.jsonb_build_object(
      'cost_minor', -((written -> 'valued' -> (i - 1) ->> 'amount_minor')::bigint)));
  end loop;
  -- a charge is after the goods, and has no cost
  if dlines -> n is not null then
    costed := costed || pg_catalog.jsonb_build_array(dlines -> n);
  end if;
  perform kernel.write_document_lines(doc.id, costed);
  -- 6. the money entry is the lines'
  perform kernel.sale_lines_agree(costed, pay_written, tax_written);
  for i in 1 .. pg_catalog.jsonb_array_length(costed) loop
    answer := answer || pg_catalog.jsonb_build_array((costed -> (i - 1)) - 'unit_price_minor');
  end loop;
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'document', doc.number, 'document_id', doc.id, 'status', coalesce(status, 'posted'), 'total_minor', total,
    'tax_minor', tax, 'tax_differs_minor', differs, 'party', party_code, 'lines', answer, 'payments', payments_answer,
    'valuations_locked', pg_catalog.jsonb_array_length(locked)));
end;
$$;

-- ---------------------------------------------------------------- a charge given back

-- 0066's: a line may be a charge, given back whole.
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
    'effective_at', effective, 'total_minor', total, 'tax_minor', tax, 'currency', sales_acc.currency)));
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

-- ---------------------------------------------------------------- a payout and a delivery recorded once more

-- 0067's: the payout that stands takes the reference.
create or replace function kernel.record_payout(p jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  zone text;
  today date;
  paid_on date;
  effective timestamptz;
  source text := p ->> 'source';
  doc_source text;
  reference text := p ->> 'reference';
  taken record;
  clearing kernel.account;
  bank kernel.account;
  fees kernel.account;
  input_acc kernel.account;
  t jsonb;
  n integer := 0;
  amount bigint;
  fee bigint;
  given_net bigint;
  row_net bigint;
  rows jsonb := '[]';
  gross bigint := 0;
  fee_sum bigint := 0;
  rows_net bigint := 0;
  net bigint;
  code text;
  code_from date;
  tc kernel.tax_code;
  rate numeric;
  fee_tax bigint := 0;
  claimed bigint := 0;
  status text;
  doc record;
  lines jsonb := '[]';
  clearing_after bigint;
begin
  select x.time_zone, (pg_catalog.now() at time zone x.time_zone)::date into zone, today
    from foundation.business x where x.id = b;
  if reference is null or pg_catalog.length(reference) not between 1 and 200 then
    perform kernel.invalid('reference: the platform''s payout id is required, at most 200 characters');
  end if;
  begin
    paid_on := (p ->> 'paid_on')::date;
  exception when others then
    perform kernel.invalid(pg_catalog.format('paid_on: %s is not a day', p ->> 'paid_on'));
  end;
  if paid_on is null then
    perform kernel.invalid('paid_on: the day the payout was paid is required');
  end if;
  -- a paid_on in the future is the module's to refuse
  -- the entry takes effect at the start of paid_on in the business's zone
  effective := paid_on::timestamp at time zone zone;
  -- the reference is kept under the source "payouts", or "<source>-payouts": never under an order's source
  if source is not null and source !~ '^[a-z][a-z0-9_-]{0,22}$' then
    perform kernel.invalid(pg_catalog.format(
      'source: %s is not a source of payouts (at most 23 characters: a small letter, then letters, digits, - or _)',
      source));
  end if;
  doc_source := case when source is null then 'payouts' else source || '-payouts' end;
  -- the accounts, as of the day it is recorded
  clearing := kernel.sale_account('sales.payout_clearing_account', today);
  bank := kernel.sale_account('sales.payout_account', today);
  fees := kernel.sale_account('sales.fee_account', today);
  if p ->> 'currency' is not null and p ->> 'currency' is distinct from clearing.currency then
    perform kernel.invalid(pg_catalog.format('currency: %s is not the business''s currency, %s', p ->> 'currency',
                                             clearing.currency));
  end if;
  -- 1. each row: its net, given, is its amount less its fee
  if pg_catalog.jsonb_typeof(p -> 'transactions') is distinct from 'array'
     or pg_catalog.jsonb_array_length(p -> 'transactions') = 0 then
    perform kernel.invalid('transactions: a payout has at least one row');
  end if;
  for t in select * from pg_catalog.jsonb_array_elements(p -> 'transactions') loop
    n := n + 1;
    if coalesce(t ->> 'kind', '') not in ('charge', 'refund', 'adjustment') then
      perform kernel.invalid(pg_catalog.format('row %s: kind is charge, refund or adjustment, not %s', n,
                                               coalesce(t ->> 'kind', '(none)')));
    end if;
    amount := kernel.sale_minor(t ->> 'amount', pg_catalog.format('row %s: amount', n));
    fee := kernel.sale_minor(t ->> 'fee', pg_catalog.format('row %s: fee', n));
    given_net := kernel.sale_minor(t ->> 'net', pg_catalog.format('row %s: net', n));
    if amount is null or fee is null then
      perform kernel.invalid(pg_catalog.format('row %s: amount and fee are required', n));
    end if;
    row_net := amount - fee;
    if given_net is not null and given_net <> row_net then
      perform kernel.refuse('payout.line-differs',
        pg_catalog.jsonb_build_object('row', n, 'net_minor', given_net, 'worked_out_minor', row_net),
        pg_catalog.format('row %s: its net %s is not its amount %s less its fee %s, %s', n,
                          kernel.sale_money(given_net), kernel.sale_money(amount), kernel.sale_money(fee),
                          kernel.sale_money(row_net)));
    end if;
    rows := rows || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'line', n, 'kind', t ->> 'kind', 'order', t ->> 'order', 'amount_minor', amount, 'fee_minor', fee,
      'net_minor', row_net));
    gross := gross + amount;
    fee_sum := fee_sum + fee;
    rows_net := rows_net + row_net;
  end loop;
  -- 2. the payout's net is what reached the bank: the rows' together (SAL-012)
  net := kernel.sale_minor(p ->> 'net', 'net');
  if net is null then
    perform kernel.invalid('net: what reached the bank is required');
  end if;
  if net <> rows_net then
    perform kernel.refuse('payout.net-differs',
      pg_catalog.jsonb_build_object('net_minor', net, 'rows_net_minor', rows_net, 'difference_minor', net - rows_net),
      pg_catalog.format('the payout''s net %s is not its rows'' net %s: they differ by %s', kernel.sale_money(net),
                        kernel.sale_money(rows_net), kernel.sale_money(pg_catalog.abs(net - rows_net))));
  end if;
  if gross = 0 and fee_sum = 0 and net = 0 then
    perform kernel.invalid('a payout of 0.00 with no fee moves nothing');
  end if;
  -- 3. the reference once per source, under the business's write lock, before the counter
  select d.number, d.status into taken from kernel.document d
   where d.business_id = b and d.source = doc_source and d.outside_ref = reference
     and d.status not in ('reversed', 'voided');
  if found then
    perform kernel.refuse('payout.duplicate',
      pg_catalog.jsonb_build_object('reference', reference, 'source', doc_source, 'document', taken.number,
                                    'status', taken.status),
      pg_catalog.format('payout %s is already recorded as %s (%s)', reference, taken.number, taken.status));
  end if;
  -- 4. the fee's code and rate on paid_on, and its GST: one rounding per payout, half away from zero
  code := kernel.sale_setting('sales.fee_tax_code', paid_on);
  if code is null then
    select pg_catalog.min(v.valid_from) into code_from from control.setting_value v
     where v.business_id = b and v.code = 'sales.fee_tax_code' and v.valid_from > paid_on;
  else
    select * into tc from kernel.tax_code x where x.business_id = b and x.code = code;
    if not found then
      perform kernel.invalid(pg_catalog.format('sales.fee_tax_code: there is no tax code %s', code));
    end if;
    if tc.applies_to not in ('purchase', 'both') then
      perform kernel.invalid(pg_catalog.format('sales.fee_tax_code: %s is a tax code for sales, not purchases', code));
    end if;
    rate := kernel.tax_rate_on(code, paid_on);
    fee_tax := pg_catalog.round(fee_sum * rate / (100 + rate))::bigint;
    if tc.claimable then
      claimed := fee_tax;
      input_acc := kernel.sale_account('tax.input_account', today);
    end if;
  end if;
  -- 5. the counter: the PO- in the root unit, its one line the fee; the money entry dated paid_on, no line of 0.00
  select x.first_status into status from kernel.numbering x where x.business_id = b and x.doc_type = 'payout';
  select * into doc from kernel.make_document(pg_catalog.jsonb_build_object(
    'doc_type', 'payout', 'status', coalesce(status, 'posted'), 'effective_at', effective,
    'total_minor', fee_sum, 'tax_minor', fee_tax, 'currency', clearing.currency,
    'source', doc_source, 'outside_ref', reference, 'again', p ->> 'again'));
  perform kernel.write_document_lines(doc.id, pg_catalog.jsonb_build_array(pg_catalog.jsonb_strip_nulls(
    pg_catalog.jsonb_build_object('description', 'platform fees', 'quantity', '1', 'total_minor', fee_sum,
                                  'tax_code', code, 'tax_rate', rate::text, 'tax_minor', fee_tax))));
  if gross <> 0 then
    lines := lines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', clearing.code, 'amount_minor', -gross, 'currency', clearing.currency));
  end if;
  if net <> 0 then
    lines := lines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', bank.code, 'amount_minor', net, 'currency', bank.currency));
  end if;
  if fee_sum - claimed <> 0 then
    lines := lines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', fees.code, 'amount_minor', fee_sum - claimed, 'currency', fees.currency));
  end if;
  if claimed <> 0 then
    lines := lines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', input_acc.code, 'amount_minor', claimed, 'currency', input_acc.currency));
  end if;
  perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'money', 'document_id', doc.id, 'lines', lines,
                                                           'effective_at', effective), null);
  select coalesce(pg_catalog.sum(x.amount_posted_minor), 0)::bigint into clearing_after
    from kernel.balance x where x.business_id = b and x.account_id = clearing.id;
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'document', doc.number, 'document_id', doc.id, 'status', coalesce(status, 'posted'),
    'gross_minor', gross, 'fee_minor', fee_sum, 'fee_tax_minor', fee_tax, 'net_minor', net,
    'clearing_after_minor', clearing_after, 'fee_tax_code_from', code_from::text,
    'rows', rows, 'source', doc_source)) || pg_catalog.jsonb_build_object('fee_tax_code', code);
end;
$$;

-- 0063's, with again.
create or replace function kernel.record_stock(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  kind text := m ->> 'kind';
  acc jsonb := coalesce(m -> 'accounts', '{}'::jsonb);
  loc kernel.account;
  dest kernel.account;
  inv kernel.account;
  of_doc kernel.document;
  count_doc kernel.document;
  supplier_id uuid;
  supplier_code text;
  line jsonb;
  skus jsonb := '[]'::jsonb;
  locked jsonb;
  locked_n integer := 0;
  q numeric(28, 4);
  cost bigint;
  amount bigint;
  total bigint := 0;
  doc record;
  qlines jsonb := '[]'::jsonb;
  mlines jsonb := '[]'::jsonb;
  written jsonb;
  answer jsonb := '[]'::jsonb;
  have numeric(28, 4);
  average bigint;
  last_cost bigint;
  status text;
  v record;
begin
  if kind is null or kind not in ('receipt', 'move', 'arrival', 'adjustment', 'count_open', 'count_close') then
    perform kernel.invalid('a stock document is a receipt, a move, an arrival, an adjustment, or a count opened or closed');
  end if;

  -- ---------------------------------------------------------------- a count opened or closed: no entry
  if kind = 'count_open' then
    loc := kernel.stock_location(m ->> 'location');
    select * into doc from kernel.make_document(pg_catalog.jsonb_build_object(
      'doc_type', 'stock_count', 'status', 'open', 'unit', loc.org_unit_id));
    return pg_catalog.jsonb_build_object('document', doc.number, 'document_id', doc.id, 'status', 'open',
                                         'valuations_locked', 0);
  end if;
  if kind = 'count_close' then
    count_doc := kernel.stock_document('stock_count', m ->> 'count');
    perform kernel.stock_status_is(count_doc, 'open');
    perform kernel.move_document(count_doc.id, m ->> 'status', true);
    return pg_catalog.jsonb_build_object('document', count_doc.number, 'status', m ->> 'status', 'valuations_locked', 0);
  end if;

  if pg_catalog.jsonb_typeof(m -> 'lines') is distinct from 'array' or pg_catalog.jsonb_array_length(m -> 'lines') = 0 then
    perform kernel.invalid('a stock document has at least one line');
  end if;
  -- every line's SKU and quantity, before anything is locked
  for line in select * from pg_catalog.jsonb_array_elements(m -> 'lines') loop
    if not exists (select 1 from kernel.item_variant x
                    where x.business_id = b and pg_catalog.upper(x.sku) = pg_catalog.upper(line ->> 'sku')) then
      perform kernel.invalid(pg_catalog.format('the sku %s does not exist', coalesce(line ->> 'sku', '(none)')));
    end if;
    begin
      q := (line ->> 'quantity')::numeric(28, 4);
    exception when others then
      perform kernel.invalid(pg_catalog.format('%s: %s is not a quantity', line ->> 'sku', line ->> 'quantity'));
    end;
    if q is null or q = 0 or (kind <> 'adjustment' and q < 0) then
      perform kernel.invalid(pg_catalog.format('%s: a quantity above zero', line ->> 'sku'));
    end if;
    skus := skus || pg_catalog.jsonb_build_array(line ->> 'sku');
  end loop;

  -- ---------------------------------------------------------------- moves, sendings and arrivals: no valuation
  if kind in ('move', 'arrival') then
    -- a move never crosses the boundary: no valuation is locked (STK-012)
    if kind = 'arrival' then
      of_doc := kernel.stock_document('stock_move', m ->> 'of');
      perform kernel.stock_status_is(of_doc, 'in_transit');
      loc := kernel.stock_location(acc ->> 'transit');
      dest := kernel.stock_location(m ->> 'to');
      status := 'posted';
    else
      loc := kernel.stock_location(m ->> 'from');
      dest := kernel.stock_location(m ->> 'to');
      if loc.id = dest.id then
        perform kernel.refuse('stock.same-location', pg_catalog.jsonb_build_object('location', loc.code),
          pg_catalog.format('%s is both where the stock leaves and where it goes', loc.code));
      end if;
      status := case when coalesce((m ->> 'transfer')::boolean, false) then 'in_transit' else 'posted' end;
    end if;
    select * into doc from kernel.make_document(pg_catalog.jsonb_build_object(
      'doc_type', 'stock_move', 'status', status,
      'unit', case when kind = 'arrival' then dest.org_unit_id else loc.org_unit_id end));
    for line in select * from pg_catalog.jsonb_array_elements(m -> 'lines') loop
      qlines := qlines || pg_catalog.jsonb_build_array(
        pg_catalog.jsonb_build_object('account', loc.code, 'sku', line ->> 'sku', 'quantity', (-(line ->> 'quantity')::numeric)::text),
        pg_catalog.jsonb_build_object('account', dest.code, 'sku', line ->> 'sku', 'quantity', line ->> 'quantity'));
    end loop;
    perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'lines', qlines, 'document_id', doc.id), null);
    if kind = 'arrival' then
      perform kernel.link_documents(doc.id, of_doc.id, 'arrival_of');
      if coalesce((m ->> 'close_of')::boolean, false) then
        perform kernel.move_document(of_doc.id, 'arrived', true);
      end if;
    end if;
    return pg_catalog.jsonb_build_object('document', doc.number, 'document_id', doc.id, 'status', status,
      'transfer_status', case when kind = 'arrival' then
        (select x.status from kernel.document x where x.business_id = b and x.id = of_doc.id) end,
      'valuations_locked', locked_n);
  end if;

  -- ---------------------------------------------------------------- receipts and adjustments: valued
  inv := kernel.stock_location_money(acc ->> 'inventory');
  loc := kernel.stock_location(m ->> 'location');
  if kind = 'receipt' then
    -- a merged party leads to its survivor, as the kernel's lines do
    select coalesce(p.merged_into_id, p.id) into supplier_id from kernel.party p
     where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(m ->> 'supplier');
    if not found then
      perform kernel.invalid(pg_catalog.format('the party %s does not exist', coalesce(m ->> 'supplier', '(none)')));
    end if;
    select p.code into supplier_code from kernel.party p where p.business_id = b and p.id = supplier_id;
    for line in select * from pg_catalog.jsonb_array_elements(m -> 'lines') loop
      begin
        cost := (line ->> 'unit_cost_minor')::bigint;
      exception when others then
        cost := null;
      end;
      -- zero is refused too: units with no money line would leave the valuation behind, and the average drift
      if cost is null or cost <= 0 then
        perform kernel.refuse('stock.unit-cost', pg_catalog.jsonb_build_object('sku', line ->> 'sku'),
          pg_catalog.format('%s: a receipt gives each line''s unit cost, above zero; goods that came free with a '
                            'purchase: spread the purchase''s cost over all the units received', line ->> 'sku'));
      end if;
    end loop;
  else
    if coalesce(m ->> 'reason', '') not in ('damaged', 'lost', 'found', 'counted') then
      perform kernel.invalid('an adjustment''s reason is damaged, lost, found or counted');
    end if;
    -- units you don't have can't be lost: stock.adjust never takes a location below zero; a count's post may
    if not coalesce((m ->> 'may_go_below')::boolean, false) then
      for v in select l ->> 'sku' as sku, pg_catalog.sum((l ->> 'quantity')::numeric) as q
                 from pg_catalog.jsonb_array_elements(m -> 'lines') l group by l ->> 'sku' loop
        if v.q < 0 then
          select coalesce(pg_catalog.sum(k.quantity_posted), 0) into have from kernel.balance k
            join kernel.item_variant x on x.business_id = k.business_id and x.id = k.variant_id
           where k.business_id = b and k.account_id = loc.id and pg_catalog.upper(x.sku) = pg_catalog.upper(v.sku);
          if have + v.q < 0 then
            perform kernel.refuse('stock.beyond-on-hand',
              pg_catalog.jsonb_build_object('location', loc.code, 'sku', v.sku, 'on_hand', have::text, 'asked', (-v.q)::text),
              pg_catalog.format('%s holds %s of %s: %s cannot be written off', loc.code, have, v.sku, -v.q));
          end if;
        end if;
      end loop;
    end if;
  end if;

  -- 1. the valuations, by variant id
  locked := kernel.lock_valuations(skus);
  locked_n := pg_catalog.jsonb_array_length(locked);
  -- 2. the number
  select * into doc from kernel.make_document(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'doc_type', case when kind = 'receipt' then 'stock_receipt' else 'stock_adjustment' end, 'status', 'posted',
    'unit', loc.org_unit_id,
    -- a supplier's delivery note, once per supplier (document.outside-ref-taken)
    'source', case when kind = 'receipt' and m ->> 'delivery_ref' is not null then 'supplier' end,
    'outside_ref', case when kind = 'receipt' and m ->> 'delivery_ref' is not null
                        then supplier_code || '/' || (m ->> 'delivery_ref') end,
    'again', case when kind = 'receipt' then m ->> 'again' end)));
  -- 3. the quantity entry; 4. the money entry
  for line in select * from pg_catalog.jsonb_array_elements(m -> 'lines') loop
    q := (line ->> 'quantity')::numeric(28, 4);
    if kind = 'receipt' then
      amount := pg_catalog.round(q * (line ->> 'unit_cost_minor')::bigint)::bigint;
      qlines := qlines || pg_catalog.jsonb_build_array(
        pg_catalog.jsonb_build_object('account', acc ->> 'supplier_boundary', 'sku', line ->> 'sku',
                                      'quantity', (-q)::text, 'party', supplier_code),
        pg_catalog.jsonb_build_object('account', loc.code, 'sku', line ->> 'sku', 'quantity', q::text));
      mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
        'account', inv.code, 'amount_minor', amount, 'currency', inv.currency,
        'values', pg_catalog.jsonb_build_object('sku', line ->> 'sku', 'quantity', q::text)));
      total := total + amount;
    else
      qlines := qlines || pg_catalog.jsonb_build_array(
        pg_catalog.jsonb_build_object('account', loc.code, 'sku', line ->> 'sku', 'quantity', q::text),
        pg_catalog.jsonb_build_object('account', acc ->> 'adjust_boundary', 'sku', line ->> 'sku', 'quantity', (-q)::text));
      if q < 0 then
        -- out: at cost, its cost to stock losses
        mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
          'account', inv.code, 'currency', inv.currency,
          'values', pg_catalog.jsonb_build_object('sku', line ->> 'sku', 'quantity', q::text,
                                                  'cost_account', acc ->> 'losses')));
      else
        -- found: the average of the moment; at nothing on hand or below, the last receipt's cost; the restock way
        select (x ->> 'average_minor')::bigint into average
          from pg_catalog.jsonb_array_elements(locked) x where pg_catalog.upper(x ->> 'sku') = pg_catalog.upper(line ->> 'sku');
        select k.last_receipt_cost_minor into last_cost from kernel.valuation k
          join kernel.item_variant x on x.business_id = k.business_id and x.id = k.variant_id
         where k.business_id = b and pg_catalog.upper(x.sku) = pg_catalog.upper(line ->> 'sku');
        cost := coalesce(average, last_cost);
        if cost is null then
          perform kernel.invalid(pg_catalog.format('%s has no cost yet: none was ever received', line ->> 'sku'));
        end if;
        amount := pg_catalog.round(q * cost)::bigint;
        mlines := mlines || pg_catalog.jsonb_build_array(
          pg_catalog.jsonb_build_object('account', inv.code, 'amount_minor', amount, 'currency', inv.currency,
            'values', pg_catalog.jsonb_build_object('sku', line ->> 'sku', 'quantity', q::text, 'restock', true,
                                                    'cost_account', acc ->> 'losses')),
          pg_catalog.jsonb_build_object('account', acc ->> 'losses', 'amount_minor', -amount, 'currency', inv.currency));
      end if;
    end if;
  end loop;
  if kind = 'receipt' and total <> 0 then
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', acc ->> 'received', 'amount_minor', -total, 'currency', inv.currency, 'party', supplier_code));
  end if;
  perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'lines', qlines, 'document_id', doc.id), null);
  written := kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'money', 'lines', mlines, 'document_id', doc.id), null);
  -- 5. links and status moves
  if kind = 'adjustment' and m ->> 'count' is not null then
    -- the module checked the count open under its row's lock (step 0); the move to posted refuses any other status
    count_doc := kernel.stock_document('stock_count', m ->> 'count');
    perform kernel.link_documents(doc.id, count_doc.id, 'counted_by');
    perform kernel.move_document(count_doc.id, 'posted', true);
  end if;
  if kind = 'adjustment' and m ->> 'of' is not null then
    of_doc := kernel.stock_document('stock_move', m ->> 'of');
    perform kernel.stock_status_is(of_doc, 'in_transit');
    perform kernel.link_documents(doc.id, of_doc.id, 'loss_of');
    if coalesce((m ->> 'close_of')::boolean, false) then
      perform kernel.move_document(of_doc.id, 'arrived', true);
    end if;
  end if;
  -- per line: the value it moved, and the average after
  for line in select * from pg_catalog.jsonb_array_elements(m -> 'lines') loop
    select k.on_hand, k.amount into have, amount from pg_temp.valuation_book k
     where pg_catalog.upper(k.sku) = pg_catalog.upper(line ->> 'sku');
    answer := answer || pg_catalog.jsonb_build_array(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
      'sku', line ->> 'sku', 'quantity', ((line ->> 'quantity')::numeric(28, 4))::text,
      'unit_cost_minor', (line ->> 'unit_cost_minor')::bigint,
      'value_minor', (select pg_catalog.abs(pg_catalog.sum((x ->> 'amount_minor')::bigint))
                        from pg_catalog.jsonb_array_elements(written -> 'valued') x
                       where pg_catalog.upper(x ->> 'sku') = pg_catalog.upper(line ->> 'sku')),
      'average_minor', case when have > 0 then pg_catalog.round(amount::numeric / have)::bigint end)));
  end loop;
  return pg_catalog.jsonb_build_object('document', doc.number, 'document_id', doc.id, 'lines', answer,
                                       'valuations_locked', locked_n);
end;
$$;

-- ---------------------------------------------------------------- the groups of an import

-- The groups of a page: those whose first row is in it, each with every row of the file that has its name. The key of a
-- group is its first row's; the keys of the page are given, in order, by the gate. A row without a name is a group of its
-- own, which the gate refuses.
-- r: {batch, after, limit, group_column | group_fixed, item_column | item_fixed, keys}. A column is numbered from 1. Each group:
-- {row, name, rows: [{row, cells, key, item}], done, event, undone, held}; undone is the document its event made, when that was
-- reversed since; key and item are what a row keeps when its cells go: its group's name and its record's word.
create function control.import_groups(r jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := r ->> 'batch';
  after integer := (r ->> 'after')::integer;
  lim integer := (r ->> 'limit')::integer;
  group_column integer := (r ->> 'group_column')::integer;
  group_fixed text := r ->> 'group_fixed';
  item_column integer := (r ->> 'item_column')::integer;
  item_fixed text := r ->> 'item_fixed';
  keys jsonb := coalesce(r -> 'keys', '[]'::jsonb);
  page jsonb;
begin
  if not exists (select 1 from control.import_batch i where i.business_id = b and i.code = code) then
    perform kernel.invalid(pg_catalog.format('there is no import batch %s', coalesce(code, '(none)')));
  end if;
  with every as (
    -- a row whose cells are gone (0080) says itself which group it was of, and which record it was
    select x.row_no, x.cells, x.event_id,
           case when x.cells is null then x.key
                else nullif(pg_catalog.btrim(coalesce(case when group_column is null then group_fixed
                                                           else x.cells ->> (group_column - 1) end, '')), '') end as name,
           case when x.cells is null then x.item
                else nullif(pg_catalog.btrim(coalesce(case when item_column is null then item_fixed
                                                           else x.cells ->> (item_column - 1) end, '')), '') end as item
      from control.import_row x
     where x.business_id = b and x.batch_code = code
  ), firsts as (
    select e.*, case when e.name is null then e.row_no
                     else pg_catalog.min(e.row_no) over (partition by pg_catalog.upper(e.name)) end as first_row
      from every e
  ), made as (
    select f.first_row, pg_catalog.min(f.name) filter (where f.row_no = f.first_row) as name,
           pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('row', f.row_no, 'cells', f.cells, 'key', f.name, 'item', f.item)
                                order by f.row_no) as rows,
           -- one event for the group: any of its rows has it
           (pg_catalog.array_agg(f.event_id) filter (where f.event_id is not null))[1] as event_id
      from firsts f
     where f.first_row > after and f.first_row <= after + lim
     group by f.first_row
  ), known as (
    select m.*, coalesce(m.event_id, case when k.command <> 'approval.request' then k.id end,
                         case when p.status = 'committed' then p.decided_event_id end) as event,
           case when p.status = 'pending' then p.number end as held
      from made m
      left join lateral (select ev.id, ev.command from kernel.event ev
                          where ev.business_id = b and ev.idempotency_key = keys ->> (m.first_row - after - 1)) k on true
      left join lateral (select q.number, q.status, q.decided_event_id from control.pending_command q
                          where q.business_id = b and q.request_event_id = k.id and k.command = 'approval.request') p on true
  )
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'row', n.first_row, 'name', n.name, 'rows', n.rows, 'done', n.event is not null, 'event', n.event, 'held', n.held,
           'undone', (select pg_catalog.min(d.number) from kernel.document d
                       where d.business_id = b and d.created_event_id = n.event and d.source is not null
                         and d.status in ('reversed', 'voided') and kernel.in_reach(d)))
         order by n.first_row), '[]'::jsonb)
    into page from known n;
  return page;
end;
$$;
revoke all on function control.import_groups(jsonb) from public;
grant execute on function control.import_groups(jsonb) to ledger_app;
