-- M8, task 5b: invoices, payments and quotes in the kernel (design m8-shop-track.md, section 22; decisions 0015 and
-- 0018).
--
-- - kernel.sale_lines(kind, lines, order discount, inclusive, rounding, day): section 21.2.2's arithmetic, taken out of
--   kernel.record_sale so every document of a sale's kind works it out one way, with prices before tax added (22.2.2):
--   the tax on a line's value, the line's total its value and its tax. record_sale keeps its behaviour exactly.
-- - kernel.record_invoice(i): a sale on credit. As a sale, but the money entry's debit is one line on the receivable
--   for the total, under the party (required; a redacted one is refused, invoice.party-redacted).
-- - kernel.record_payment(p): one payment of one invoice by one method; the invoice's row locked and what is owed read
--   under it before the payment's counter (22.2.4); more than is owed refused (payment.over); the invoice moved by the
--   kernel to part_paid or paid.
-- - kernel.record_quote(q): a quote: its lines and figures at today's rate, no entry.
-- - kernel.reverse_entries(event, effective): the reversal step of kernel.reverse_event, factored out so that
--   event.reverse, payment.reverse and invoice.void undo exactly what was written, never worked out again.
-- - kernel.reverse_payment(p), kernel.void_invoice(i): a payment undone (the invoice moved back), an invoice voided
--   (only with nothing paid, invoice.void-paid).
-- - kernel.reverse_event refuses an event whose document has a link (event.reverse-linked) or whose type's workflow
--   has no move to reversed (event.reverse-by-command), before anything is written (22.2.5).
-- None is granted to the service: the sales module's functions (security definer, the owner's) call them.

-- ---------------------------------------------------------------- kernel.sale_lines

-- A sale's kind of document worked out from what was asked (21.2.2, 22.2.2): per line the SKU, quantity, price,
-- discount, its share of the order discount, its tax code, rate, tax and total, and the document's total and tax.
-- `kind` names the document in the words of a refusal; `rounding` is the setting tax.rounding (refused while unset
-- when a line is taxed); the rate is the one of `day`. With prices including tax, a line's total is its value and its
-- tax is inside it; before tax, its tax is on its value and its total is the two.
create function kernel.sale_lines(kind text, lines jsonb, order_discount_text text, inclusive boolean, rounding text,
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
    if not found then
      perform kernel.invalid(pg_catalog.format('line %s: the sku %s does not exist', n, coalesce(line ->> 'sku', '(none)')));
    end if;
    if v.status = 'closed' then
      perform kernel.invalid(pg_catalog.format('line %s: the variant %s is closed', n, v.sku));
    end if;
    begin
      q := (line ->> 'quantity')::numeric(28, 4);
    exception when others then
      q := null;
    end;
    if q is null or q <= 0 then
      perform kernel.invalid(pg_catalog.format('line %s (%s): a quantity above zero, not %s (a return is a refund)', n,
                                               v.sku, coalesce(line ->> 'quantity', 'none')));
    end if;
    price := kernel.sale_minor(line ->> 'unit_price', pg_catalog.format('line %s (%s): unit_price', n, v.sku));
    if price is null or price < 0 then
      perform kernel.invalid(pg_catalog.format('line %s (%s): a price at or above zero', n, v.sku));
    end if;
    discount := coalesce(kernel.sale_minor(line ->> 'discount', pg_catalog.format('line %s (%s): discount', n, v.sku)), 0);
    gross := pg_catalog.round(q * price)::bigint;
    if discount < 0 or discount > gross then
      perform kernel.invalid(pg_catalog.format('line %s (%s): its discount %s is not between zero and its value %s', n,
                                               v.sku, kernel.sale_money(discount), kernel.sale_money(gross)));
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
    skus := skus || v.sku;
    qtys := qtys || q::numeric;
    prices := prices || price;
    discounts := discounts || discount;
    nets := nets || (gross - discount);
    codes := codes || t.code;
    -- the rate on the document's own day; none for a code with no rate table (exempt, out of scope)
    rates := rates || case when t.rate_table is null then null else kernel.tax_rate_on(t.code, day) end;
    net_sum := net_sum + (gross - discount);
  end loop;

  -- ------------------------------------------------------------ the order discount, spread by value
  order_discount := coalesce(kernel.sale_minor(order_discount_text, 'order_discount'), 0);
  if order_discount < 0 or order_discount > net_sum then
    perform kernel.invalid(pg_catalog.format('order_discount: %s is not between zero and the order''s value %s',
                                             kernel.sale_money(order_discount), kernel.sale_money(net_sum)));
  end if;
  shares := kernel.sale_spread(order_discount, nets);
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
      'order_discount_minor', shares[i]));
  end loop;
  return pg_catalog.jsonb_build_object('lines', out_lines, 'total_minor', total, 'tax_minor', tax);
