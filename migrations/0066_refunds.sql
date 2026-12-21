-- M8, task 5c: refunds and exchanges in the kernel (design m8-shop-track.md, section 23; decisions 0015 and 0018).
--
-- - kernel.document_line.cost_minor: the cost a line's goods left at, written by record_sale and record_invoice from
--   now on (their lines are written after the money entry, which values them), and backfilled for older sales and
--   invoices from their valued lines, in line order, where the variant and the units match (23.2.2).
--   kernel.document_line.of_line_no: the line of the document a refund's line gives back.
-- - kernel.record_refund(r): goods and money given back by lines of a sale or an invoice, at the lines' own written
--   figures, cumulatively rounded for part of a line; restocked at the line's cost or not; of an invoice, what is
--   owed settled first (a credit note); the invoice credited when every line is given back (23.2.1, 23.2.3).
-- - kernel.record_exchange(x): a refund and a sale in one event, R- then S-, the payment their difference.
-- - kernel.reverse_refund(r): a refund undone exactly (an exchange's whole event).
-- - invoice_owed counts credit notes; invoice.void and payment.reverse refuse an invoice with a posted refund.
-- None is granted to the service: the sales module's functions (security definer, the owner's) call them.

-- ---------------------------------------------------------------- the line's cost, and the line given back

alter table kernel.document_line
  add column cost_minor  bigint,
  add column of_line_no  integer check (of_line_no > 0);

-- Every sale's and invoice's line without a cost takes the cost of its valued line: the document's first money entry,
-- its valued lines in line order, the k-th for the k-th line of goods, where the variant and the units match. A line
-- that does not match keeps none (a refund of it is refused). Called by this migration; the lines are unchangeable
-- otherwise, so the caller lifts the guard around it.
create function kernel.backfill_line_costs() returns integer
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
declare
  filled integer;
begin
  with goods as (
    select l.business_id, l.document_id, l.line_no, l.variant_id, l.quantity,
           pg_catalog.row_number() over (partition by l.business_id, l.document_id order by l.line_no) as k
      from kernel.document_line l join kernel.document d on d.business_id = l.business_id and d.id = l.document_id
     where d.doc_type in ('sale', 'invoice') and l.variant_id is not null
  ), first_money as (
    select distinct on (e.business_id, e.document_id) e.business_id, e.document_id, e.id
      from kernel.entry e
     where e.kind = 'money' and e.reverses_entry_id is null and e.document_id is not null
     order by e.business_id, e.document_id, e.id
  ), valued as (
    select f.business_id, f.document_id, x.values_variant_id, x.values_quantity, x.amount_minor,
           pg_catalog.row_number() over (partition by f.business_id, f.document_id order by x.line_no) as k
      from first_money f join kernel.entry_line x on x.business_id = f.business_id and x.entry_id = f.id
     where x.values_variant_id is not null
  )
  update kernel.document_line t
     set cost_minor = -v.amount_minor
    from goods g join valued v on v.business_id = g.business_id and v.document_id = g.document_id and v.k = g.k
   where t.business_id = g.business_id and t.document_id = g.document_id and t.line_no = g.line_no
     and t.cost_minor is null
     and v.values_variant_id = g.variant_id and v.values_quantity = -g.quantity;
  get diagnostics filled = row_count;
  return filled;
end;
$$;

alter table kernel.document_line disable trigger document_line_unchangeable;
select kernel.backfill_line_costs();
alter table kernel.document_line enable trigger document_line_unchangeable;

-- ---------------------------------------------------------------- kernel.write_document_lines, with cost and line given back

