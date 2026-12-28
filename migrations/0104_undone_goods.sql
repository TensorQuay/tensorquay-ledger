-- What is left when something undone had been sold from (milestone M8).
--
-- Undoing takes back what a line moved, to the cent. Where goods of a delivery were sold in between, at an average it had a part in, that
-- leaves what no goods can be: ten came at 26.00, five were sold, five came at 10.00, and the first delivery undone left nothing on hand,
-- worth 80.00 less than nothing. The next delivery started 80.00 too low, and nothing put it right. A sale undone can do the same, after
-- the delivery it was costed by. And below zero, the units stood at the cost of the delivery just undone: received again, the difference to
-- what they were sold at was lost.
--
-- So once everything is taken back, the goods are looked at, and what doesn't fit goes to the cost of goods.

-- What the deliveries of a variant that stand cost, a unit each: the ones undone are none, and nor is what a refund put back or a count
-- found. Of events that are written. A delivery's answer names the cost of each of its lines, and the value was written in their order.
-- One that doesn't, an opening, is read by its value, but for a line that began below zero: a part of that went elsewhere, and what
-- stands for it is the cost its event kept.
create function kernel.paid_for(variant uuid) returns table (entry_id uuid, line_no integer, units numeric, unit_cost bigint)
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
                select (x.line ->> 'unit_cost_minor')::bigint as cost, pg_catalog.row_number() over (order by x.at) as nth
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
revoke all on function kernel.paid_for(uuid) from public;

-- After an undoing, a refund to the shelf, or a delivery that leaves some short, each variant it moved: the last cost is that of the last
-- delivery that stands. Nothing on hand is worth nothing. Goods left, or units short, stand between the lowest and the highest cost paid,
-- or at the last; half a cent a unit is rounding, no fault. What that changes is an entry of the same event, goods to cost of goods,
-- without a paper as the settling's (0103). It stands on the event's day, or later: at the last moment any of the variant was valued, as
-- only then is what is left known. Undone as of January, what was sold in February doesn't change January.
create function kernel.put_right(moved uuid[], day timestamptz) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  k record;
  paid record;
  bal record;
  fits bigint;
  short_at bigint;
  held_at numeric;
  came numeric;
  known_at timestamptz;
  righting_id uuid;
  righted uuid[] := '{}';
  n integer;
