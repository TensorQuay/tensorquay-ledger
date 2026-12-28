-- What was sold before its delivery was entered costs on the day it was sold (milestone M8).
--
-- Where a place may go below zero, goods are sold beyond what the books have, at the cost known then. The delivery that covers them
-- settles the difference, until now inside its own entry and so on its own day: a delivery of 31 January, entered in February, put into
-- January the cost of goods that were sold on 1 February. Now it stands on the later of the two days, the delivery's and the sale's.
-- The sum of it is what it was, to the cent, and so is the valuation.

-- How much of what a delivery settles belongs to later days than its own, one part for each day of the business, at the last moment of that
-- day at which some went out. The units still without their cost are the last `below` that went out; a delivery covers the first of those,
-- so a second line, or the next delivery, goes on where this one ends. What was undone, or given back and put on the shelf, counts for
-- nothing. The parts are rounded as a running sum, so they add up; what isn't here stays on the delivery's day.
create function kernel.settle_days(variant uuid, below numeric, came_in numeric, amount bigint, came timestamptz)
returns table (at timestamptz, amount_minor bigint)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with b as (select x.id, x.time_zone, least($2, $3) as covered from foundation.business x where x.id = foundation.current_business()),
  days as (
    select (m.at at time zone b.time_zone)::date as day, pg_catalog.max(m.at) as last, -pg_catalog.sum(l.values_quantity) as q
      from b
      join kernel.entry_line l on l.business_id = b.id and l.values_variant_id = $1
      join kernel.entry e on e.business_id = b.id and e.id = l.entry_id and e.phase = 'posted' and e.reverses_entry_id is null
      -- what a refund put back on the shelf is taken off the day of its sale
      left join kernel.document_link k on k.business_id = b.id and k.from_document_id = e.document_id and k.kind = 'refund_of'
                                      and l.values_quantity > 0
      left join kernel.document o on o.business_id = b.id and o.id = k.to_document_id
      cross join lateral (select case when l.values_quantity < 0 then e.effective_at else o.effective_at end as at) m
     where m.at > $5 and (m.at at time zone b.time_zone)::date > ($5 at time zone b.time_zone)::date
       and not exists (select 1 from kernel.entry r where r.business_id = b.id and r.reverses_entry_id = e.id)
     group by 1),
  back as (
    select d.last, d.q, pg_catalog.sum(d.q) over (order by d.day desc) as upto from days d),
  -- of the units reached going back, how many this delivery covers: with the day, and before it
  reached as (
    select k.last, b.covered, greatest(least(k.upto - ($2 - b.covered), b.covered), 0) as with_it,
           greatest(least(k.upto - k.q - ($2 - b.covered), b.covered), 0) as before_it
      from back k cross join b where b.covered > 0),
  parts as (
    select r.last, pg_catalog.round($4 * r.with_it / r.covered) - pg_catalog.round($4 * r.before_it / r.covered) as part
      from reached r)
  select p.last, p.part::bigint from parts p where p.part <> 0 order by p.last
$$;
revoke all on function kernel.settle_days(uuid, numeric, numeric, bigint, timestamptz) from public;

-- 0011's: an entry without a paper stands in the unit of what it takes back, or of the entry before it in its event, not in the root.
create or replace function kernel.entry_takes_its_unit() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  new.org_unit_id := coalesce(
    (select d.org_unit_id from kernel.document d where d.business_id = new.business_id and d.id = new.document_id),
    (select e.org_unit_id from kernel.entry e where e.business_id = new.business_id and e.id = new.reverses_entry_id),
    (select e.org_unit_id from kernel.entry e where e.business_id = new.business_id and e.event_id = new.event_id
      order by e.id desc limit 1),
    kernel.root_unit(new.business_id));
  return new;
end;
$$;