create or replace function kernel.write_document_lines(document_id uuid, lines jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  d record;
  line jsonb;
  n integer := 0;
  vid uuid;
  sum_total bigint := 0;
  sum_tax bigint := 0;
  line_total bigint;
  line_tax bigint;
begin
  select x.number, x.created_event_id, x.total_minor, x.tax_minor into d
    from kernel.document x where x.business_id = b and x.id = document_id;
  if not found then
    perform kernel.invalid('the document does not exist');
  end if;
  if d.created_event_id <> ev then
    perform kernel.refuse('document.lines-in-own-event', pg_catalog.jsonb_build_object('document', d.number),
      pg_catalog.format('%s was recorded by an earlier event: its lines are written with it', d.number));
  end if;
  if exists (select 1 from kernel.document_line l where l.business_id = b and l.document_id = document_id) then
    perform kernel.invalid(pg_catalog.format('the lines of %s are written once', d.number));
  end if;
  if pg_catalog.jsonb_typeof(lines) is distinct from 'array' or pg_catalog.jsonb_array_length(lines) = 0 then
    perform kernel.invalid('a document''s lines are a list of at least one');
  end if;
  for line in select * from pg_catalog.jsonb_array_elements(lines) loop
    n := n + 1;
    vid := null;
    if line ->> 'sku' is not null then
      select v.id into vid from kernel.item_variant v where v.business_id = b and v.sku = line ->> 'sku';
      if not found then
        perform kernel.invalid(pg_catalog.format('line %s: the variant %s does not exist', n, line ->> 'sku'));
      end if;
    end if;
    begin
      line_total := (line ->> 'total_minor')::bigint;
      line_tax := (line ->> 'tax_minor')::bigint;
      insert into kernel.document_line (business_id, document_id, line_no, variant_id, description, quantity,
                                        unit_price_minor, total_minor, tax_code, tax_rate, tax_minor, discount_minor,
                                        order_discount_minor, cost_minor, of_line_no)
      values (b, document_id, n, vid, line ->> 'description', (line ->> 'quantity')::numeric(28, 4),
              (line ->> 'unit_price_minor')::bigint, line_total, line ->> 'tax_code', (line ->> 'tax_rate')::numeric(9, 4),
              line_tax, coalesce((line ->> 'discount_minor')::bigint, 0),
              coalesce((line ->> 'order_discount_minor')::bigint, 0), (line ->> 'cost_minor')::bigint,
              (line ->> 'of_line_no')::integer);
    exception when data_exception then
      perform kernel.invalid(pg_catalog.format('line %s: quantities are numbers and amounts whole minor units', n));
    end;
    sum_total := sum_total + coalesce(line_total, 0);
    sum_tax := sum_tax + coalesce(line_tax, 0);
  end loop;
  if d.total_minor is not null and (sum_total <> d.total_minor or sum_tax <> d.tax_minor) then
    perform kernel.refuse('document.lines-add-up',
      pg_catalog.jsonb_build_object('document', d.number, 'total_minor', d.total_minor, 'lines_total_minor', sum_total,
                                    'tax_minor', d.tax_minor, 'lines_tax_minor', sum_tax),
      pg_catalog.format('the lines of %s add up to %s with tax %s; the document says %s with tax %s',
                        d.number, sum_total, sum_tax, d.total_minor, d.tax_minor));
  end if;
  return pg_catalog.jsonb_build_object('document', d.number, 'lines', n);
end;
$$;

-- ---------------------------------------------------------------- kernel.record_sale: its lines keep their cost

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
  -- 5. the lines, each with the cost its goods left at (the valued lines, in line order)
  for i in 1 .. n loop
    costed := costed || pg_catalog.jsonb_build_array((dlines -> (i - 1)) || pg_catalog.jsonb_build_object(
      'cost_minor', -((written -> 'valued' -> (i - 1) ->> 'amount_minor')::bigint)));
  end loop;
  perform kernel.write_document_lines(doc.id, costed);
  -- 6. the money entry is the lines'
  perform kernel.sale_lines_agree(costed, pay_written, tax_written);
  for i in 1 .. n loop
    answer := answer || pg_catalog.jsonb_build_array((costed -> (i - 1)) - 'unit_price_minor');
  end loop;
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'document', doc.number, 'document_id', doc.id, 'status', coalesce(status, 'posted'), 'total_minor', total,
    'tax_minor', tax, 'party', party_code, 'lines', answer, 'payments', payments_answer,
    'valuations_locked', pg_catalog.jsonb_array_length(locked)));