begin
  for k in
    select g.*, a.cost_account_id
      from pg_temp.valuation_book g join kernel.account a on a.business_id = b and a.id = g.account_id
     where g.variant_id in (select l.values_variant_id from kernel.entry_line l where l.business_id = b and l.entry_id = any (moved))
     order by g.variant_id
  loop
    select pg_catalog.min(p.unit_cost) as least_paid, pg_catalog.max(p.unit_cost) as most_paid,
           pg_catalog.sum(p.units) + pg_catalog.count(*) as rounding,
           (pg_catalog.array_agg(p.unit_cost order by p.entry_id desc, p.line_no desc))[1] as last_paid
      into paid from kernel.paid_for(k.variant_id) p;
    -- a delivery of this very event isn't among them, as its event isn't written yet: the book has its first line's cost and its last's
    select pg_catalog.sum(l.values_quantity) + pg_catalog.count(*) into came
      from kernel.entry_line l join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
      join kernel.document d on d.business_id = e.business_id and d.id = e.document_id and d.doc_type = 'stock_receipt'
     where l.business_id = b and l.entry_id = any (moved) and e.event_id = ev and l.values_variant_id = k.variant_id and l.values_quantity > 0;
    -- and of it only what is short still is looked at: the rest is worth what these lines cost, and the book doesn't know them all
    continue when came is not null and k.on_hand >= 0;
    if came is not null then
      paid.least_paid := least(paid.least_paid, k.unit_cost, k.last_receipt);
      paid.most_paid := greatest(paid.most_paid, k.unit_cost, k.last_receipt);
      paid.rounding := coalesce(paid.rounding, 0) + came;
      paid.last_paid := k.last_receipt;
    end if;
    fits := k.amount;
    short_at := null;
    held_at := k.amount * pg_catalog.sign(k.on_hand);
    if k.on_hand = 0 then
      fits := 0;
    elsif paid.last_paid is null then
      -- no delivery stands: nobody knows a cost. Never less than nothing
      fits := case when held_at < 0 then 0 else k.amount end;
    elsif held_at < paid.least_paid * pg_catalog.abs(k.on_hand) - paid.rounding
          or held_at > paid.most_paid * pg_catalog.abs(k.on_hand) + paid.rounding then
      fits := pg_catalog.round(paid.last_paid * k.on_hand)::bigint;
    end if;
    if k.on_hand < 0 then
      -- what is short stands at one cost, the one the next delivery settles it against
      short_at := pg_catalog.round(fits::numeric / k.on_hand)::bigint;
      fits := pg_catalog.round(short_at * k.on_hand)::bigint;
    end if;
    if k.cost_account_id is null then
      fits := k.amount;
    end if;
    if fits <> k.amount then
      select greatest(day, pg_catalog.max(e.effective_at)) into known_at
        from kernel.entry_line l join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id and e.phase = 'posted'
       where l.business_id = b and l.values_variant_id = k.variant_id;
      select e.id into righting_id from kernel.entry e where e.business_id = b and e.id = any (righted) and e.effective_at = known_at;
      if not found then
        insert into kernel.entry (business_id, event_id, kind, phase, effective_at)
        values (b, ev, 'money', 'posted', known_at) returning id into righting_id;
        righted := righted || righting_id;
      end if;
      select pg_catalog.count(*) into n from kernel.entry_line l where l.business_id = b and l.entry_id = righting_id;
      insert into kernel.entry_line (business_id, entry_id, line_no, account_id, amount_minor, currency, values_variant_id, values_quantity)
      values (b, righting_id, n + 1, k.account_id, fits - k.amount, k.currency, k.variant_id, 0),
             (b, righting_id, n + 2, k.cost_account_id, k.amount - fits, k.currency, null, null);
    end if;
    update pg_temp.valuation_book g set amount = fits, last_receipt = paid.last_paid, below_zero = short_at
     where g.variant_id = k.variant_id;
    update kernel.valuation x
       set amount_minor = fits, last_receipt_cost_minor = paid.last_paid, below_zero_cost_minor = short_at,
           version = x.version + 1, updated_event_id = ev
     where x.business_id = b and x.variant_id = k.variant_id;
  end loop;
  -- the balances, locked by reverse_entries before anything was written, or by the money entry just made
  for bal in
    select l.account_id, l.currency, pg_catalog.sum(l.amount_minor)::bigint as m
      from kernel.entry_line l where l.business_id = b and l.entry_id = any (righted)
     group by l.account_id, l.currency order by l.account_id, l.currency
  loop
    insert into kernel.balance as g (business_id, account_id, currency, quantity_posted, amount_posted_minor, updated_event_id)
    values (b, bal.account_id, bal.currency, 0, bal.m, ev)
    on conflict on constraint balance_key do update
       set amount_posted_minor = g.amount_posted_minor + excluded.amount_posted_minor, version = g.version + 1, updated_event_id = ev;
  end loop;
end;
$$;
revoke all on function kernel.put_right(uuid[], timestamptz) from public;

-- 0065's, with that at its end, and with the day of an entry that has no paper.
create or replace function kernel.reverse_entries(first_event uuid, effective jsonb) returns jsonb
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
  day timestamptz;
begin
  select v.idempotency_key into key from kernel.event v where v.business_id = b and v.id = first_event;
  -- every entry the event posted, in the order it wrote them (M8, task 2b: a stock or sales event writes two)
  select pg_catalog.array_agg(e.id order by e.id) into entries
    from kernel.entry e
   where e.business_id = b and e.event_id = first_event and e.phase = 'posted' and e.reverses_entry_id is null
     -- what an undoing put right goes with it, and an undoing is not undone
     and not (e.document_id is null and exists (select 1 from kernel.entry r where r.business_id = b and r.event_id = first_event
                                                   and r.reverses_entry_id is not null));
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
      -- the money accounts too, in the order every entry takes them: the cost of goods may be written last, when it is put right
      perform 1 from kernel.balance k
        where k.business_id = b and k.currency is not null
          and (k.account_id in (select l.account_id from kernel.entry_line l where l.business_id = b and l.entry_id = any (entries))
               or k.account_id in (select a.cost_account_id from kernel.account a where a.business_id = b and a.valued_by_variant))
        order by k.account_id, k.variant_id nulls first, k.currency nulls first, k.party_id nulls first
          for update;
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
    -- the reversal takes effect when the command says, or now (task 5d). An entry without a paper stands on a day of its own, which
    -- may be later than its event's: it is not taken back before it was there (M8)
    written := kernel.write_entry(pg_catalog.jsonb_build_object('kind', o.kind, 'lines', lines, 'reverses_entry_id', o.id,
      'effective_at', case when o.document_id is null and (effective #>> '{}')::timestamptz < o.effective_at
                           then pg_catalog.to_jsonb(o.effective_at) else effective end), null);
    first_written := coalesce(first_written, written);
  end loop;
  -- what is left is worth what was paid for goods that stand (M8)
  if skus is not null then
    select e.effective_at into day from kernel.entry e where e.business_id = b and e.id::text = first_written ->> 'entry_id';
    perform kernel.put_right(entries, day);
  end if;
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

-- 0091's: goods that come back on the shelf bring the cost their sale took, and that may have been put right meanwhile. One came at
-- 2,600.00, typed for 26.00, and was sold; the delivery was undone and entered again; the customer brought it back, and one shoe stood at
-- 2,600.00.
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
  written := kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'money', 'lines', mlines, 'document_id', doc.id,
                                                              'effective_at', effective), null);
  -- the cost its sale took may be that of a delivery undone since
  if restock and goods > 0 then
    perform kernel.put_right(array[(written ->> 'entry_id')::uuid], effective);
  end if;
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