-- 0076's, with entries of their own for what is settled on a later day.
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
  part record;
  later bigint;
  own_lines integer;
  settling_id uuid;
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
    kind text, values_variant_id uuid, values_sku text, values_quantity numeric(28, 4), values_how text, cost_account_id uuid,
    settles_at timestamptz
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
        -- a line that settles a cost moves no units, and nor does what takes it back
        if vq is null or (vq = 0 and not entry ? 'reverses_entry_id') then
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
    later := 0;
    update pg_temp.entry_lines_m2 t set amount_minor = (priced ->> 'amount_minor')::bigint where t.line_no = vl.line_no;
    if (priced ->> 'cost_minor')::bigint <> 0 then
      select a.id, a.code, a.allow_negative, a.currency into cost_acc
        from kernel.account a where a.business_id = b and a.id = vl.cost_account_id;
      if cost_acc.currency is distinct from vl.currency then
        perform kernel.invalid(pg_catalog.format('%s holds %s, not %s: it cannot take the cost of %s',
                                                 cost_acc.code, cost_acc.currency, vl.currency, vl.values_sku));
      end if;
      -- a receipt has a cost here only where it covered units below zero: any other asks for no sales
      if vl.values_how = 'receipt' then
        -- what was sold after these goods came, and before they were entered, is settled on the day it was sold: the goods
        -- keep that part here, and an entry of that day takes it to the cost account
        for part in
          select * from kernel.settle_days(vl.values_variant_id,
            (select vl.values_quantity - v.on_hand from pg_temp.valuation_book v where v.variant_id = vl.values_variant_id),
            vl.values_quantity, (priced ->> 'cost_minor')::bigint, effective)
        loop
          later := later + part.amount_minor;
          insert into pg_temp.entry_lines_m2 (line_no, account_id, account_code, allow_negative, amount_minor, currency, dims,
                                              kind, values_variant_id, values_sku, values_quantity, settles_at)
          values (n + 1, vl.account_id, vl.account_code, vl.allow_negative, -part.amount_minor, vl.currency, vl.dims, 'money',
                  vl.values_variant_id, vl.values_sku, 0, part.at),
                 (n + 2, cost_acc.id, cost_acc.code, cost_acc.allow_negative, part.amount_minor, vl.currency, vl.dims, 'money',
                  null, null, null, part.at);
          n := n + 2;
        end loop;
        update pg_temp.entry_lines_m2 t set amount_minor = t.amount_minor + later where t.line_no = vl.line_no;
      end if;
      if (priced ->> 'cost_minor')::bigint <> later then
        n := n + 1;
        insert into pg_temp.entry_lines_m2 (line_no, account_id, account_code, allow_negative, amount_minor, currency, dims,
                                            kind)
        values (n, cost_acc.id, cost_acc.code, cost_acc.allow_negative, (priced ->> 'cost_minor')::bigint - later, vl.currency,
                vl.dims, 'money');
      end if;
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
  select b, entry_id, pg_catalog.row_number() over (order by l.line_no), l.account_id, l.variant_id, l.quantity, l.amount_minor,
         l.currency, l.party_id, l.dims, l.values_variant_id, l.values_quantity
    from pg_temp.entry_lines_m2 l where l.settles_at is null;
  get diagnostics own_lines = row_count;
  -- what settles on days of its own: an entry for each, of this event and without a paper. A paper's money entries are read as
  -- one each: with it, the tax of the delivery would stand in the return again
  for part in select distinct t.settles_at as at from pg_temp.entry_lines_m2 t where t.settles_at is not null order by 1 loop
    insert into kernel.entry (business_id, event_id, kind, phase, effective_at, document_id)
    values (b, ev, 'money', 'posted', part.at, null) returning id into settling_id;
    insert into kernel.entry_line (business_id, entry_id, line_no, account_id, amount_minor, currency, dims, values_variant_id,
                                   values_quantity)
    select b, settling_id, pg_catalog.row_number() over (order by l.line_no), l.account_id, l.amount_minor, l.currency, l.dims,
           l.values_variant_id, l.values_quantity
      from pg_temp.entry_lines_m2 l where l.settles_at = part.at;
  end loop;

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
    into valued_lines from pg_temp.entry_lines_m2 t where t.values_variant_id is not null and t.settles_at is null;
  return pg_catalog.jsonb_build_object('entry_id', entry_id, 'lines', own_lines,
    'phase', case when is_pending then 'pending' else 'posted' end, 'document', doc.number, 'unit', unit_code,
    'balances', touched)
    || case when valued_lines is null then '{}'::jsonb else pg_catalog.jsonb_build_object('valued', valued_lines) end;
end;
$$;