end;
$$;

-- The kernel's own check (21.2.3 step 6), for a sale and an invoice: the lines' totals are what was paid, or what is
-- owed, and their tax is the tax line, or refused (sale.lines-agree), naming both sums. 0064's, its words for both.
create or replace function kernel.sale_lines_agree(lines jsonb, payments_minor bigint, tax_line_minor bigint) returns void
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
declare
  totals bigint;
  taxes bigint;
begin
  select coalesce(pg_catalog.sum((l ->> 'total_minor')::bigint), 0), coalesce(pg_catalog.sum((l ->> 'tax_minor')::bigint), 0)
    into totals, taxes from pg_catalog.jsonb_array_elements(lines) l;
  if totals <> payments_minor or taxes <> tax_line_minor then
    perform kernel.refuse('sale.lines-agree',
      pg_catalog.jsonb_build_object('lines_total_minor', totals, 'payments_minor', payments_minor,
                                    'lines_tax_minor', taxes, 'tax_line_minor', tax_line_minor),
      pg_catalog.format('the lines add up to %s with tax %s; the money entry takes %s paid or owed and %s in tax',
                        totals, taxes, payments_minor, tax_line_minor));
  end if;
end;
$$;

-- Whether prices include tax, as a document's input says: true when not given.
create function kernel.sale_inclusive(given text) returns boolean
language plpgsql
immutable
set search_path = pg_catalog, pg_temp
as $$
begin
  if given is null then
    return true;
  end if;
  if given not in ('true', 'false') then
    perform kernel.invalid(pg_catalog.format('prices_include_tax is true or false, not %s', given));
  end if;
  return given = 'true';
end;
$$;

-- The inventory account that values the goods of a sale's kind of document: the stock module's setting, or the first
-- account that values stock.
create function kernel.sale_inventory(on_day date) returns kernel.account
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  inv kernel.account;
begin
  select * into inv from kernel.account x
   where x.business_id = b
     and x.id = coalesce((select y.id from kernel.account y where y.business_id = b and y.valued_by_variant
                            and pg_catalog.upper(y.code) = pg_catalog.upper(kernel.sale_setting('stock.inventory_account', on_day))),
                         (select y.id from kernel.account y where y.business_id = b and y.valued_by_variant
                           order by y.code limit 1));
  if not found then
    perform kernel.invalid('no account values stock: a sale''s goods leave at cost from it');
  end if;
  return inv;
end;
$$;

-- ---------------------------------------------------------------- kernel.record_sale, its arithmetic factored out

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
  qlines jsonb := '[]'::jsonb;
  mlines jsonb := '[]'::jsonb;
  written jsonb;
  locked jsonb;
  answer jsonb := '[]'::jsonb;
  payments_answer jsonb := '[]'::jsonb;
  pay_written bigint := 0;
  tax_written bigint := 0;
  acc_line jsonb;
