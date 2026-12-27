-- Copyright 2026 TensorQuay
-- SPDX-License-Identifier: Apache-2.0
-- Registered for tax, or not (milestone M8, task 7a, second part; design m8-shop-track.md, section 26). A country pack brings two
-- settings, and the core knows no country by name:
-- - tax.registered, true or false from a day. While it is false a line that names no code has the one below, and any
--   other code is refused. While it is true each line names its code, and the one below is refused. While nobody has said it, all
--   is as before: each line names a code, and none is judged.
-- - tax.unregistered_code: the code of a line that has no tax because the business isn't registered.
-- The day is the document's own. A refund takes its tax from the paper it gives back, so it isn't asked.

-- Whether a code may stand on a line of a day, or refused with what to do.
-- Who isn't registered has one code: one without tax, such as zero-rated, belongs in a registered business's return as well.
create function kernel.tax_code_on(line_no integer, code text, rated boolean, registered text, outside text, day date) returns void
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  begins date;
begin
  if registered = 'false' and (rated or code <> outside) then
    select pg_catalog.min(v.valid_from) into begins from control.setting_value v
     where v.business_id = foundation.current_business() and v.code = 'tax.registered' and v.value = 'true' and v.valid_from > day;
    perform kernel.refuse('tax.not-registered',
      pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('line', line_no, 'tax_code', code, 'day', day, 'registered_from', begins)),
      pg_catalog.format('line %s: %s is for a business that is registered for tax, and this one isn''t on %s%s. Leave the tax code out', line_no,
                        code, day, case when begins is null then '' else pg_catalog.format(' (it is from %s)', begins) end));
  end if;
  if registered = 'true' and code = outside then
    perform kernel.refuse('tax.registered', pg_catalog.jsonb_build_object('line', line_no, 'tax_code', code, 'day', day),
      pg_catalog.format('line %s: %s is for a business that isn''t registered for tax, and this one is on %s. Name the line''s own '
                        'code; a quote made before needs a new one', line_no, code, day));
  end if;
end;
$$;
revoke all on function kernel.tax_code_on(integer, text, boolean, text, text, date) from public;

-- 0090's, with the two settings read once. A charge's code is judged as a line's is.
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
  registered text := kernel.sale_setting('tax.registered', day); -- true, false, or null: never said, and nothing is judged
  outside text := kernel.sale_setting('tax.unregistered_code', day); -- the code of a line while it isn't registered
  code text;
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
    code := coalesce(line ->> 'tax_code', case when registered = 'false' then outside end);
    select * into t from kernel.tax_code x where x.business_id = b and x.code = code;
    if not found then
      perform kernel.refuse('sale.tax-code', pg_catalog.jsonb_build_object('tax_code', code),
        pg_catalog.format(case when code is null then 'line %s names no tax code%s; the business''s codes for sales are %s'
                               else 'line %s: %s is not a tax code of the business; its codes for sales are %s' end, n,
          coalesce(code, case when registered is null
                              then ' (a business that isn''t registered for tax needs none: set tax.registered to false)' else '' end),
          (select coalesce(pg_catalog.string_agg(x.code, ', ' order by x.code), 'none') from kernel.tax_code x
            where x.business_id = b and x.applies_to in ('sale', 'both')
              and (registered is distinct from 'true' or x.code is distinct from outside)))); -- not what is refused next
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
    perform kernel.tax_code_on(n, t.code, coalesce(rates[n], 0) > 0, registered, outside, day);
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

-- 0090's: the tax in a platform's fee is claimed back only by who is registered.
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
    -- who isn't registered claims nothing back: the tax is part of the fee
    if tc.claimable and kernel.sale_setting('tax.registered', paid_on) is distinct from 'false' then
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

-- The first day from this one on that the business is registered and has no number: no paper could show it. Null when there is none.
-- What holds changes only on a day some value begins.
create function control.registered_without_number(from_day date) returns date
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.min(x.day)
    from (select from_day as day
          union
          select v.valid_from from control.setting_value v
           where v.business_id = foundation.current_business() and v.valid_from > from_day
             and v.code in ('tax.registered', 'tax.registration_no')) x
   where control.setting_on('tax.registered', x.day) ->> 'value' = 'true'
     and control.setting_on('tax.registration_no', x.day) ->> 'value' is null
$$;
revoke all on function control.registered_without_number(date) from public;