-- 0102's: a delivery that leaves some short looks at what those stand at.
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

-- 0086's: the answer says what was put right.
create or replace function kernel.undo(reversal jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  given text := reversal ->> 'event';
  by_key record;
  by_number record;
  done jsonb;
  days jsonb;
  righted jsonb;
  skus text;
begin
  -- what is out of reach is as if it weren't there, in both ways: the words of a refusal would else tell the key of a move whose
  -- other end is another shop's, or that such a key exists
  select v.id, v.idempotency_key as key,
         (select d.number from kernel.document d where d.business_id = b and d.created_event_id = v.id order by d.number limit 1) as number
    into by_key
    from kernel.event v
   where v.business_id = b and v.idempotency_key = given and kernel.event_in_reach(v.id);
  select v.id, v.idempotency_key as key, d.number into by_number
    from kernel.document d join kernel.event v on v.business_id = d.business_id and v.id = d.created_event_id
   where d.business_id = b and d.number = pg_catalog.upper(pg_catalog.btrim(given)) and kernel.in_reach(d) and kernel.event_in_reach(v.id);
  -- a key is any text its sender chose, the number of another paper too: the owner means the paper in hand, and who sent the key
  -- means the key. Neither is guessed; each has another name that is its own
  if by_key.id <> by_number.id then
    perform kernel.refuse('event.two-names',
      pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('given', given, 'paper_key', by_number.key, 'key_paper', by_key.number)),
      pg_catalog.format('%s is the number of one paper and the key of another command. To undo the paper: --event ''%s''; to undo the other: --event %s',
                        given, by_number.key, coalesce(by_key.number, 'its id')));
  end if;
  done := kernel.reverse_event(kernel.may_be_reversed(
            case when by_key.id is null and by_number.id is not null
                 then reversal || pg_catalog.jsonb_build_object('event', by_number.key) else reversal end));
  select pg_catalog.jsonb_build_object('effective_at', e.effective_at, 'first_effective_at', f.effective_at) into days
    from kernel.entry e join kernel.entry f on f.business_id = e.business_id and f.id = e.reverses_entry_id
   where e.business_id = b and e.id::text = done ->> 'entry_id';
  -- the cost of goods that was put right: said, as it is no line of what was undone. Half a cent for each unit short, so that they stand
  -- at one cost, is rounding and not worth a word (M8)
  if pg_catalog.to_regclass('pg_temp.valuation_book') is not null then
    select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', g.sku, 'cost_minor', -l.amount_minor) order by g.sku),
           pg_catalog.string_agg(g.sku, ', ' order by g.sku)
      into righted, skus
      from kernel.entry e join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
      join pg_temp.valuation_book g on g.variant_id = l.values_variant_id
     where e.business_id = b and e.event_id = kernel.current_event_id() and e.document_id is null and e.reverses_entry_id is null
       and not (g.on_hand < 0 and pg_catalog.abs(l.amount_minor) * 2 <= pg_catalog.abs(g.on_hand) + 1);
  end if;
  if righted is not null then
    done := done || pg_catalog.jsonb_build_object('put_right', righted, 'note', pg_catalog.format(
      'the cost of goods of %s was put right too: what is left is worth what the deliveries that stand cost', skus));
  end if;
  return done || coalesce(days, '{}');
end;
$$;