begin
  -- the sale's moment: now, or an imported order's own time (task 9a)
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
  worked := kernel.sale_lines('sale', s -> 'lines', s ->> 'order_discount', kernel.sale_inclusive(s ->> 'prices_include_tax'),
                              kernel.sale_setting('tax.rounding', today), day);
  dlines := worked -> 'lines';
  total := (worked ->> 'total_minor')::bigint;
  tax := (worked ->> 'tax_minor')::bigint;
  for line in select * from pg_catalog.jsonb_array_elements(dlines) loop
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
    'source', s ->> 'source', 'outside_ref', s ->> 'outside_ref')));
  -- 3. the lines
  for i in 1 .. n loop
    qlines := qlines || pg_catalog.jsonb_build_array(
      pg_catalog.jsonb_build_object('account', loc.code, 'sku', skus[i], 'quantity', (-qtys[i])::text),
      pg_catalog.jsonb_build_object('account', customers.code, 'sku', skus[i], 'quantity', qtys[i]::text));
  end loop;
  perform kernel.write_document_lines(doc.id, dlines);
  -- 4. the quantity entry: the location's back-order flag decides (account.no-negative)
  perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'lines', qlines, 'document_id', doc.id,
                                                           'effective_at', effective), null);
  -- 5. the money entry: the payments, sales, output tax, and each line's goods at cost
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
  mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
    'account', sales_acc.code, 'amount_minor', -(total - tax), 'currency', sales_acc.currency));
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
  -- 6. the money entry is the lines'
  perform kernel.sale_lines_agree(dlines, pay_written, tax_written);
  -- the answer: per line its share, tax, rate and the cost of its goods (the valued lines, in line order)
  for i in 1 .. n loop
    answer := answer || pg_catalog.jsonb_build_array((dlines -> (i - 1)) - 'unit_price_minor' || pg_catalog.jsonb_build_object(
      'cost_minor', -((written -> 'valued' -> (i - 1) ->> 'amount_minor')::bigint)));
  end loop;
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'document', doc.number, 'document_id', doc.id, 'status', coalesce(status, 'posted'), 'total_minor', total,
    'tax_minor', tax, 'party', party_code, 'lines', answer, 'payments', payments_answer,
    'valuations_locked', pg_catalog.jsonb_array_length(locked)));
end;
$$;

-- ---------------------------------------------------------------- kernel.record_invoice