end;
$$;

-- ---------------------------------------------------------------- kernel.record_invoice: its lines keep their cost

create or replace function kernel.record_invoice(i jsonb) returns jsonb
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
  costed jsonb := '[]'::jsonb;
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
  for k in 1 .. n loop
    qlines := qlines || pg_catalog.jsonb_build_array(
      pg_catalog.jsonb_build_object('account', loc.code, 'sku', skus[k], 'quantity', (-qtys[k])::text),
      pg_catalog.jsonb_build_object('account', customers.code, 'sku', skus[k], 'quantity', qtys[k]::text));
  end loop;
  -- 3. the quantity entry: the location's back-order flag decides (account.no-negative)
  perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'lines', qlines, 'document_id', doc.id,
                                                           'effective_at', effective), null);
  -- 4. the money entry: what is owed under the party, sales, output tax, and each line's goods at cost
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
  -- 5. the lines, each with the cost its goods left at
  for k in 1 .. n loop
    costed := costed || pg_catalog.jsonb_build_array((dlines -> (k - 1)) || pg_catalog.jsonb_build_object(
      'cost_minor', -((written -> 'valued' -> (k - 1) ->> 'amount_minor')::bigint)));
  end loop;
  perform kernel.write_document_lines(doc.id, costed);
  -- 6. the money entry is the lines': what is owed is their total, and the tax line their tax
  perform kernel.sale_lines_agree(costed, owed_written, tax_written);
  for k in 1 .. n loop
    answer := answer || pg_catalog.jsonb_build_array((costed -> (k - 1)) - 'unit_price_minor');
  end loop;
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'document', doc.number, 'document_id', doc.id, 'status', coalesce(status, 'issued'), 'total_minor', total,
    'tax_minor', tax, 'owed_minor', total, 'party', owner_code, 'lines', answer,
    'valuations_locked', pg_catalog.jsonb_array_length(locked)));
end;
$$;

-- ---------------------------------------------------------------- what an invoice still owes, with credit notes

-- The receivable line of an invoice: the account and the party its money entry wrote what is owed under.
create function kernel.invoice_owing(invoice_id uuid) returns table (account_id uuid, code text, currency text, party text)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select a.id, a.code, a.currency, x.code
    from kernel.entry e
    join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
    join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
    join kernel.party x on x.business_id = l.business_id and x.id = l.party_id
   where e.business_id = foundation.current_business() and e.document_id = invoice_id and e.kind = 'money'
     and e.reverses_entry_id is null
   order by e.id, l.line_no limit 1
$$;

-- An invoice's total less its payments still posted and the receivable part of its refunds still posted.
create or replace function kernel.invoice_owed(invoice_id uuid) returns bigint
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select d.total_minor
         - coalesce((select pg_catalog.sum(p.total_minor)
                       from kernel.document_link l
                       join kernel.document p on p.business_id = l.business_id and p.id = l.from_document_id
                      where l.business_id = d.business_id and l.to_document_id = d.id
                        and l.kind = 'payment_for' and p.status = 'posted'), 0)::bigint
         + coalesce((select pg_catalog.sum(x.amount_minor)
                       from kernel.document_link l
                       join kernel.document r on r.business_id = l.business_id and r.id = l.from_document_id
                       join kernel.entry e on e.business_id = r.business_id and e.document_id = r.id
                       join kernel.entry_line x on x.business_id = e.business_id and x.entry_id = e.id
                      where l.business_id = d.business_id and l.to_document_id = d.id and l.kind = 'refund_of'
                        and r.status = 'posted' and e.kind = 'money' and e.reverses_entry_id is null
                        and x.party_id is not null
                        and x.account_id = (select o.account_id from kernel.invoice_owing(d.id) o)), 0)::bigint
    from kernel.document d where d.business_id = foundation.current_business() and d.id = invoice_id
$$;

