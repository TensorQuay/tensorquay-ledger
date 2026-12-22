-- Opening stock (milestone M8, after 0075; design m8-shop-track.md, 27.2, point 6): the goods on the shelves on a shop's
-- first day, with their cost. They come from the core's opening boundary, and Inventory is debited against the opening
-- balance account. Goods counted onto a shelf before the business valued its stock stand there without a cost: for those
-- the cost alone is given, and nothing moves.

create function kernel.open_stock(m jsonb) returns jsonb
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
    if cost is null or cost <= 0 then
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
    if never and have <> 0 then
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
    amount := pg_catalog.round(q * (line ->> 'unit_cost_minor')::bigint)::bigint;
    if have <> 0 and never then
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
      'values', pg_catalog.jsonb_build_object('sku', variant.sku, 'quantity', q::text)));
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
     where not pg_catalog.upper(a.code || '/' || v.sku) = any (codes)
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
                           where (y ->> 'never')::boolean) z
                    join pg_catalog.jsonb_array_elements(m -> 'lines') l on pg_catalog.upper(l ->> 'sku') = pg_catalog.upper(z.sku)
                   group by z.sku) n
            join kernel.item_variant v on v.business_id = b and v.sku = n.sku) x
   where x.units > 0;
  if qlines <> '[]'::jsonb then
    perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'lines', qlines, 'document_id', doc.id,
                                                             'effective_at', effective), null);
  end if;
  mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
    'account', 'OPENING', 'amount_minor', -total, 'currency', inv.currency));
  perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'money', 'lines', mlines, 'document_id', doc.id,
                                                           'effective_at', effective), null);
  return pg_catalog.jsonb_build_object('document', doc.number, 'status', 'posted', 'amount_minor', total,
    'lines', (select pg_catalog.jsonb_agg(x - 'never') from pg_catalog.jsonb_array_elements(answer) x))
    || case when sold is null then '{}'::jsonb else pg_catalog.jsonb_build_object('sold_at_no_cost', sold) end;
end;
$$;
revoke all on function kernel.open_stock(jsonb) from public;

-- ---------------------------------------------------------------- goods that stand without a cost

-- Goods counted onto a shelf before the business valued its stock are worth nothing in its books until stock.open gives them
-- a cost. A sale of them moves goods at a cost of 0, and so does a sale whose cost rounds to 0 (0.4 of what costs a cent):
-- the check of 0002 refused both with an error of the database, at the counter. A line that values goods may be 0; no
-- other line may.
alter table kernel.entry_line drop constraint entry_line_check;
alter table kernel.entry_line add constraint entry_line_check check (
  (variant_id is not null and quantity is not null and quantity <> 0
     and amount_minor is null and currency is null)
  or
  (variant_id is null and quantity is null
     and amount_minor is not null and (amount_minor <> 0 or values_variant_id is not null) and currency is not null)
);

-- Whether what a line values fits what is there: no cost comes onto units that stand without one (ten at nothing and ten at
-- 26.00 would be twenty at 13.00, for good), and units sold at nothing do not come back among units that have a cost since.
create function kernel.cost_fits(variant uuid, sku text, units numeric, amount bigint, how text, document uuid) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  k record;
  place text;
