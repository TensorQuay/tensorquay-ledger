-- The tax of goods received (milestone M8, task 7a, SGP-006; design m8-shop-track.md, 26.2 and 26.9). A line of a receipt may name the tax code of
-- what was bought. Its unit cost is before tax; the tax comes on top, at the rate of the day the goods came:
-- - claimed by who is registered that day, where the code is claimable: it goes to the input tax account, and the goods cost what they cost;
-- - else part of the goods' cost.
-- Either way the supplier is owed both. The paper then has its lines and its total, so that a tax return finds it (reporting.tax_line knows
-- a receipt's side since 0108). A receipt that names no code is as it was: no line, no total, no tax.
--
-- What was paid for a unit, as an undoing asks it (kernel.paid_for), has the tax that wasn't claimed in it too: without, an undoing would take
-- that tax out of what the goods left are worth.
--
-- 0104's kernel.paid_for and kernel.record_stock, with that, and who the goods were bought from.

create or replace function kernel.paid_for(variant uuid) returns table (entry_id uuid, line_no integer, units numeric, unit_cost bigint)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with came as (
    select e.id, l.line_no, l.values_quantity as units, l.amount_minor, w.result, v.sku,
           pg_catalog.row_number() over (partition by e.id order by l.line_no) as nth,
           coalesce(pg_catalog.sum(l.values_quantity) over (partition by e.id order by l.line_no
                                                            rows between unbounded preceding and 1 preceding), 0) as came_before
      from kernel.entry_line l
      join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id and e.phase = 'posted' and e.reverses_entry_id is null
      join kernel.event w on w.business_id = e.business_id and w.id = e.event_id
      join kernel.item_variant v on v.business_id = l.business_id and v.id = l.values_variant_id
      left join kernel.document d on d.business_id = e.business_id and d.id = e.document_id
     where l.business_id = foundation.current_business() and l.values_variant_id = $1 and l.values_quantity > 0
       and coalesce(d.doc_type, '') not in ('refund', 'stock_adjustment')
       and not exists (select 1 from kernel.entry r where r.business_id = e.business_id and r.reverses_entry_id = e.id)
  ), costs as (
    select c.id, c.line_no, c.units,
           coalesce(
             (select n.cost from (
                select (x.line ->> 'unit_cost_minor')::bigint
                       -- tax that wasn't claimed was paid for the goods as well
                       + case when x.line ->> 'tax_claimed' = 'false'
                              then pg_catalog.round((x.line ->> 'tax_minor')::numeric / (x.line ->> 'quantity')::numeric)::bigint else 0 end as cost,
                       pg_catalog.row_number() over (order by x.at) as nth
                  from pg_catalog.jsonb_array_elements(case when pg_catalog.jsonb_typeof(c.result -> 'lines') = 'array'
                                                            then c.result -> 'lines' else '[]' end) with ordinality x(line, at)
                 where pg_catalog.upper(x.line ->> 'sku') = pg_catalog.upper(c.sku)) n
               where n.nth = c.nth),
             (select (x ->> 'unit_cost_minor')::bigint from pg_catalog.jsonb_array_elements(c.result -> 'valuation') x
               where pg_catalog.upper(x ->> 'sku') = pg_catalog.upper(c.sku)
                 and (x ->> 'on_hand_before')::numeric + c.came_before < 0 limit 1),
             pg_catalog.round(c.amount_minor / c.units)::bigint) as unit_cost
      from came c)
  -- goods opened without a cost cost nothing yet: that is no cost paid
  select p.id, p.line_no, p.units, p.unit_cost from costs p where p.unit_cost > 0
$$;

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
  -- the tax of what came
  coded boolean := false;
  day date;
  registered text;
  outside text;
  code text;
  t kernel.tax_code;
  n integer := 0;
  codes text[] := '{}';
  rates numeric[] := '{}';
  claims boolean[] := '{}';
  nets bigint[] := '{}';
  taxes bigint[] := '{}';
  places integer[];
  worth bigint[];
  shares bigint[];
  i integer;
  tax_all bigint := 0;
  claimed bigint := 0;
  input_acc kernel.account;
  dlines jsonb := '[]'::jsonb;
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
      n := n + 1;
      nets[n] := pg_catalog.round((line ->> 'quantity')::numeric(28, 4) * cost)::bigint;
      codes[n] := line ->> 'tax_code';
      rates[n] := 0;
      claims[n] := false;
      taxes[n] := 0;
      coded := coded or codes[n] is not null;
    end loop;
    if coded then
      select (effective at time zone x.time_zone)::date into day from foundation.business x where x.id = b;
      registered := kernel.sale_setting('tax.registered', day);
      outside := kernel.sale_setting('tax.unregistered_code', day);
      for i in 1 .. n loop
        code := codes[i];
        continue when code is null;
        select * into t from kernel.tax_code x where x.business_id = b and x.code = code;
        if not found or t.applies_to not in ('purchase', 'both') then
          perform kernel.refuse('stock.tax-code', pg_catalog.jsonb_build_object('line', i, 'tax_code', code),
            pg_catalog.format('line %s: %s is no tax code for what you buy; those of the business are %s', i, code,
              (select coalesce(pg_catalog.string_agg(x.code, ', ' order by x.code), 'none') from kernel.tax_code x
                where x.business_id = b and x.applies_to in ('purchase', 'both') and x.code is distinct from outside)));
        end if;
        if registered = 'true' and code = outside then
          perform kernel.refuse('tax.registered', pg_catalog.jsonb_build_object('line', i, 'tax_code', code, 'day', day),
            pg_catalog.format('line %s: %s is for a business that isn''t registered for tax, and this one is on %s. Did the supplier charge no '
                              'tax? Leave the tax code out', i, code, day));
        end if;
        rates[i] := kernel.tax_rate_on(code, day);
        -- who isn't registered claims nothing back, as with a payout's fee (0098)
        claims[i] := t.claimable and registered is distinct from 'false';
      end loop;
      -- one rounding for each code, as a supplier's invoice adds it up; its cents go back over the lines by their worth
      for code in select distinct c from pg_catalog.unnest(codes) c where c is not null order by c loop
        select pg_catalog.array_agg(x.k::integer order by x.k), pg_catalog.array_agg(nets[x.k] order by x.k) into places, worth
          from pg_catalog.unnest(codes) with ordinality x(c, k) where x.c = code;
        shares := kernel.sale_spread(pg_catalog.round((select pg_catalog.sum(w) from pg_catalog.unnest(worth) w) * rates[places[1]] / 100)::bigint, worth);
        for i in 1 .. pg_catalog.cardinality(places) loop
          taxes[places[i]] := shares[i];
          tax_all := tax_all + shares[i];
          if claims[places[i]] then
            claimed := claimed + shares[i];
          end if;
        end loop;
      end loop;
      if claimed <> 0 then
        input_acc := kernel.sale_account('tax.input_account', (select (pg_catalog.now() at time zone x.time_zone)::date from foundation.business x where x.id = b));
      end if;
    end if;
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
    'again', case when kind = 'receipt' then m ->> 'again' end,
    -- a receipt that names a tax code has its worth on its paper, tax included: what is owed for it
    'total_minor', case when coded then (select pg_catalog.sum(w) from pg_catalog.unnest(nets) w)::bigint + tax_all end,
    'tax_minor', case when coded then tax_all end, 'currency', case when coded then inv.currency end)));
  -- 3. the quantity entry; 4. the money entry
  n := 0;
  for line in select * from pg_catalog.jsonb_array_elements(m -> 'lines') loop
    q := (line ->> 'quantity')::numeric(28, 4);
    if kind = 'receipt' then
      n := n + 1;
      -- tax that isn't claimed is part of what the goods cost (SGP-006)
      amount := nets[n] + case when claims[n] then 0 else taxes[n] end;
      if coded then
        dlines := dlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
          'sku', (select x.sku from kernel.item_variant x where x.business_id = b and pg_catalog.upper(x.sku) = pg_catalog.upper(line ->> 'sku')),
          'quantity', q::text, 'unit_price_minor', (line ->> 'unit_cost_minor')::bigint, 'total_minor', nets[n] + taxes[n],
          'tax_code', codes[n], 'tax_rate', case when codes[n] is not null then rates[n]::text end, 'tax_minor', taxes[n])));
      end if;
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
  if claimed <> 0 then
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', input_acc.code, 'amount_minor', claimed, 'currency', input_acc.currency));
    total := total + claimed;
  end if;
  if coded then
    perform kernel.write_document_lines(doc.id, dlines);
  end if;
  if kind = 'receipt' and total <> 0 then
    mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'account', acc ->> 'received', 'amount_minor', -total, 'currency', inv.currency, 'party', supplier_code));
  end if;
  perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'effective_at', effective, 'lines', qlines,
                                                         'document_id', doc.id), null);
  written := kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'money', 'effective_at', effective, 'lines', mlines,
                                                         'document_id', doc.id), null);
  -- what is short still may stand at the cost of a delivery undone since: now there is one that stands
  if kind = 'receipt' and exists (select 1 from pg_temp.valuation_book k where k.on_hand < 0) then
    perform kernel.put_right(array[(written ->> 'entry_id')::uuid], effective);
  end if;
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
  -- per line: the value it moved, and the average after; of what came with a tax code, its tax and whether it is claimed
  n := 0;
  for line in select * from pg_catalog.jsonb_array_elements(m -> 'lines') loop
    select k.on_hand, k.amount into have, amount from pg_temp.valuation_book k
     where pg_catalog.upper(k.sku) = pg_catalog.upper(line ->> 'sku');
    n := n + 1;
    answer := answer || pg_catalog.jsonb_build_array(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
      'tax_code', codes[n], 'tax_minor', case when codes[n] is not null then taxes[n] end,
      'tax_claimed', case when codes[n] is not null then claims[n] end,
      'sku', line ->> 'sku', 'quantity', ((line ->> 'quantity')::numeric(28, 4))::text,
      'unit_cost_minor', (line ->> 'unit_cost_minor')::bigint,
      'value_minor', (select pg_catalog.abs(pg_catalog.sum((x ->> 'amount_minor')::bigint))
                        from pg_catalog.jsonb_array_elements(written -> 'valued') x
                       where pg_catalog.upper(x ->> 'sku') = pg_catalog.upper(line ->> 'sku')),
      'average_minor', case when have > 0 then pg_catalog.round(amount::numeric / have)::bigint end)));
  end loop;
  return pg_catalog.jsonb_build_object('document', doc.number, 'document_id', doc.id, 'lines', answer,
                                       'valuations_locked', locked_n)
    || case when coded then pg_catalog.jsonb_build_object('owed_minor', total) else '{}'::jsonb end;
end;
$$;

-- Who the goods of a receipt were bought from, for who compares a return with the invoices (M8): the code, and the name of an organisation. A
-- person's name is personal: only to who holds that class, and `personal` says that it was told, so that the read is logged.
create function kernel.bought_from(paper uuid) returns table (code text, name text, personal boolean)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select p.code, case when p.kind = 'organisation' or foundation.holds_class('personal') then v.name end,
         p.kind <> 'organisation' and foundation.holds_class('personal')
    from (select l.party_id from kernel.entry e
            join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id and l.party_id is not null
           where e.business_id = foundation.current_business() and e.document_id = $1 and foundation.sees_unit(e.org_unit_id)
             -- by the event that made the paper: an entry isn't found by its paper alone without reading them all
             and e.event_id = (select d.created_event_id from kernel.document d where d.business_id = foundation.current_business() and d.id = $1)
           order by e.id, l.line_no limit 1) x
    join kernel.party p on p.business_id = foundation.current_business() and p.id = x.party_id
    join kernel.party_version v on v.business_id = p.business_id and v.party_id = p.id and v.superseded_by_event_id is null
$$;
revoke all on function kernel.bought_from(uuid) from public;
grant execute on function kernel.bought_from(uuid) to ledger_app;