create function kernel.record_invoice(i jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  effective timestamptz := pg_catalog.clock_timestamp();
  day date;
  loc kernel.account;
  sales_acc kernel.account;
  customers kernel.account;
  tax_acc kernel.account;
  inv kernel.account;
  receivable kernel.account;
  named record;
  owner_code text;
  worked jsonb;
  line jsonb;
  n integer := 0;
  k integer;
  skus text[] := '{}';
  qtys numeric[] := '{}';
  total bigint;
  tax bigint;
  status text;
  doc record;
  dlines jsonb;
  qlines jsonb := '[]'::jsonb;
  mlines jsonb := '[]'::jsonb;
  written jsonb;
  locked jsonb;
  answer jsonb := '[]'::jsonb;
  owed_written bigint := 0;
  tax_written bigint := 0;
begin
  select (effective at time zone x.time_zone)::date into day from foundation.business x where x.id = b;
  loc := kernel.stock_location(i ->> 'location');
  -- who owes: required; a merged duplicate owes as its last survivor; a redacted party takes no new invoice
  if i ->> 'party' is null then
    perform kernel.invalid('an invoice is to someone: give its party');
  end if;
  select p.code, p.redacted_at as named_redacted, q2.code as survivor, q2.redacted_at as survivor_redacted into named
    from kernel.party p join kernel.party q2 on q2.business_id = p.business_id and q2.id = coalesce(p.merged_into_id, p.id)
   where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(i ->> 'party');
  if not found then
    perform kernel.invalid(pg_catalog.format('the party %s does not exist', i ->> 'party'));
  end if;
  if named.named_redacted is not null or named.survivor_redacted is not null then
    perform kernel.refuse('invoice.party-redacted', pg_catalog.jsonb_build_object('party', named.code),
      pg_catalog.format('%s was erased: there is nobody to send a new invoice to or collect it from', named.code));
  end if;
  owner_code := named.survivor;

  -- ------------------------------------------------------------ the lines, their shares, tax and totals (22.2.2)
  worked := kernel.sale_lines('invoice', i -> 'lines', i ->> 'order_discount', kernel.sale_inclusive(i ->> 'prices_include_tax'),
                              kernel.sale_setting('tax.rounding', day), day);
  dlines := worked -> 'lines';
  total := (worked ->> 'total_minor')::bigint;
  tax := (worked ->> 'tax_minor')::bigint;
  for line in select * from pg_catalog.jsonb_array_elements(dlines) loop
    n := n + 1;
    skus := skus || (line ->> 'sku');
    qtys := qtys || (line ->> 'quantity')::numeric;
  end loop;
  if 0 = total then
    perform kernel.refuse('invoice.zero', pg_catalog.jsonb_build_object('total_minor', 0),
      'an invoice of 0.00 owes nothing: goods given away are a stock adjustment');
  end if;

  -- ------------------------------------------------------------ the accounts, from the settings
  receivable := kernel.sale_account('sales.receivable_account', day);
  sales_acc := kernel.sale_account('sales.sales_account', day);
  customers := kernel.sale_account('sales.customers_boundary', day);
  if tax > 0 then
    tax_acc := kernel.sale_account('tax.output_account', day);
  end if;
  inv := kernel.sale_inventory(day);
  select x.first_status into status from kernel.numbering x where x.business_id = b and x.doc_type = 'invoice';

  -- ------------------------------------------------------------ 1. the valuations of the variants sold
  locked := kernel.lock_valuations(pg_catalog.to_jsonb(skus));
  -- 2. the number, in the numbering's first status, in the location's unit, to the party's survivor
  select * into doc from kernel.make_document(pg_catalog.jsonb_build_object(
    'doc_type', 'invoice', 'status', coalesce(status, 'issued'), 'unit', loc.org_unit_id, 'party', owner_code,
    'effective_at', effective, 'total_minor', total, 'tax_minor', tax, 'currency', sales_acc.currency));
  -- 3. the lines
  perform kernel.write_document_lines(doc.id, dlines);
  for k in 1 .. n loop
    qlines := qlines || pg_catalog.jsonb_build_array(
      pg_catalog.jsonb_build_object('account', loc.code, 'sku', skus[k], 'quantity', (-qtys[k])::text),
      pg_catalog.jsonb_build_object('account', customers.code, 'sku', skus[k], 'quantity', qtys[k]::text));
  end loop;
  -- 4. the quantity entry: the location's back-order flag decides (account.no-negative)
  perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'lines', qlines, 'document_id', doc.id,
                                                           'effective_at', effective), null);
  -- 5. the money entry: what is owed under the party, sales, output tax, and each line's goods at cost
  mlines := pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
    'account', receivable.code, 'amount_minor', total, 'currency', receivable.currency, 'party', owner_code));
  owed_written := total;
  mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
    'account', sales_acc.code, 'amount_minor', -(total - tax), 'currency', sales_acc.currency));
  if tax > 0 then
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', tax_acc.code, 'amount_minor', -tax, 'currency', tax_acc.currency));
    tax_written := tax;
  end if;
  for k in 1 .. n loop
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', inv.code, 'currency', inv.currency,
      'values', pg_catalog.jsonb_build_object('sku', skus[k], 'quantity', (-qtys[k])::text)));
  end loop;
  written := kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'money', 'document_id', doc.id, 'lines', mlines,
                                                              'effective_at', effective), null);
  -- 6. the money entry is the lines': what is owed is their total, and the tax line their tax
  perform kernel.sale_lines_agree(dlines, owed_written, tax_written);
  for k in 1 .. n loop
    answer := answer || pg_catalog.jsonb_build_array((dlines -> (k - 1)) - 'unit_price_minor' || pg_catalog.jsonb_build_object(
      'cost_minor', -((written -> 'valued' -> (k - 1) ->> 'amount_minor')::bigint)));
  end loop;
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'document', doc.number, 'document_id', doc.id, 'status', coalesce(status, 'issued'), 'total_minor', total,
    'tax_minor', tax, 'owed_minor', total, 'party', owner_code, 'lines', answer,
    'valuations_locked', pg_catalog.jsonb_array_length(locked)));
end;
$$;

-- ---------------------------------------------------------------- what an invoice still owes

-- An invoice's total less its payments still posted.
create function kernel.invoice_owed(invoice_id uuid) returns bigint
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select d.total_minor - coalesce((select pg_catalog.sum(p.total_minor)
                                     from kernel.document_link l
                                     join kernel.document p on p.business_id = l.business_id and p.id = l.from_document_id
                                    where l.business_id = d.business_id and l.to_document_id = d.id
                                      and l.kind = 'payment_for' and p.status = 'posted'), 0)::bigint
    from kernel.document d where d.business_id = foundation.current_business() and d.id = invoice_id