begin
  if pg_catalog.to_regclass('pg_temp.valuation_book') is null then
    return;
  end if;
  select v.on_hand, v.amount, v.last_receipt into k from pg_temp.valuation_book v where v.variant_id = variant;
  if not found then
    return;
  end if;
  if how = 'receipt' and k.on_hand > 0 and k.amount = 0 and k.last_receipt is null then
    -- a location in sight that held some before this event; none is named out of sight
    select a.code into place
      from kernel.balance x join kernel.account a on a.business_id = x.business_id and a.id = x.account_id
     where x.business_id = b and x.variant_id = variant and a.kind = 'quantity'
       and (a.org_unit_id is null or coalesce(foundation.sees_unit(a.org_unit_id), false))
       and x.quantity_posted > coalesce((select pg_catalog.sum(l.quantity) from kernel.entry e
                                           join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
                                          where e.business_id = b and e.event_id = kernel.current_event_id()
                                            and l.account_id = a.id and l.variant_id = variant), 0)
     order by a.code limit 1;
    perform kernel.refuse('stock.no-cost-yet',
      pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('sku', sku, 'location', place)),
      pg_catalog.format('%s of %s are there without a cost, counted before stock had one: a cost beside them would be spread '
                        'over all. Give them theirs first: tql stock open --line location=%s,sku=%s,quantity=<what is there>,'
                        'unit_cost=<its cost>', case when place is null then 'Some' else 'Some at ' || place end, sku,
                        coalesce(place, '<location>'), sku));
  end if;
  if how = 'restock' and amount = 0 and k.on_hand > 0 and k.last_receipt is not null
     and pg_catalog.round(k.amount::numeric / k.on_hand * units) > 0
     and exists (select 1 from kernel.document d where d.business_id = b and d.id = document and d.doc_type = 'refund') then
    perform kernel.refuse('refund.restock-no-cost', pg_catalog.jsonb_build_object('sku', sku),
      pg_catalog.format('%s was sold at no cost, and what is there has one since: it cannot come back at nothing among it. '
                        'Refund it with restock false, then bring it back with tql stock adjust --reason found', sku));
  end if;
end;
$$;
revoke all on function kernel.cost_fits(uuid, text, numeric, bigint, text, uuid) from public;

-- 0059's, with three things for goods worth nothing: a line that values goods may be 0, the other side of such a line is
-- left out, and an entry may be that one line. And what a line values is asked to fit what is there.
create or replace function kernel.write_entry(entry jsonb, resolves uuid) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  entry_kind text := entry ->> 'kind';
  effective timestamptz;
  entry_id uuid;
  line jsonb;
  n integer := 0;
  acc record;
  vid uuid;
  q numeric(28, 4);
  m bigint;
  cur text;
  off record;
  bal record;
  old_q numeric(28, 4);
  old_m bigint;
  sku_of text;
  pid uuid;
  for_whom text;
  is_pending boolean;
  expires timestamptz;
  old_pq numeric(28, 4);
  old_pm bigint;
  asked_q numeric(28, 4);
  asked_m bigint;
  short boolean;
  doc record;
  unit_code text;
  line_dims jsonb;
  touched jsonb;
  vval_id uuid;
  vval_sku text;
  vq numeric(28, 4);
  restock boolean;
  how text;
  vl record;
  priced jsonb;
  cost_acc record;
  crossing record;
  held boolean;
  values_stock boolean;
  valued_lines jsonb;
  worth_nothing boolean;
  vcost uuid;