-- 0059's: the night's check asks whether a value makes sense, beside whether it adds up. It mends nothing.
create or replace function kernel.reconcile(b uuid) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with posted as (
    select l.account_id, l.variant_id, l.currency, l.party_id,
           pg_catalog.sum(l.quantity) as q, pg_catalog.sum(l.amount_minor) as m
      from kernel.entry_line l
      join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
     where l.business_id = b and e.phase = 'posted'
     group by 1, 2, 3, 4),
  pending as (
    select l.account_id, l.variant_id, l.currency, l.party_id,
           pg_catalog.sum(case when l.quantity < 0 then -l.quantity end) as q,
           pg_catalog.sum(case when l.amount_minor < 0 then -l.amount_minor end) as m
      from kernel.entry_line l
      join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
     where l.business_id = b and e.phase = 'pending'
       and not exists (select 1 from kernel.entry r where r.business_id = e.business_id and r.resolves_entry_id = e.id)
     group by 1, 2, 3, 4),
  keys as (
    select k.account_id, k.variant_id, k.currency, k.party_id from kernel.balance k where k.business_id = b
    union select p.account_id, p.variant_id, p.currency, p.party_id from posted p
    union select h.account_id, h.variant_id, h.currency, h.party_id from pending h),
  compared as (
    select x.*, k.quantity_posted, k.amount_posted_minor, k.quantity_pending_out, k.amount_pending_out_minor,
           p.q as posted_q, p.m as posted_m, h.q as pending_q, h.m as pending_m
      from keys x
      left join kernel.balance k on k.business_id = b and k.account_id = x.account_id
           and k.variant_id is not distinct from x.variant_id and k.currency is not distinct from x.currency
           and k.party_id is not distinct from x.party_id
      left join posted p on p.account_id = x.account_id and p.variant_id is not distinct from x.variant_id
           and p.currency is not distinct from x.currency and p.party_id is not distinct from x.party_id
      left join pending h on h.account_id = x.account_id and h.variant_id is not distinct from x.variant_id
           and h.currency is not distinct from x.currency and h.party_id is not distinct from x.party_id),
  differences as (
    select c.*, 'posted' as figure,
           case when c.currency is not null then pg_catalog.to_jsonb(coalesce(c.amount_posted_minor, 0)::text)
                else pg_catalog.to_jsonb(coalesce(c.quantity_posted, 0)::text) end as said,
           case when c.currency is not null then pg_catalog.to_jsonb(coalesce(c.posted_m, 0)::text)
                else pg_catalog.to_jsonb(coalesce(c.posted_q, 0)::text) end as summed,
           kernel.figure_words(c.currency, c.amount_posted_minor, c.quantity_posted) as said_words,
           kernel.figure_words(c.currency, c.posted_m, c.posted_q) as summed_words
      from compared c
     where coalesce(c.quantity_posted, 0) <> coalesce(c.posted_q, 0)
        or coalesce(c.amount_posted_minor, 0) <> coalesce(c.posted_m, 0)
    union all
    select c.*, 'pending_out',
           case when c.currency is not null then pg_catalog.to_jsonb(coalesce(c.amount_pending_out_minor, 0)::text)
                else pg_catalog.to_jsonb(coalesce(c.quantity_pending_out, 0)::text) end,
           case when c.currency is not null then pg_catalog.to_jsonb(coalesce(c.pending_m, 0)::text)
                else pg_catalog.to_jsonb(coalesce(c.pending_q, 0)::text) end,
           kernel.figure_words(c.currency, c.amount_pending_out_minor, c.quantity_pending_out),
           kernel.figure_words(c.currency, c.pending_m, c.pending_q)
      from compared c
     where coalesce(c.quantity_pending_out, 0) <> coalesce(c.pending_q, 0)
        or coalesce(c.amount_pending_out_minor, 0) <> coalesce(c.pending_m, 0)),
  -- a valuation is the sum of its variant's posted valued lines (M8, task 2b)
  valued as (
    select l.values_variant_id as variant_id, pg_catalog.sum(l.amount_minor) as m
      from kernel.entry_line l
      join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
     where l.business_id = b and e.phase = 'posted' and l.values_variant_id is not null
     group by 1),
  valuation_differences as (
    select x.variant_id, x.account_id, x.currency, x.amount_minor as said, coalesce(v.m, 0) as summed
      from kernel.valuation x
      left join valued v on v.variant_id = x.variant_id
     where x.business_id = b and x.amount_minor <> coalesce(v.m, 0)),
  -- a valuation may add up and still make no sense: a value where nothing is, goods worth less than nothing, or units below zero that
  -- aren't booked at the cost the next delivery settles them against (M8)
  there as (
    select x.*, coalesce((select pg_catalog.sum(k.quantity_posted) from kernel.balance k
                            join kernel.account a on a.business_id = k.business_id and a.id = k.account_id and a.kind = 'quantity'
                           where k.business_id = b and k.variant_id = x.variant_id), 0) as units
      from kernel.valuation x where x.business_id = b),
  senseless as (
    select t.*, case when t.units < 0 then pg_catalog.round(coalesce(t.below_zero_cost_minor, 0) * t.units)::bigint else 0 end as fits
      from there t
     where (t.units = 0 and t.amount_minor <> 0) or (t.units > 0 and t.amount_minor < 0)
        or (t.units < 0 and pg_catalog.abs(t.amount_minor - coalesce(t.below_zero_cost_minor, 0) * t.units) > 1 - t.units))
  select coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
           'account', a.code, 'sku', v.sku, 'currency', d.currency, 'party', p.code, 'figure', d.figure,
           'balance', d.said, 'lines', d.summed, 'balance_words', d.said_words, 'lines_words', d.summed_words))
           order by a.code, v.sku, d.currency, p.code, d.figure)
    from differences d
    join kernel.account a on a.business_id = b and a.id = d.account_id
    left join kernel.item_variant v on v.business_id = b and v.id = d.variant_id
    left join kernel.party p on p.business_id = b and p.id = d.party_id), '[]'::jsonb)
    || coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'account', a.code, 'sku', v.sku, 'currency', w.currency, 'figure', 'valuation',
           'balance', pg_catalog.to_jsonb(w.said::text), 'lines', pg_catalog.to_jsonb(w.summed::text),
           'balance_words', kernel.figure_words(w.currency, w.said, null::numeric),
           'lines_words', kernel.figure_words(w.currency, w.summed, null::numeric))
           order by a.code, v.sku)
    from valuation_differences w
    join kernel.account a on a.business_id = b and a.id = w.account_id
    join kernel.item_variant v on v.business_id = b and v.id = w.variant_id), '[]'::jsonb)
    || coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'account', a.code, 'sku', v.sku, 'currency', w.currency, 'figure', 'worth',
           'balance', pg_catalog.to_jsonb(w.amount_minor::text), 'lines', pg_catalog.to_jsonb(w.fits::text),
           'balance_words', kernel.figure_words(w.currency, w.amount_minor, null::numeric),
           'lines_words', kernel.figure_words(w.currency, w.fits, null::numeric))
           order by a.code, v.sku)
    from senseless w
    join kernel.account a on a.business_id = b and a.id = w.account_id
    join kernel.item_variant v on v.business_id = b and v.id = w.variant_id), '[]'::jsonb)