$$;

-- An existing document of a type, named by its number, its row locked for the command (step 0 of the lock order,
-- 22.2.4): invalid when there is none or it is of another type.
create function kernel.sale_document_named(doc_type text, number text) returns kernel.document
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  d kernel.document;
begin
  select * into d from kernel.document x
   where x.business_id = foundation.current_business() and pg_catalog.upper(x.number) = pg_catalog.upper(number)
     for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no %s %s', pg_catalog.replace(doc_type, '_', ' '),
                                             coalesce(number, '(none)')));
  end if;
  if d.doc_type <> doc_type then
    perform kernel.invalid(pg_catalog.format('%s is a %s, not a %s', d.number, d.doc_type, doc_type));
  end if;
  return d;
end;
$$;

-- ---------------------------------------------------------------- kernel.record_payment

create function kernel.record_payment(p jsonb) returns jsonb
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
  -- 1. the number, in the invoice's unit, to its party
  select * into doc from kernel.make_document(pg_catalog.jsonb_build_object(
    'doc_type', 'payment', 'status', coalesce(status, 'posted'), 'unit', invoice.org_unit_id, 'party', owing.party,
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
  return pg_catalog.jsonb_build_object('document', doc.number, 'document_id', doc.id, 'status', coalesce(status, 'posted'),
    'invoice', invoice.number, 'amount_minor', amount, 'owed_minor', left_owed, 'invoice_status', moved_to);
end;
$$;

-- ---------------------------------------------------------------- kernel.record_quote

create function kernel.record_quote(q jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  day date;
  unit uuid;
  sales_acc kernel.account;
  worked jsonb;
  status text;
  doc record;
begin
  select (pg_catalog.now() at time zone x.time_zone)::date into day from foundation.business x where x.id = b;
  -- a quote touches no stock: a location only says which shop offers it (its unit)
  if q ->> 'location' is not null then
    unit := (kernel.stock_location(q ->> 'location')).org_unit_id;
  end if;
  worked := kernel.sale_lines('quote', q -> 'lines', q ->> 'order_discount', kernel.sale_inclusive(q ->> 'prices_include_tax'),
                              kernel.sale_setting('tax.rounding', day), day);
  sales_acc := kernel.sale_account('sales.sales_account', day);
  select x.first_status into status from kernel.numbering x where x.business_id = b and x.doc_type = 'quote';
  select * into doc from kernel.make_document(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'doc_type', 'quote', 'status', coalesce(status, 'open'), 'unit', unit, 'party', q ->> 'party',
    'total_minor', worked -> 'total_minor', 'tax_minor', worked -> 'tax_minor', 'currency', sales_acc.currency)));
  perform kernel.write_document_lines(doc.id, worked -> 'lines');
  return pg_catalog.jsonb_build_object('document', doc.number, 'document_id', doc.id, 'status', coalesce(status, 'open'),
    'total_minor', worked -> 'total_minor', 'tax_minor', worked -> 'tax_minor',
    'lines', worked -> 'lines');
end;
$$;

-- ---------------------------------------------------------------- the reversal step, factored out

-- Every entry an event posted, written again opposite, as it was written (a valued line taken back at the cost
-- written, not costed again), under the documents of the entries it reverses; the event written last in the
-- transaction points to the reversed one. Refused when it was reversed already (event.reversed-once). Answers the
-- first entry written and the documents, in the order of their first entry.
create function kernel.reverse_entries(first_event uuid, effective jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  key text;
  entries uuid[];
  o kernel.entry;
  done text;
  lines jsonb;
  skus jsonb;
  written jsonb;
  first_written jsonb;
  docs jsonb;
begin
  select v.idempotency_key into key from kernel.event v where v.business_id = b and v.id = first_event;
  -- every entry the event posted, in the order it wrote them (M8, task 2b: a stock or sales event writes two)
  select pg_catalog.array_agg(e.id order by e.id) into entries
    from kernel.entry e
   where e.business_id = b and e.event_id = first_event and e.phase = 'posted' and e.reverses_entry_id is null;
  if entries is null then
    perform kernel.invalid(pg_catalog.format(
      '%s cannot be reversed: it posted no entry (a hold is voided; records come with their own commands)', key));
  end if;
  perform 1 from kernel.entry e where e.business_id = b and e.id = any (entries) order by e.id for update;
  select v.idempotency_key into done
    from kernel.entry r join kernel.event v on v.business_id = r.business_id and v.id = r.event_id
   where r.business_id = b and r.reverses_entry_id = any (entries)
   limit 1;
  if done is not null then
    perform kernel.refuse('event.reversed-once', pg_catalog.jsonb_build_object('event', key, 'by', done),
      pg_catalog.format('%s was already reversed, by %s', key, done));
  end if;
  -- in a business that values its stock, the variants the event moved or valued are locked first (step 1 of the lock
  -- order); each valued line is taken back as it was written, not costed again
  if exists (select 1 from kernel.account a where a.business_id = b and a.valued_by_variant) then
    select pg_catalog.jsonb_agg(distinct x.sku) into skus
      from kernel.entry_line l
      join kernel.item_variant x on x.business_id = l.business_id and x.id = coalesce(l.variant_id, l.values_variant_id)
     where l.business_id = b and l.entry_id = any (entries);
    if skus is not null then
      perform kernel.lock_valuations(skus);
    end if;
  end if;
  for o in select e.* from kernel.entry e where e.business_id = b and e.id = any (entries) order by e.id loop
    select pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
             'account', a.code, 'sku', x.sku, 'currency', l.currency, 'party', p.code,
             'quantity', (-l.quantity)::text, 'amount_minor', -l.amount_minor,
             'values', case when l.values_variant_id is not null then
                         pg_catalog.jsonb_build_object('sku', y.sku, 'quantity', (-l.values_quantity)::text) end))
             order by l.line_no)
      into lines
      from kernel.entry_line l
      join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
      left join kernel.item_variant x on x.business_id = l.business_id and x.id = l.variant_id
      left join kernel.item_variant y on y.business_id = l.business_id and y.id = l.values_variant_id
      left join kernel.party p on p.business_id = l.business_id and p.id = l.party_id
     where l.business_id = b and l.entry_id = o.id;
    -- the reversal takes effect when the command says, or now (task 5d)
    written := kernel.write_entry(pg_catalog.jsonb_build_object('kind', o.kind, 'lines', lines, 'reverses_entry_id', o.id,
                                                                'effective_at', effective), null);
    first_written := coalesce(first_written, written);
  end loop;
  -- each document of the event once, in the order of its first entry
  select coalesce(pg_catalog.jsonb_agg(x.document_id order by x.n), '[]'::jsonb) into docs
    from (select e.document_id, pg_catalog.min(u.n) as n
            from kernel.entry e join pg_catalog.unnest(entries) with ordinality u(id, n) on u.id = e.id
           where e.business_id = b and e.document_id is not null
           group by e.document_id) x;
  -- the event written last in this transaction points to the first
  perform pg_catalog.set_config('ledger.reverses_event_id', first_event::text, true);
  return pg_catalog.jsonb_build_object('entry_id', first_written -> 'entry_id', 'documents', docs);