-- What an invoice's posted payments add up to.
create function kernel.invoice_paid(invoice_id uuid) returns bigint
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.sum(p.total_minor), 0)::bigint
    from kernel.document_link l
    join kernel.document p on p.business_id = l.business_id and p.id = l.from_document_id
   where l.business_id = foundation.current_business() and l.to_document_id = invoice_id
     and l.kind = 'payment_for' and p.status = 'posted'
$$;

-- The first posted refund of a document, or nothing.
create function kernel.refund_posted(doc_id uuid) returns text
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select r.number
    from kernel.document_link l
    join kernel.document r on r.business_id = l.business_id and r.id = l.from_document_id
   where l.business_id = foundation.current_business() and l.to_document_id = doc_id and l.kind = 'refund_of'
     and r.status = 'posted'
   order by r.number limit 1
$$;

-- Where an open invoice stands by what it owes: paid when nothing is owed, part paid when something was paid, issued
-- otherwise; credited when every line was given back.
create function kernel.invoice_standing(invoice_id uuid, all_given_back boolean) returns text
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select case when all_given_back then 'credited'
              when kernel.invoice_owed(invoice_id) = 0 then 'paid'
              when kernel.invoice_paid(invoice_id) > 0 then 'part_paid'
              else 'issued' end
$$;

-- ---------------------------------------------------------------- the document a refund names

-- A sale or an invoice named by its number or by the key of the command that made it (the world names a sale so), its
-- row locked (step 0, 22.2.4). A refund is refused (refund.of-not-open: it is undone by refund.reverse), and so is a
-- document no longer open.
create function kernel.refund_of_named(name text) returns kernel.document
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
  if d.id is null then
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

-- The location a document's goods left from: its quantity entry's line that took them out.
create function kernel.refund_location(doc_id uuid) returns kernel.account
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select a.*
    from kernel.entry e
    join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
    join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
   where e.business_id = foundation.current_business() and e.document_id = doc_id and e.kind = 'quantity'
     and e.reverses_entry_id is null and l.quantity < 0
   order by e.id, l.line_no limit 1
$$;

-- What is left of a document: its total less the totals of its posted refunds.
create function kernel.refund_left(doc_id uuid) returns bigint
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select d.total_minor - coalesce((select pg_catalog.sum(r.total_minor)
                                     from kernel.document_link l
                                     join kernel.document r on r.business_id = l.business_id and r.id = l.from_document_id
                                    where l.business_id = d.business_id and l.to_document_id = d.id
                                      and l.kind = 'refund_of' and r.status = 'posted'), 0)::bigint
    from kernel.document d where d.business_id = foundation.current_business() and d.id = doc_id
$$;

-- ---------------------------------------------------------------- kernel.record_refund

create function kernel.record_refund(r jsonb) returns jsonb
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
      select l.*, v.sku into ol from kernel.document_line l
        join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
       where l.business_id = b and l.document_id = orig.id and l.line_no = (asked ->> 'line')::integer;
      if not found or pg_catalog.upper(ol.sku) <> pg_catalog.upper(coalesce(asked ->> 'sku', ol.sku)) then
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
      q := (asked ->> 'quantity')::numeric(28, 4);
    exception when others then
      q := null;
    end;
    if q is null or q <= 0 then
      perform kernel.invalid(pg_catalog.format('refund line %s (%s): a quantity above zero, not %s', n, ol.sku,
                                               coalesce(asked ->> 'quantity', 'none')));
    end if;
    if ol.cost_minor is null then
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
          pg_catalog.trim_scale(ol.quantity - r_units), ol.sku, ol.line_no, pg_catalog.trim_scale(q),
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
      'cost_minor', line_cost));
    skus := skus || ol.sku;
    qtys := qtys || q::numeric;
    costs := costs || line_cost;
    total := total + line_total;
    tax := tax + line_tax;
    cost_sum := cost_sum + line_cost;
  end loop;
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
    for i in 1 .. n loop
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
  mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
    'account', sales_acc.code, 'amount_minor', total - tax, 'currency', sales_acc.currency));
  if tax <> 0 then
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', tax_acc.code, 'amount_minor', tax, 'currency', tax_acc.currency));
  end if;
  if restock then
    for i in 1 .. n loop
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

