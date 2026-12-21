-- M8, task 5d: payouts (design m8-shop-track.md, section 24).
--
-- What a platform pays the shop: payout.record writes a PO- document that clears the platform's clearing account by
-- the payout's gross, puts the net in the bank and books the fee and its GST. The sales module keeps the platform's
-- rows (mod_sales.payout_transaction) and matches their orders.
--
--   kernel.record_payout: the rows' and the payout's net checked (refused: payout.line-differs,
--     payout.net-differs), the reference taken once per source (payout.duplicate, before the counter), the fee's code
--     and rate read on paid_on, the PO- in the root unit with one line (the fee), one money entry dated the start of
--     paid_on with no line of 0.00.

create function kernel.record_payout(p jsonb) returns jsonb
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
   where d.business_id = b and d.source = doc_source and d.outside_ref = reference;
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
    'source', doc_source, 'outside_ref', reference));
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