end;
$$;

-- ---------------------------------------------------------------- kernel.reverse_event: the step, and two refusals

create or replace function kernel.reverse_event(reversal jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  key text := reversal ->> 'event';
  first_event uuid;
  d record;
  link record;
  undone jsonb;
  doc text;
  doc_number text;
  first_number text;
  has_null boolean;
begin
  select v.id into first_event from kernel.event v where v.business_id = b and v.idempotency_key = key;
  if first_event is null then
    perform kernel.invalid(pg_catalog.format('there is no event %s', key));
  end if;
  -- a document undone by its own command, never by event.reverse: one with a link, from or to, of any kind (22.2.5),
  -- and one whose type's workflow has no move to reversed; refused before anything is written
  for d in
    select distinct x.id, x.number, x.doc_type
      from kernel.entry e join kernel.document x on x.business_id = e.business_id and x.id = e.document_id
     where e.business_id = b and e.event_id = first_event and e.reverses_entry_id is null and e.phase = 'posted'
  loop
    select l.kind, o.number as other into link
      from kernel.document_link l
      join kernel.document o on o.business_id = l.business_id
                            and o.id = case when l.from_document_id = d.id then l.to_document_id else l.from_document_id end
     where l.business_id = b and (l.from_document_id = d.id or l.to_document_id = d.id)
     order by l.at, o.number limit 1;
    if found then
      perform kernel.refuse('event.reverse-linked',
        pg_catalog.jsonb_build_object('event', key, 'document', d.number, 'kind', link.kind, 'linked', link.other),
        pg_catalog.format('%s is linked (%s, with %s): undo it with its own command, not event.reverse', d.number,
                          link.kind, link.other));
    end if;
    if not exists (select 1 from kernel.workflow_move m
                    where m.business_id = b and m.doc_type = d.doc_type and m.to_status = 'reversed') then
      perform kernel.refuse('event.reverse-by-command',
        pg_catalog.jsonb_build_object('event', key, 'document', d.number, 'doc_type', d.doc_type),
        pg_catalog.format('a %s is not reversed by event.reverse: its workflow has no move to reversed; undo %s with its own command',
                          d.doc_type, d.number));
    end if;
  end loop;
  undone := kernel.reverse_entries(first_event, reversal -> 'effective_at');
  for doc in select pg_catalog.jsonb_array_elements_text(undone -> 'documents') loop
    doc_number := kernel.move_document(doc::uuid, 'reversed', true);
    first_number := coalesce(first_number, doc_number);
  end loop;
  return pg_catalog.jsonb_build_object('reversed', key, 'entry_id', undone -> 'entry_id', 'document', first_number);
end;
$$;

-- ---------------------------------------------------------------- kernel.reverse_payment, kernel.void_invoice

-- A payment undone: its entries reversed exactly, the payment moved to reversed, the invoice moved back.
create function kernel.reverse_payment(p jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  payment kernel.document;
  invoice kernel.document;
  invoice_id uuid;
  owed bigint;
  moved_to text;
begin
  select * into payment from kernel.document x
   where x.business_id = b and pg_catalog.upper(x.number) = pg_catalog.upper(p ->> 'payment');
  if not found or payment.doc_type <> 'payment' then
    perform kernel.invalid(pg_catalog.format('there is no payment %s', coalesce(p ->> 'payment', '(none)')));
  end if;
  select l.to_document_id into invoice_id from kernel.document_link l
   where l.business_id = b and l.from_document_id = payment.id and l.kind = 'payment_for';
  -- 0. the invoice's row, before anything else (22.2.4)
  select * into invoice from kernel.document x where x.business_id = b and x.id = invoice_id for update;
  perform kernel.reverse_entries(payment.created_event_id, null);
  perform kernel.move_document(payment.id, 'reversed', true);
  owed := kernel.invoice_owed(invoice.id);
  moved_to := case when owed = invoice.total_minor then 'issued' else 'part_paid' end;
  if invoice.status <> moved_to then
    perform kernel.move_document(invoice.id, moved_to, true);
  end if;
  return pg_catalog.jsonb_build_object('document', payment.number, 'status', 'reversed', 'invoice', invoice.number,
    'owed_minor', owed, 'invoice_status', moved_to);
end;
$$;

-- An invoice voided: only while no payment of it is posted; its entries reversed exactly (the stock back at the cost
-- written, sales, tax and what is owed as written: its own rounding), the invoice moved to voided.
create function kernel.void_invoice(i jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  invoice kernel.document;
  paid bigint;
begin
  -- 0. the invoice's row, as a payment locks it (22.2.4)
  invoice := kernel.sale_document_named('invoice', i ->> 'invoice');
  paid := invoice.total_minor - kernel.invoice_owed(invoice.id);
  if paid > 0 then
    perform kernel.refuse('invoice.void-paid',
      pg_catalog.jsonb_build_object('invoice', invoice.number, 'paid_minor', paid),
      pg_catalog.format('%s has %s paid: it is not voided; refund it instead', invoice.number, kernel.sale_money(paid)));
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