-- 0097's: registered needs its number.
create or replace function control.set_setting(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := d ->> 'code';
  value text := d ->> 'value';
  s control.setting_def;
  today date;
  from_day date;
  held jsonb;
  kind text;
  bare date;
begin
  select * into s from control.setting_def x where x.business_id = b and x.code = code and x.retired_on is null; -- one that went with its pack is none
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no setting %s', coalesce(code, '(none)')));
  end if;
  if value is null then
    perform kernel.invalid(pg_catalog.format('setting %s: a value is required', code));
  end if;
  select (pg_catalog.now() at time zone x.time_zone)::date into today from foundation.business x where x.id = b;
  begin
    from_day := (d ->> 'valid_from')::date;
  exception when others then
    perform kernel.invalid(pg_catalog.format('setting %s: valid_from is a date', code));
  end;
  if s.from_a_date then
    held := control.holds_already(s.code, value, coalesce(from_day, today));
    -- for a day still to come it is written down, unless it was said for that very day: it stands when the value of before is taken back
    if from_day > today and (held ->> 'valid_from')::date is distinct from from_day then
      held := null;
    end if;
    if held is not null then
      return held;
    end if;
    if from_day is null then
      perform kernel.invalid(pg_catalog.format('setting %s changes from a date: valid_from is required', code));
    end if;
    if from_day < today and not s.until_used then
      -- never backwards (SGP-007)
      perform kernel.refuse('setting.backdated', pg_catalog.jsonb_build_object('code', code, 'valid_from', from_day, 'today', today),
        pg_catalog.format('setting %s changes from a date, never backwards: %s is before today, %s', code, from_day, today));
    end if;
    if s.until_used then
      perform control.setting_not_used(s.code, s.label, from_day); -- no paper stands on it
    end if;
  else
    from_day := coalesce(from_day, today);
  end if;
  -- the value is what the shape says
  if s.shape like 'account:%' then
    select a.kind into kind from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(value);
    if kind is distinct from pg_catalog.split_part(s.shape, ':', 2) then
      perform kernel.invalid(pg_catalog.format('setting %s takes a %s account: %s is %s', code,
        pg_catalog.split_part(s.shape, ':', 2), value,
        case when kind is null then 'not an account' else pg_catalog.format('a %s account', kind) end));
    end if;
  elsif s.shape = 'location' then
    if not exists (select 1 from kernel.account a where a.business_id = b and a.kind = 'quantity'
                                                     and pg_catalog.upper(a.code) = pg_catalog.upper(value)) then
      perform kernel.invalid(pg_catalog.format('setting %s takes a location: %s is not one', code, value));
    end if;
  elsif s.shape like 'choice:%' then
    if not value = any (pg_catalog.string_to_array(pg_catalog.substr(s.shape, 8), '|')) then
      perform kernel.invalid(pg_catalog.format('setting %s is one of %s: %s is not one of them', code,
        pg_catalog.replace(pg_catalog.substr(s.shape, 8), '|', ', '), value));
    end if;
  elsif s.shape = 'flag' then
    if value not in ('true', 'false') then
      perform kernel.invalid(pg_catalog.format('setting %s is true or false, not %s', code, value));
    end if;
  elsif s.shape = 'date' then
    begin
      perform value::date;
    exception when others then
      perform kernel.invalid(pg_catalog.format('setting %s is a date, not %s', code, value));
    end;
  elsif s.shape = 'amount' then
    if value !~ '^-?[0-9]+(\.[0-9]+)?$' then
      perform kernel.invalid(pg_catalog.format('setting %s is an amount, not %s', code, value));
    end if;
  end if;
  insert into control.setting_value (business_id, code, value, valid_from, event_id)
  values (b, code, value, from_day, ev);
  if code = 'tax.registered' then
    bare := control.registered_without_number(from_day); -- as it holds now, this value with it
    if bare is not null then
      perform kernel.refuse('tax.registration-no', pg_catalog.jsonb_build_object('setting', 'tax.registration_no', 'valid_from', bare),
        pg_catalog.format('set tax.registration_no first, valid from %s or earlier: a registered business shows its number', bare));
    end if;
  end if;
  perform control.raise_settings_epoch(); -- a value set
  return pg_catalog.jsonb_build_object('code', code, 'value', value, 'valid_from', from_day);
end;
$$;

-- 0097's: nor is the number taken back while the business is registered.
create or replace function control.unset_setting(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := d ->> 'code';
  s control.setting_def;
  today date;
  from_day date;
  held text;
  later date;
  bare date;
begin
  select * into s from control.setting_def x where x.business_id = b and x.code = code and x.retired_on is null;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no setting %s', coalesce(code, '(none)')));
  end if;
  select (pg_catalog.now() at time zone x.time_zone)::date into today from foundation.business x where x.id = b;
  begin
    from_day := (d ->> 'valid_from')::date;
  exception when others then
    perform kernel.invalid(pg_catalog.format('setting %s: valid_from is a date', code));
  end;
  if s.from_a_date and from_day is null then
    perform kernel.invalid(pg_catalog.format('setting %s changes from a date: valid_from is required', code));
  end if;
  from_day := coalesce(from_day, today);
  if s.until_used then
    perform control.setting_not_used(s.code, s.label, from_day); -- the default from a day on is a value as well
  elsif from_day < today then -- a day that is over
    perform kernel.refuse('setting.backdated', pg_catalog.jsonb_build_object('code', code, 'valid_from', from_day, 'today', today),
      pg_catalog.format('the value of %s is taken back from a day on, never backwards: %s is before today, %s', code, from_day, today));
  end if;
  select v.value into held from control.setting_value v where v.business_id = b and v.code = code and v.valid_from <= from_day
   order by v.valid_from desc, v.seq desc limit 1;
  if held is null then
    perform kernel.refuse('setting.not-set', pg_catalog.jsonb_build_object('code', code, 'valid_from', from_day),
      pg_catalog.format('%s has no value of the business on %s: there is nothing to take back', code, from_day));
  end if;
  insert into control.setting_value (business_id, code, value, valid_from, event_id)
  values (b, code, null, from_day, kernel.current_event_id());
  if code = 'tax.registration_no' then
    bare := control.registered_without_number(from_day); -- as it holds now, without this one
    if bare is not null then
      perform kernel.refuse('tax.registration-no', pg_catalog.jsonb_build_object('setting', code, 'valid_from', bare),
        pg_catalog.format('the business is registered for tax on %s, and a registered business shows its number: it can''t be taken back', bare));
    end if;
  end if;
  perform control.raise_settings_epoch(); -- a value taken back
  select pg_catalog.min(x.valid_from) into later
    from (select distinct on (v.valid_from) v.valid_from, v.value from control.setting_value v
           where v.business_id = b and v.code = code and v.valid_from > from_day order by v.valid_from, v.seq desc) x
   where x.value is not null;
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('code', code, 'value', s.default_value, 'default', true,
                                                                    'valid_from', from_day, 'set_again_from', later,
    'note', case when s.default_value is null then 'it has no default: what needs it is refused until it has a value' end));
end;
$$;

-- 0096's: what was bought while the business wasn't registered is shown as not claimable. That claims too little, never too much: GST
-- you paid before the registration may be claimed in your first return, under conditions; the ledger doesn't work it out.
create or replace view reporting.tax_line with (security_barrier) as
  with unit_codes as materialized (
    select o.business_id, o.id,
           array(select up.code from foundation.org_unit up
                  where up.business_id = o.business_id and o.path like up.path || '%'
                  order by length(up.path)) as codes
      from foundation.org_unit o)
  select d.business_id,
         d.id as document_id,
         l.line_no,
         (e.effective_at at time zone b.time_zone)::date as day,
         -- the day of the paper itself, also where the row undoes it
         (first.effective_at at time zone b.time_zone)::date as document_day,
         case when e.reverses_entry_id is null then 'no' else 'yes' end as undone,
         d.number as document,
         d.doc_type as doc_type,
         -- each kind of paper by its name: a new one has no side until somebody gives it one, and stands in no box by accident
         case when d.doc_type in ('sale', 'invoice', 'refund') then 'sale'
              when d.doc_type in ('payout', 'stock_receipt') then 'purchase' end as tax_side,
         l.tax_code,
         -- of what is bought: whether its tax is claimed
         case when d.doc_type in ('sale', 'invoice', 'refund') then null when t.claimable
                    -- as record_payout books it: who wasn't registered that day claims nothing back
                    and control.setting_on('tax.registered', (first.effective_at at time zone b.time_zone)::date) ->> 'value'
                        is distinct from 'false' then 'yes' else 'no' end as claimable,
         p.code as party,
         v.sku as item,
         i.code as item_code,
         u.codes as units,
         l.dims,
         d.currency,
         turned.sign * (l.total_minor - coalesce(l.tax_minor, 0)) as value_minor,
         turned.sign * coalesce(l.tax_minor, 0) as tax_minor,
         turned.sign * l.total_minor as gross_minor,
         d.party_id,
         v.item_id,
         l.variant_id,
         e.effective_at as at
    from kernel.entry e
    join kernel.entry first on first.business_id = e.business_id and first.id = coalesce(e.reverses_entry_id, e.id)
    join kernel.document d on d.business_id = first.business_id and d.id = first.document_id
    join kernel.document_line l on l.business_id = d.business_id and l.document_id = d.id and l.tax_code is not null
    join foundation.business b on b.id = e.business_id
    join unit_codes u on u.business_id = e.business_id and u.id = e.org_unit_id
    cross join lateral (select case when d.doc_type = 'refund' then -1 else 1 end
                               * case when e.reverses_entry_id is null then 1 else -1 end as sign) turned
    left join kernel.tax_code t on t.business_id = l.business_id and t.code = l.tax_code
    left join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
    left join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
    left join kernel.party p on p.business_id = d.business_id and p.id = d.party_id
   where e.phase = 'posted' and e.kind = 'money'
     -- the scope of the entries' own policy, once for an entry, as in journal_line
     and e.business_id::text = (select coalesce(pg_catalog.current_setting('ledger.business_id', true), ''))
     and ((select coalesce(pg_catalog.current_setting('ledger.scope', true), '')) = 'all'
          or e.org_unit_id::text = any ((select pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.units', true), ''), ','))::text[])
          or ((select coalesce(pg_catalog.current_setting('ledger.own', true), '')) = 'yes'
              and foundation.sees_own_event(e.business_id, e.event_id)));
