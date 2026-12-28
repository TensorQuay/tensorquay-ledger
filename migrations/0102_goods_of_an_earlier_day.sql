-- A delivery, or a loss, of an earlier day (milestone M8). A sale, a refund, a payment and an opening have their own moment; a delivery of
-- 31 January entered on 1 February stood in February, with January's stock and what is owed wrong at the month's end, and nothing said so.
--
-- 0090's kernel.record_stock, with `effective_at` for a receipt and an adjustment: never in the future, and a loss on the way not before
-- it was sent. The cost goes by the order of entry, as before (decision 0016): nothing sold is worked out again. Moves, arrivals and
-- counts are of the moment they are recorded.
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
  effective timestamptz;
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
  -- when it came or was lost: now, or the earlier moment that is given. The paper, the goods and the money all stand on it (M8)
  begin
    effective := coalesce((m ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
  exception when others then
    perform kernel.invalid(pg_catalog.format('effective_at: %s is not a time', m ->> 'effective_at'));
  end;
  if effective > pg_catalog.clock_timestamp() then
    perform kernel.invalid(pg_catalog.format('effective_at: %s is in the future: record it when it is there', m ->> 'effective_at'));
  end if;
  if kind = 'adjustment' and m ->> 'of' is not null then
    of_doc := kernel.stock_document('stock_move', m ->> 'of');
    if effective < of_doc.effective_at then
      perform kernel.invalid(pg_catalog.format('effective_at: %s is before %s was sent', m ->> 'effective_at', of_doc.number));
    end if;
  end if;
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
    'unit', loc.org_unit_id, 'effective_at', effective,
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
  perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'effective_at', effective, 'lines', qlines,
                                                         'document_id', doc.id), null);
  written := kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'money', 'effective_at', effective, 'lines', mlines,
                                                         'document_id', doc.id), null);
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
