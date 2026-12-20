-- M8, task 5a: a sale in the kernel (design m8-shop-track.md, section 21; decisions 0015 and 0018).
--
-- - kernel.document.party_id: the customer of a document, the last survivor of the party named (19.6 item 2).
--   make_document takes `party` (a code) and stores it so.
-- - Setting codes take up to three parts (`sales.method.cash`): a family of settings, one per payment method.
-- - kernel.record_sale(s): a sale paid at once. The caller gives what was asked (location, lines with their prices,
--   discounts and tax codes, an order discount, payments by method, a party, an outside order's reference); the
--   kernel works out every share, tax and total (21.2.2: half up; the remainder on the last line), reads the accounts
--   from the settings, and writes in the lock order (section 4.4): the valuations, the number, the lines, the quantity
--   entry, the money entry. The event is the gate's. Not granted to the service: only the sales module's function
--   (security definer, the owner's) calls it, so no sale is written past the gate's checks.
-- - kernel.sale_spread(amount, weights): an amount spread by weight, the remainder on the last, each share between
--   zero and its weight.
-- - kernel.sale_lines_agree(lines, payments, tax line): the kernel's own check that the money entry is the lines'
--   (rule sale.lines-agree), its own function so its test can give it lines that don't agree.

-- ---------------------------------------------------------------- the document's party

alter table kernel.document add column party_id uuid;
alter table kernel.document add constraint document_party
  foreign key (business_id, party_id) references kernel.party (business_id, id);

-- ---------------------------------------------------------------- setting codes of three parts

alter table control.setting_def drop constraint setting_def_code_check;
alter table control.setting_def add constraint setting_def_code_check
  check (code ~ '^[a-z][a-z0-9_]{0,40}(\.[a-z][a-z0-9_]{0,40}){0,2}$');

-- ---------------------------------------------------------------- kernel.make_document, with its party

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
    -- the first to take the reference has committed: it is seen now
    select d.number into first_number from kernel.document d
     where d.business_id = b and d.source = doc ->> 'source' and d.outside_ref = doc ->> 'outside_ref';
    perform kernel.refuse('document.outside-ref-taken',
      pg_catalog.jsonb_build_object('source', doc ->> 'source', 'outside_ref', doc ->> 'outside_ref', 'document', first_number),
      pg_catalog.format('%s %s is already recorded as %s', doc ->> 'source', doc ->> 'outside_ref', first_number));
  end;
  insert into kernel.document_status (business_id, document_id, seq, status, event_id)
  values (b, doc_id, 1, status, ev);
  return query select doc_id, doc_number;
end;
$$;

-- ---------------------------------------------------------------- helpers

-- An amount as a sale's input writes it ("60.00", "60"), in minor units: whole cents only, or invalid input naming
-- the field.
create function kernel.sale_minor(amount text, field text) returns bigint
language plpgsql
immutable
set search_path = pg_catalog, pg_temp
as $$
begin
  if amount is null then
    return null;
  end if;
  if amount !~ '^-?[0-9]{1,15}(\.[0-9]{1,2})?$' then
    perform kernel.invalid(pg_catalog.format('%s: %s is not an amount in whole cents (two places at most)', field, amount));
  end if;
  return pg_catalog.round(amount::numeric * 100)::bigint;
end;
$$;

-- Minor units as a person reads money: 12000 is 120.00.
create function kernel.sale_money(minor bigint) returns text
language sql
immutable
set search_path = pg_catalog, pg_temp
as $$
  select case when minor < 0 then '-' else '' end || (pg_catalog.abs(minor) / 100)::text || '.'
         || pg_catalog.lpad((pg_catalog.abs(minor) % 100)::text, 2, '0')
$$;

-- An amount spread over weights (21.2.2 step 2): each but the last takes amount × weight ÷ Σ weights, rounded half up;
-- the last takes what is left. When that leaves the last below zero or above its weight, the cents it can't take come
-- from, or go to, the shares before it, from the first, each kept between zero and its weight.
create function kernel.sale_spread(amount bigint, weights bigint[]) returns bigint[]
language plpgsql
immutable
set search_path = pg_catalog, pg_temp
as $$
declare
  k integer := coalesce(pg_catalog.array_length(weights, 1), 0);
  whole numeric := 0;
  shares bigint[] := '{}';
  given bigint := 0;
  over bigint;
  move bigint;
  i integer;
begin
  if k = 0 then
    return shares;
  end if;
  for i in 1 .. k loop
    whole := whole + weights[i];
  end loop;
  for i in 1 .. k - 1 loop
    shares[i] := case when whole = 0 then 0 else pg_catalog.round(amount * weights[i] / whole)::bigint end;
    given := given + shares[i];
  end loop;
  shares[k] := amount - given;
  if shares[k] < 0 then
    over := -shares[k];
    shares[k] := 0;
    i := 1;
    while over > 0 and i < k loop
      move := least(over, shares[i]);
      shares[i] := shares[i] - move;
      over := over - move;
      i := i + 1;
    end loop;
  elsif shares[k] > weights[k] then
    over := shares[k] - weights[k];
    shares[k] := weights[k];
    i := 1;
    while over > 0 and i < k loop
      move := least(over, weights[i] - shares[i]);
      shares[i] := shares[i] + move;
      over := over - move;
      i := i + 1;
    end loop;
  end if;
  return shares;
end;
$$;

-- The kernel's own check (21.2.3 step 6): the lines' totals are what was paid, and their tax is the tax line, or
-- refused (sale.lines-agree), naming both sums.
create function kernel.sale_lines_agree(lines jsonb, payments_minor bigint, tax_line_minor bigint) returns void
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
      pg_catalog.format('the sale''s lines add up to %s with tax %s; its money entry takes %s in payments and %s in tax',
                        totals, taxes, payments_minor, tax_line_minor));
  end if;
end;
$$;

-- A setting's value on a day, or nothing.
create function kernel.sale_setting(code text, on_day date) returns text
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select control.setting_on(code, on_day) ->> 'value'
$$;

-- An account a setting names, or invalid input naming the setting.
create function kernel.sale_account(setting text, on_day date) returns kernel.account
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  named text := kernel.sale_setting(setting, on_day);
  a kernel.account;
begin
  select * into a from kernel.account x
   where x.business_id = foundation.current_business() and pg_catalog.upper(x.code) = pg_catalog.upper(named);
  if not found then
    perform kernel.invalid(pg_catalog.format('the setting %s names no account (%s): set it', setting,
                                             coalesce(named, 'nothing')));
  end if;
  return a;
end;
$$;

-- ---------------------------------------------------------------- kernel.record_sale

create function kernel.record_sale(s jsonb) returns jsonb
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
  rounding text;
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
  pay jsonb;
  method text;
  amount bigint;
  paid bigint := 0;
  by_account jsonb := '{}'::jsonb;
  party_code text;
  status text;
  doc record;
  dlines jsonb := '[]'::jsonb;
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

  -- ------------------------------------------------------------ the lines: their values and their codes
  if pg_catalog.jsonb_typeof(s -> 'lines') is distinct from 'array' or pg_catalog.jsonb_array_length(s -> 'lines') = 0 then
    perform kernel.invalid('a sale has at least one line');
  end if;
  for line in select * from pg_catalog.jsonb_array_elements(s -> 'lines') loop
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
    -- the rate on the sale's own day; none for a code with no rate table (exempt, out of scope)
    rates := rates || case when t.rate_table is null then null else kernel.tax_rate_on(t.code, day) end;
    net_sum := net_sum + (gross - discount);
  end loop;

  -- ------------------------------------------------------------ the order discount, spread by value
  order_discount := coalesce(kernel.sale_minor(s ->> 'order_discount', 'order_discount'), 0);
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

  -- ------------------------------------------------------------ tax, per line or per document (prices include it)
  if taxed then
    rounding := kernel.sale_setting('tax.rounding', today);
    if rounding is null then
      perform kernel.refuse('tax.rounding-unset', pg_catalog.jsonb_build_object('setting', 'tax.rounding'),
        'the setting tax.rounding is not set: tax is rounded per line or per document, as the country''s pack says');
    end if;
    if rounding = 'document' then
      -- per code: the tax of the sum of its lines, spread back over them by total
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
          group_tax := pg_catalog.round(group_tax * rates[group_idx[1]] / (100 + rates[group_idx[1]]))::bigint;
          spread := kernel.sale_spread(group_tax, group_totals);
          for j in 1 .. k loop
            taxes[group_idx[j]] := spread[j];
          end loop;
        end if;
      end loop;
    else
      for i in 1 .. n loop
        if rates[i] is not null and rates[i] > 0 then
          taxes[i] := pg_catalog.round(totals[i] * rates[i] / (100 + rates[i]))::bigint;
        end if;
      end loop;
    end if;
  end if;
  for i in 1 .. n loop
    tax := tax + taxes[i];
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
  select * into inv from kernel.account x
   where x.business_id = b
     and x.id = coalesce((select y.id from kernel.account y where y.business_id = b and y.valued_by_variant
                            and pg_catalog.upper(y.code) = pg_catalog.upper(kernel.sale_setting('stock.inventory_account', today))),
                         (select y.id from kernel.account y where y.business_id = b and y.valued_by_variant
                           order by y.code limit 1));
  if not found then
    perform kernel.invalid('no account values stock: a sale''s goods leave at cost from it');
  end if;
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
    dlines := dlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'sku', skus[i], 'quantity', qtys[i]::text, 'unit_price_minor', prices[i], 'total_minor', totals[i],
      'tax_code', codes[i], 'tax_rate', rates[i], 'tax_minor', taxes[i], 'discount_minor', discounts[i],
      'order_discount_minor', shares[i]));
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
    answer := answer || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'sku', skus[i], 'quantity', qtys[i]::text, 'total_minor', totals[i], 'tax_code', codes[i], 'tax_rate', rates[i],
      'tax_minor', taxes[i], 'discount_minor', discounts[i], 'order_discount_minor', shares[i],
      'cost_minor', -((written -> 'valued' -> (i - 1) ->> 'amount_minor')::bigint)));
  end loop;
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'document', doc.number, 'document_id', doc.id, 'status', coalesce(status, 'posted'), 'total_minor', total,
    'tax_minor', tax, 'party', party_code, 'lines', answer, 'payments', payments_answer,
    'valuations_locked', pg_catalog.jsonb_array_length(locked)));
end;
$$;