begin
  begin
    is_pending := coalesce((entry ->> 'pending')::boolean, false);
  exception when others then
    perform kernel.invalid(pg_catalog.format('pending is %s: write true or false', entry ->> 'pending'));
  end;
  if entry ->> 'expires_at' is not null then
    if not is_pending then
      perform kernel.invalid('only a hold has a time limit: expires_at goes with pending');
    end if;
    begin
      expires := (entry ->> 'expires_at')::timestamptz;
    exception when others then
      perform kernel.invalid(pg_catalog.format('%s is not a time', entry ->> 'expires_at'));
    end;
  end if;
  if entry_kind is null or entry_kind not in ('money', 'quantity') then
    perform kernel.invalid('an entry is of kind money or quantity');
  end if;
  -- a line at cost may stand alone: the kernel adds the cost account's side (M8, task 2b)
  if pg_catalog.jsonb_typeof(entry -> 'lines') is distinct from 'array'
     or pg_catalog.jsonb_array_length(entry -> 'lines') < 1
     or (pg_catalog.jsonb_array_length(entry -> 'lines') < 2
         and not exists (select 1 from pg_catalog.jsonb_array_elements(entry -> 'lines') x where x ? 'values')) then
    perform kernel.invalid('an entry needs at least two lines');
  end if;
  begin
    effective := coalesce((entry ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
  exception when others then
    perform kernel.invalid(pg_catalog.format('%s is not a time', entry ->> 'effective_at'));
  end;

  -- read and check every line before anything is written
  create temporary table if not exists pg_temp.entry_lines_m2 (
    line_no integer, account_id uuid, account_code text, allow_negative boolean,
    variant_id uuid, sku text, quantity numeric(28, 4), amount_minor bigint, currency text,
    party_id uuid, party_code text, dims jsonb,
    kind text, values_variant_id uuid, values_sku text, values_quantity numeric(28, 4), values_how text, cost_account_id uuid
  ) on commit drop;
  delete from pg_temp.entry_lines_m2;

  worth_nothing := exists (select 1 from pg_catalog.jsonb_array_elements(entry -> 'lines') x
                            where x ? 'values' and x ->> 'amount_minor' ~ '^-?0+$');
  for line in select * from pg_catalog.jsonb_array_elements(entry -> 'lines') loop
    n := n + 1;
    select a.id, a.code, a.kind, a.currency, a.allow_negative, a.valued_by_variant, a.cost_account_id into acc
      from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(line ->> 'account');
    if not found then
      perform kernel.invalid(pg_catalog.format('line %s: the account %s does not exist', n, coalesce(line ->> 'account', '(none)')));
    end if;
    vid := null; q := null; m := null; cur := null; pid := null;
    vval_id := null; vval_sku := null; vq := null; restock := false; how := null; vcost := null;
    -- the line's dimensions (M3, task 2): an object of dimension and value, checked below for a new document
    line_dims := coalesce(line -> 'dims', '{}'::jsonb);
    if pg_catalog.jsonb_typeof(line_dims) <> 'object' then
      perform kernel.invalid(pg_catalog.format('line %s: dims is an object of dimension and value', n));
    end if;
    -- the party the line is kept under: the sub-ledger (who owes, whose leave)
    if line ->> 'party' is not null then
      -- a merged party leads to its survivor (M2, task 8)
      select coalesce(p.merged_into_id, p.id) into pid from kernel.party p
        where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(line ->> 'party');
      if not found then
        perform kernel.invalid(pg_catalog.format('line %s: the party %s does not exist', n, line ->> 'party'));
      end if;
    end if;
    if entry_kind = 'quantity' then
      if line ? 'values' then
        perform kernel.invalid(pg_catalog.format('line %s: a quantity line values nothing: values goes on a money line', n));
      end if;
      select v.id into vid from kernel.item_variant v
        where v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(line ->> 'sku');
      if not found then
        perform kernel.invalid(pg_catalog.format('line %s: the sku %s does not exist', n, coalesce(line ->> 'sku', '(none)')));
      end if;
      if acc.kind = 'money' then
        perform kernel.invalid(pg_catalog.format('line %s: %s is a money account', n, acc.code));
      end if;
      begin
        q := (line ->> 'quantity')::numeric(28, 4);
      exception when others then
        perform kernel.invalid(pg_catalog.format('line %s: %s is not a quantity', n, line ->> 'quantity'));
      end;
      if q is null or q = 0 then
        perform kernel.invalid(pg_catalog.format('line %s: a quantity line moves something', n));
      end if;
    else
      if acc.kind <> 'money' then
        perform kernel.invalid(pg_catalog.format('line %s: %s is not a money account', n, acc.code));
      end if;
      -- a line that values a variant (M8, task 2b): only on an account that values stock, and there always
      if line ? 'values' then
        if not acc.valued_by_variant then
          perform kernel.refuse('valuation.account-not-valued', pg_catalog.jsonb_build_object('account', acc.code),
            pg_catalog.format('line %s: %s values no stock: a line that values a variant goes on the account that does',
                              n, acc.code));
        end if;
        if pg_catalog.jsonb_typeof(line -> 'values') is distinct from 'object' then
          perform kernel.invalid(pg_catalog.format('line %s: values names a sku and its units', n));
        end if;
        select v.id, v.sku into vval_id, vval_sku from kernel.item_variant v
         where v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(line -> 'values' ->> 'sku');
        if not found then
          perform kernel.invalid(pg_catalog.format('line %s: the sku %s does not exist', n,
                                                   coalesce(line -> 'values' ->> 'sku', '(none)')));
        end if;
        begin
          vq := (line -> 'values' ->> 'quantity')::numeric(28, 4);
          restock := coalesce((line -> 'values' ->> 'restock')::boolean, false);
        exception when others then
          perform kernel.invalid(pg_catalog.format('line %s: values takes a quantity and, for a restock, restock true', n));
        end;
        if vq is null or vq = 0 then
          perform kernel.invalid(pg_catalog.format('line %s: a valued line values some units of %s', n, vval_sku));
        end if;
        if is_pending then
          perform kernel.invalid(pg_catalog.format('line %s: a hold values nothing: its cost is written when it is posted', n));
        end if;
        if restock and vq < 0 then
          perform kernel.invalid(pg_catalog.format('line %s: a restock puts units back: its quantity is above zero', n));
        end if;
        how := case when entry ? 'reverses_entry_id' then 'reversal'
                    when vq < 0 then 'cost'
                    when restock then 'restock'
                    else 'receipt' end;
        -- the line the kernel adds for a cost goes to the stock account's cost account, or to the account the line
        -- names: a loss goes to stock losses, not to cost of goods (task 4; section 4.2)
        vcost := acc.cost_account_id;
        if line -> 'values' ? 'cost_account' then
          select a.id into vcost from kernel.account a
           where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(line -> 'values' ->> 'cost_account')
             and a.kind = 'money' and not a.valued_by_variant;
          if not found then
            perform kernel.invalid(pg_catalog.format(
              'line %s: %s cannot take the cost of %s: a cost goes to a money account of this business that values no stock',
              n, line -> 'values' ->> 'cost_account', vval_sku));
          end if;
        end if;
      elsif acc.valued_by_variant then
        perform kernel.refuse('valuation.needs-variant', pg_catalog.jsonb_build_object('account', acc.code),
          pg_catalog.format('line %s: %s values stock by variant: its line names the variant and the units it values',
                            n, acc.code));
      end if;
      begin
        m := (line ->> 'amount_minor')::bigint;
      exception when others then
        perform kernel.invalid(pg_catalog.format('line %s: %s is not an amount', n, line ->> 'amount_minor'));
      end;
      cur := line ->> 'currency';
      if how = 'cost' then
        if m is not null then
          perform kernel.invalid(pg_catalog.format(
            'line %s: a line that takes %s out of stock is at cost: the kernel works its amount out, so it gives none',
            n, vval_sku));
        end if;
      elsif m = 0 and vval_id is null and worth_nothing then
        -- the other side of goods worth nothing is nothing: it is left out (M8, stock without a cost)
        n := n - 1;
        continue;
      elsif m is null or (m = 0 and vval_id is null) then
        perform kernel.invalid(pg_catalog.format('line %s: a money line moves something', n));
      end if;
      if cur is distinct from acc.currency then
        perform kernel.invalid(pg_catalog.format('line %s: %s holds %s, not %s', n, acc.code, acc.currency, coalesce(cur, '(none)')));
      end if;
    end if;
    insert into pg_temp.entry_lines_m2 (line_no, account_id, account_code, allow_negative, variant_id, sku, quantity,
                                        amount_minor, currency, party_id, party_code, dims, kind, values_variant_id,
                                        values_sku, values_quantity, values_how, cost_account_id)
    values (n, acc.id, acc.code, acc.allow_negative, vid, line ->> 'sku', q, m, cur, pid, line ->> 'party', line_dims,
            acc.kind, vval_id, vval_sku, vq, how, coalesce(vcost, acc.cost_account_id));
  end loop;

  -- valuation (M8, task 2b): each valued line, in line order, moves the event's book; the kernel writes the amount of
  -- a line at cost, and the cost account's side of a cost or of a receipt that covers units sold below zero
  for vl in select * from pg_temp.entry_lines_m2 t where t.values_variant_id is not null order by t.line_no loop
    perform kernel.cost_fits(vl.values_variant_id, vl.values_sku, vl.values_quantity, vl.amount_minor, vl.values_how,
                             (entry ->> 'document_id')::uuid);
    priced := kernel.value_line(vl.values_variant_id, vl.values_sku, vl.account_id, vl.values_quantity, vl.amount_minor,
                                vl.values_how);
    update pg_temp.entry_lines_m2 t set amount_minor = (priced ->> 'amount_minor')::bigint where t.line_no = vl.line_no;
    if (priced ->> 'cost_minor')::bigint <> 0 then
      select a.id, a.code, a.allow_negative, a.currency into cost_acc
        from kernel.account a where a.business_id = b and a.id = vl.cost_account_id;
      if cost_acc.currency is distinct from vl.currency then
        perform kernel.invalid(pg_catalog.format('%s holds %s, not %s: it cannot take the cost of %s',
                                                 cost_acc.code, cost_acc.currency, vl.currency, vl.values_sku));
      end if;
      n := n + 1;
      insert into pg_temp.entry_lines_m2 (line_no, account_id, account_code, allow_negative, amount_minor, currency, dims,
                                          kind)
      values (n, cost_acc.id, cost_acc.code, cost_acc.allow_negative, (priced ->> 'cost_minor')::bigint, vl.currency,
              vl.dims, 'money');
    end if;
  end loop;
  if n < 2 and not exists (select 1 from pg_temp.entry_lines_m2 t
                            where t.values_variant_id is not null and t.amount_minor = 0) then
    perform kernel.invalid('an entry needs at least two lines');
  end if;

  -- in a business that values its stock, units that cross between a location and a boundary are valued in the same
  -- event: a posted crossing needs the variant's valuation lock (a hold's pending lines need none; its post does)
  if entry_kind = 'quantity' and not is_pending then
    select exists (select 1 from kernel.account a where a.business_id = b and a.valued_by_variant) into values_stock;
    if values_stock then
      for crossing in
        select t.variant_id, pg_catalog.min(t.sku) as sku, pg_catalog.sum(t.quantity) as units
          from pg_temp.entry_lines_m2 t where t.kind = 'quantity'
         group by t.variant_id having pg_catalog.sum(t.quantity) <> 0
         order by t.variant_id
      loop
        held := false;
        if pg_catalog.to_regclass('pg_temp.valuation_book') is not null then
          update pg_temp.valuation_book k set crossed_units = k.crossed_units + crossing.units
           where k.variant_id = crossing.variant_id;
          held := found;
        end if;
        if not held then
          perform kernel.refuse('valuation.not-locked', pg_catalog.jsonb_build_object('sku', crossing.sku),
            pg_catalog.format(
              '%s crosses into or out of stock without its valuation lock: the kernel''s record functions take it first',
              crossing.sku));
        end if;
      end loop;
    end if;
  end if;

  -- an entry balances for each item and in each currency
  for off in
    select l.sku as what, null::text as currency, pg_catalog.sum(l.quantity)::text as off_by
      from pg_temp.entry_lines_m2 l where l.variant_id is not null
      group by l.variant_id, l.sku having pg_catalog.sum(l.quantity) <> 0
    union all
    select null, l.currency, pg_catalog.sum(l.amount_minor)::text
      from pg_temp.entry_lines_m2 l where l.variant_id is null
      group by l.currency having pg_catalog.sum(l.amount_minor) <> 0
  loop
    if off.currency is not null then
      perform kernel.refuse('entry.balances', pg_catalog.jsonb_build_object('currency', off.currency, 'off_by', off.off_by),
        pg_catalog.format('the entry does not balance in %s: it is off by %s', off.currency, off.off_by));
    else
      perform kernel.refuse('entry.balances', pg_catalog.jsonb_build_object('sku', off.what, 'off_by', off.off_by),
        pg_catalog.format('the entry does not balance for %s: it is off by %s', off.what, off.off_by));
    end if;
  end loop;

  -- a new document's dims are checked: a journal's, or a document of trade's (M8, task 2a)
  if not (entry ? 'reverses_entry_id') and resolves is null then
    perform kernel.check_dims(effective);
  end if;
  -- every journal is a document: a new one takes the next number; the post of a hold belongs to the hold's document
  if entry ? 'reverses_entry_id' then
    -- a reversal: under the document of the entry it reverses (only kernel.reverse_event sets this; post_entry strips it)
    select d.id, d.number into doc from kernel.entry o join kernel.document d on d.business_id = o.business_id and d.id = o.document_id
     where o.business_id = b and o.id = (entry ->> 'reverses_entry_id')::uuid;
  elsif entry ? 'document_id' then
    -- under a document the kernel made in this event (M8, task 2a; only the kernel sets this, post_entry strips it)
    select d.id, d.number, d.created_event_id into doc from kernel.document d
     where d.business_id = b and d.id = (entry ->> 'document_id')::uuid;
    if not found then
      perform kernel.invalid('the document of the entry does not exist');
    end if;
    if doc.created_event_id <> ev then
      perform kernel.refuse('entry.own-document', pg_catalog.jsonb_build_object('document', doc.number),
        pg_catalog.format('%s was recorded by an earlier event: an entry goes under a document of its own event', doc.number));
    end if;
  elsif resolves is null then
    select * into doc from kernel.create_document('journal', case when is_pending then 'pending' else 'posted' end, effective,
                                                  kernel.unit_for_entry(entry));
  else
    select d.id, d.number into doc from kernel.entry h join kernel.document d on d.business_id = h.business_id and d.id = h.document_id
     where h.business_id = b and h.id = resolves;
  end if;
  insert into kernel.entry (business_id, event_id, kind, phase, effective_at, resolves_entry_id, expires_at, document_id,
                            reverses_entry_id)
  values (b, ev, entry_kind, case when is_pending then 'pending' else 'posted' end, effective, resolves, expires, doc.id,
          (entry ->> 'reverses_entry_id')::uuid)
  returning id into entry_id;
  insert into kernel.entry_line (business_id, entry_id, line_no, account_id, variant_id, quantity, amount_minor, currency, party_id,
                                 dims, values_variant_id, values_quantity)
  select b, entry_id, l.line_no, l.account_id, l.variant_id, l.quantity, l.amount_minor, l.currency, l.party_id, l.dims,
         l.values_variant_id, l.values_quantity
    from pg_temp.entry_lines_m2 l;

  -- the balances, under row locks taken in a fixed order (account, then variant or currency, then party), so that two entries
  -- touching the same balances cannot wait on each other
  for bal in
    select l.account_id, pg_catalog.min(l.account_code) as account_code, pg_catalog.bool_or(l.allow_negative) as allow_negative,
           l.variant_id, pg_catalog.min(l.sku) as sku, l.currency, l.party_id, pg_catalog.min(l.party_code) as party_code,
           coalesce(pg_catalog.sum(l.quantity), 0) as dq, coalesce(pg_catalog.sum(l.amount_minor), 0) as dm,
           coalesce(pg_catalog.sum(case when l.quantity < 0 then -l.quantity end), 0) as out_q,
           coalesce(pg_catalog.sum(case when l.amount_minor < 0 then -l.amount_minor end), 0) as out_m
      from pg_temp.entry_lines_m2 l
      group by l.account_id, l.variant_id, l.currency, l.party_id
      order by l.account_id, l.variant_id nulls first, l.currency nulls first, l.party_id nulls first
  loop
    select k.quantity_posted, k.amount_posted_minor, k.quantity_pending_out, k.amount_pending_out_minor
      into old_q, old_m, old_pq, old_pm
      from kernel.balance k
      where k.business_id = b and k.account_id = bal.account_id
        and coalesce(k.variant_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(bal.variant_id, '00000000-0000-0000-0000-000000000000'::uuid)
         and coalesce(k.currency, '') = coalesce(bal.currency, '')
         and coalesce(k.party_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(bal.party_id, '00000000-0000-0000-0000-000000000000'::uuid)
      for update;
    if not found then
      old_q := 0; old_m := 0; old_pq := 0; old_pm := 0;
      insert into kernel.balance (business_id, account_id, variant_id, currency, party_id, quantity_posted, amount_posted_minor, updated_event_id)
      values (b, bal.account_id, bal.variant_id, bal.currency, bal.party_id, 0, 0, ev);
    end if;
    -- the floor is on what is available: posted minus what holds have reserved (M2, task 4). A hold asks for what its
    -- lines take out; a posted entry for what it moves.
    if is_pending then
      short := old_q - old_pq - bal.out_q < 0 or old_m - old_pm - bal.out_m < 0;
      asked_q := bal.out_q; asked_m := bal.out_m;
    else
      short := old_q + bal.dq - old_pq < 0 or old_m + bal.dm - old_pm < 0;
      asked_q := -bal.dq; asked_m := -bal.dm;
    end if;
    if not bal.allow_negative and short then
      for_whom := case when bal.party_code is null then '' else ' for ' || bal.party_code end;
      if bal.variant_id is not null then
        perform kernel.refuse('account.no-negative',
          pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('account', bal.account_code, 'sku', bal.sku,
            'available', (old_q - old_pq)::numeric(28, 4)::text, 'asked', asked_q::numeric(28, 4)::text, 'party', bal.party_code)),
          pg_catalog.format('%s has %s of %s%s available; the entry takes %s', bal.account_code, (old_q - old_pq)::numeric(28, 4),
            bal.sku, for_whom, asked_q::numeric(28, 4)));
      else
        perform kernel.refuse('account.no-negative',
          pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('account', bal.account_code, 'currency', bal.currency,
            'available', old_m - old_pm, 'asked', asked_m, 'party', bal.party_code)),
          pg_catalog.format('%s has %s %s%s available; the entry takes %s', bal.account_code, old_m - old_pm, bal.currency,
            for_whom, asked_m));
      end if;
    end if;
    update kernel.balance k
       set quantity_posted = k.quantity_posted + case when is_pending then 0 else bal.dq end,
           amount_posted_minor = k.amount_posted_minor + case when is_pending then 0 else bal.dm end,
           quantity_pending_out = k.quantity_pending_out + case when is_pending then bal.out_q else 0 end,
           amount_pending_out_minor = k.amount_pending_out_minor + case when is_pending then bal.out_m else 0 end,
           version = k.version + 1,
           updated_event_id = ev
     where k.business_id = b and k.account_id = bal.account_id
       and coalesce(k.variant_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(bal.variant_id, '00000000-0000-0000-0000-000000000000'::uuid)
         and coalesce(k.currency, '') = coalesce(bal.currency, '')
         and coalesce(k.party_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(bal.party_id, '00000000-0000-0000-0000-000000000000'::uuid);
  end loop;

  select u.code into unit_code from kernel.document d join foundation.org_unit u on u.business_id = d.business_id and u.id = d.org_unit_id
   where d.business_id = b and d.id = doc.id;
  -- the balances the entry touched, as they stand now: one for each key of its lines, found by the balances' index (M6,
  -- task 8a; the gate listed every balance of each account the entry named)
  select coalesce(pg_catalog.jsonb_agg(x.balance order by x.account_code, x.sku nulls first, x.currency nulls first,
                                       x.party_code nulls first), '[]'::jsonb)
    into touched
    from (select a.code as account_code, v.sku, k.currency, p.code as party_code,
                 case when k.variant_id is not null then
                   pg_catalog.jsonb_build_object('account', a.code, 'sku', v.sku, 'quantity', k.quantity_posted::text,
                     'pending_out', k.quantity_pending_out::text,
                     'available', (k.quantity_posted - k.quantity_pending_out)::text)
                 else
                   pg_catalog.jsonb_build_object('account', a.code, 'currency', k.currency, 'amount_minor', k.amount_posted_minor,
                     'pending_out_minor', k.amount_pending_out_minor,
                     'available_minor', k.amount_posted_minor - k.amount_pending_out_minor)
                 end
                 || case when p.code is not null then pg_catalog.jsonb_build_object('party', p.code) else '{}'::jsonb end as balance
            from (select distinct l.account_id, l.variant_id, l.currency, l.party_id from pg_temp.entry_lines_m2 l) l
            join kernel.balance k on k.business_id = b and k.account_id = l.account_id
             and coalesce(k.variant_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(l.variant_id, '00000000-0000-0000-0000-000000000000'::uuid)
             and coalesce(k.currency, '') = coalesce(l.currency, '')
             and coalesce(k.party_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(l.party_id, '00000000-0000-0000-0000-000000000000'::uuid)
            join kernel.account a on a.business_id = k.business_id and a.id = k.account_id
            left join kernel.item_variant v on v.business_id = k.business_id and v.id = k.variant_id
            left join kernel.party p on p.business_id = k.business_id and p.id = k.party_id) x;
  -- the lines that valued a variant, as written: a record function keeps a sale line's cost for its refund
  select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', t.values_sku, 'quantity', t.values_quantity::text,
           'amount_minor', t.amount_minor) order by t.line_no)
    into valued_lines from pg_temp.entry_lines_m2 t where t.values_variant_id is not null;
  return pg_catalog.jsonb_build_object('entry_id', entry_id, 'lines', n,
    'phase', case when is_pending then 'pending' else 'posted' end, 'document', doc.number, 'unit', unit_code,
    'balances', touched)
    || case when valued_lines is null then '{}'::jsonb else pg_catalog.jsonb_build_object('valued', valued_lines) end;
end;
$$;

-- Which of these variants never had a cost: no receipt and no opening of theirs was ever valued.
create function kernel.never_costed(skus text[]) returns text[]
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.array_agg(v.sku order by v.sku), '{}')
    from kernel.item_variant v join kernel.valuation x on x.business_id = v.business_id and x.variant_id = v.id
   where v.business_id = foundation.current_business() and x.amount_minor = 0 and x.last_receipt_cost_minor is null
     and pg_catalog.upper(v.sku) in (select pg_catalog.upper(s) from pg_catalog.unnest(skus) s)
$$;
revoke all on function kernel.never_costed(text[]) from public;
grant execute on function kernel.never_costed(text[]) to ledger_app;

-- How many units of a variant were sold at no cost, less those given back or undone: of the entries given units see.
create function kernel.sold_at_no_cost(variant uuid, every boolean) returns numeric
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(-pg_catalog.sum(l.values_quantity), 0)
    from kernel.entry_line l join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
    join kernel.document d on d.business_id = e.business_id and d.id = e.document_id
   where l.business_id = foundation.current_business() and l.values_variant_id = variant and l.amount_minor = 0
     and e.phase = 'posted' and d.doc_type in ('sale', 'invoice', 'refund')
     and (every or e.org_unit_id is null or coalesce(foundation.sees_unit(e.org_unit_id), false))
$$;
revoke all on function kernel.sold_at_no_cost(uuid, boolean) from public;

-- An opening that gave goods a cost where they stood moved none of them: its reversal would take their cost and leave the
-- goods. Refused here in words, with the way out; anything else is left to the reversal itself, a wrong name too.
create function kernel.may_be_reversed(reversal jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  ev uuid;
  sku text;
begin
  select e.id into ev from kernel.event e
   where e.business_id = b and (e.id::text = reversal ->> 'event' or e.idempotency_key = reversal ->> 'event')
   order by e.seq limit 1;
  if ev is null or not coalesce(kernel.event_in_reach(ev), false) then
    return reversal;
  end if;
  select v.sku into sku
    from (select coalesce(l.values_variant_id, l.variant_id) as variant_id,
                 coalesce(pg_catalog.sum(l.values_quantity), 0) as valued,
                 coalesce(pg_catalog.sum(l.quantity) filter (where a.kind = 'quantity'), 0) as crossed
            from kernel.entry e join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
            join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
           where e.business_id = b and e.event_id = ev and e.phase = 'posted'
             and coalesce(l.values_variant_id, l.variant_id) is not null
           group by 1) x
    join kernel.item_variant v on v.business_id = b and v.id = x.variant_id
   where x.valued <> x.crossed and x.valued <> 0
   order by v.sku limit 1;
  if sku is not null then
    perform kernel.refuse('stock.open-not-reversed', pg_catalog.jsonb_build_object('sku', sku),
      pg_catalog.format('%s was there before it was given its cost: a reversal would take the cost and leave the goods. Before '
                        'any is sold: tql stock adjust --reason lost for all of them, tql stock receive at the right cost, and '
                        'one journal for the difference (the operator notes, "The stock of the first day")', sku));
  end if;
  return reversal;
end;
$$;
revoke all on function kernel.may_be_reversed(jsonb) from public;
grant execute on function kernel.may_be_reversed(jsonb) to ledger_app;