$$;

-- 0032's, with the words for it.
create or replace function control.report_differences(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  x jsonb;
  who jsonb;
  opened integer := 0;
  found integer := 0;
begin
  for x in select * from pg_catalog.jsonb_array_elements(coalesce(d -> 'differences', '[]'::jsonb)) loop
    found := found + 1;
    who := pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('account', x -> 'account', 'sku', x -> 'sku',
             'currency', x -> 'currency', 'party', x -> 'party', 'figure', x -> 'figure'));
    if not exists (select 1 from control.task t where t.business_id = b and t.kind = 'reconcile'
                      and t.status = 'open' and t.subject @> who) then
      insert into control.task (business_id, kind, subject, sentence, created_event_id)
      values (b, 'reconcile', x - 'balance_words' - 'lines_words',
              case when x ->> 'figure' = 'worth' then
                pg_catalog.format('The books hold %s at %s, which doesn''t fit what is there: that would be %s. A person finds out why.',
                                  x ->> 'sku', x ->> 'balance_words', x ->> 'lines_words')
              else
                pg_catalog.format('The %s balance of %s in %s%s says %s, but its entries add up to %s. A person finds out why.',
                                  replace(x ->> 'figure', '_', '-'), x ->> 'account',
                                  coalesce(x ->> 'sku', x ->> 'currency'),
                                  coalesce(' for ' || (x ->> 'party'), ''),
                                  x ->> 'balance_words', x ->> 'lines_words')
              end,
              ev);
      opened := opened + 1;
    end if;
  end loop;
  return pg_catalog.jsonb_build_object('differences', found, 'opened', opened);
end;
$$;