-- ---------------------------------------------------------------- kernel.record_exchange

create function kernel.record_exchange(x jsonb) returns jsonb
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
  return pg_catalog.jsonb_build_object('document', refunded ->> 'document', 'refund', refunded ->> 'document',
    'sale', made ->> 'document', 'of', orig.number, 'returned_minor', returned, 'sold_minor', sold,
    'difference_minor', sold - returned, 'left_minor', kernel.refund_left(orig.id),
    'returns', refunded -> 'lines', 'lines', made -> 'lines');
end;
$$;

-- ---------------------------------------------------------------- kernel.reverse_refund

-- A refund undone: its event's entries reversed exactly (an exchange's R- and S- together), its documents moved to
-- reversed, what is left of the document growing back, an invoice moved back by what it owes. Refused while the
-- exchange's sale has a posted refund of its own.
create function kernel.reverse_refund(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  refund kernel.document;
  orig kernel.document;
  orig_id uuid;
  made record;
  other text;
  undone jsonb;
  docid text;
  standing text;
  answer jsonb;
begin
  select * into refund from kernel.document d
   where d.business_id = b and pg_catalog.upper(d.number) = pg_catalog.upper(r ->> 'refund');
  if not found or refund.doc_type <> 'refund' then
    perform kernel.invalid(pg_catalog.format('there is no refund %s', coalesce(r ->> 'refund', '(none)')));
  end if;
  select l.to_document_id into orig_id from kernel.document_link l
   where l.business_id = b and l.from_document_id = refund.id and l.kind = 'refund_of';
  -- 0. the document's row first, as a refund locks it
  select * into orig from kernel.document d where d.business_id = b and d.id = orig_id for update;
  -- an exchange's sale: undone with its refund, unless it was refunded itself
  for made in select d.id, d.number from kernel.document d
               where d.business_id = b and d.created_event_id = refund.created_event_id and d.id <> refund.id loop
    other := kernel.refund_posted(made.id);
    if other is not null then
      perform kernel.refuse('refund.reverse-refunded',
        pg_catalog.jsonb_build_object('refund', refund.number, 'sale', made.number, 'refunded_by', other),
        pg_catalog.format('%s was refunded by %s: undo that first', made.number, other));
    end if;
  end loop;
  undone := kernel.reverse_entries(refund.created_event_id, r -> 'effective_at');
  for docid in select pg_catalog.jsonb_array_elements_text(undone -> 'documents') loop
    perform kernel.move_document(docid::uuid, 'reversed', true);
  end loop;
  answer := pg_catalog.jsonb_build_object('document', refund.number, 'status', 'reversed', 'of', orig.number,
    'left_minor', kernel.refund_left(orig.id),
    'sale', (select d.number from kernel.document d
              where d.business_id = b and d.created_event_id = refund.created_event_id and d.doc_type = 'sale'));
  if orig.doc_type = 'invoice' then
    standing := kernel.invoice_standing(orig.id, false);
    if standing <> orig.status then
      perform kernel.move_document(orig.id, standing, true);
    end if;
    answer := answer || pg_catalog.jsonb_build_object('owed_minor', kernel.invoice_owed(orig.id), 'invoice_status', standing);
  end if;
  return pg_catalog.jsonb_strip_nulls(answer);
end;
$$;

-- ---------------------------------------------------------------- 5b's commands, with a refund posted

-- A payment undone: refused while its invoice has a posted refund (money paid back can't become owed twice).
create or replace function kernel.reverse_payment(p jsonb) returns jsonb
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
  refund text;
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
  refund := kernel.refund_posted(invoice.id);
  if refund is not null then
    perform kernel.refuse('payment.reverse-refunded',
      pg_catalog.jsonb_build_object('payment', payment.number, 'invoice', invoice.number, 'refund', refund),
      pg_catalog.format('%s has a refund posted, %s: undo it before %s', invoice.number, refund, payment.number));
  end if;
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

-- An invoice voided: refused while a refund of it is posted, or a payment of it.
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
