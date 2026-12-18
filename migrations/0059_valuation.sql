-- M8, task 2b: stock valued at average cost in the kernel (decision 0016), with the lock order's first step (design
-- m8-shop-track.md, section 4.4; section 16 for this task in detail).
--
-- - kernel.account gains valued_by_variant and cost_account_id: a money account that values stock, by variant, and the
--   account a cost goes to. kernel.entry_line gains values_variant_id and values_quantity: a money line names the
--   variant and the units its amount values. kernel.valuation: one row per variant, the amount it is valued at.
-- - kernel.lock_valuations(skus): step 1 of the lock order, by variant id, before any entry of the event. The event's
--   book (pg_temp.valuation_book) keeps each variant as it stood, then as the event's valued lines move it.
-- - kernel.value_line: the figures of the answer key's book (ledger-sim, task 1a). A receipt and a restock add,
--   covering units below zero first; at cost, the kernel works the amount out; a reversing line moves the book by
--   what it carries. Only a receipt sets the last receipt's cost.
-- - kernel.write_entry (0055's): the lines that value a variant, the account flag, the cost account's line the kernel
--   adds (or the one a line names in values.cost_account: a loss goes to stock losses), and, in a business that values
--   its stock, the lock a posted crossing of the boundary needs.
-- - kernel.post_entry (0055's): refuses a line that values a variant; only the kernel's record functions value one.
-- - kernel.append_event (0023's): the units the valued lines moved must be the units that crossed, and the result
--   gains `valuation` before the event is hashed.
-- - kernel.reverse_event (0044's): every entry of the event (it reversed only the first; a stock or sales event writes
--   two), under one valuation lock, each valued line carrying its variant and units back, not costed again.
-- - kernel.reconcile (0032's): a valuation that is not the sum of its posted valued lines is figure `valuation`.
-- Nothing new is granted to ledger_app: lock_valuations and value_line are the kernel's own.

-- ---------------------------------------------------------------- the tables

alter table kernel.account
  add column valued_by_variant boolean not null default false,
  add column cost_account_id uuid,
  add foreign key (business_id, cost_account_id) references kernel.account (business_id, id),
  -- an account that values stock is a money account, with the account its costs go to
  add constraint account_values_with_a_cost_account
    check (not valued_by_variant or (kind = 'money' and cost_account_id is not null));

alter table kernel.entry_line
  add column values_variant_id uuid,
  add column values_quantity numeric(28, 4),
  add foreign key (business_id, values_variant_id) references kernel.item_variant (business_id, id),
  -- a line values a variant with a number of its units, and only a money line does
  add constraint entry_line_values_units check ((values_variant_id is null) = (values_quantity is null)),
  add constraint entry_line_values_on_money check (values_variant_id is null or variant_id is null);
create index entry_line_values on kernel.entry_line (business_id, values_variant_id) where values_variant_id is not null;

create table kernel.valuation (
  business_id              uuid not null references foundation.business (id),
  variant_id               uuid not null,
  account_id               uuid not null,
  currency                 text not null check (currency ~ '^[A-Z]{3}$'),
  amount_minor             bigint not null default 0,
  last_receipt_cost_minor  bigint,
  below_zero_cost_minor    bigint,
  version                  bigint not null default 1 check (version > 0),
  updated_event_id         uuid not null,
  primary key (business_id, variant_id),
  foreign key (business_id, variant_id) references kernel.item_variant (business_id, id),
  foreign key (business_id, account_id) references kernel.account (business_id, id),
  foreign key (business_id, updated_event_id) references kernel.event (business_id, id)
    deferrable initially deferred
);
alter table kernel.valuation enable row level security;
create policy valuation_of_business on kernel.valuation for select to ledger_app
  using (foundation.session_business_is(business_id));

-- ---------------------------------------------------------------- kernel.lock_valuations

create function kernel.lock_valuations(skus jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  valued kernel.account;
  unknown text;
  held uuid;
  held_sku text;
  w record;
  x kernel.valuation;
  q numeric(28, 4);
  answer jsonb := '[]'::jsonb;
begin
  if pg_catalog.jsonb_typeof(skus) is distinct from 'array' or pg_catalog.jsonb_array_length(skus) = 0 then
    perform kernel.invalid('lock_valuations takes a list of SKUs');
  end if;
  select a.* into valued from kernel.account a where a.business_id = b and a.valued_by_variant order by a.code limit 1;
  if not found then
    perform kernel.invalid('no account of this business values its stock: there is no valuation to lock');
  end if;
  select s.sku_in into unknown
    from pg_catalog.jsonb_array_elements_text(skus) s(sku_in)
   where not exists (select 1 from kernel.item_variant v
                      where v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(s.sku_in))
   limit 1;
  if found then
    perform kernel.invalid(pg_catalog.format('the sku %s does not exist', unknown));
  end if;
  create temporary table if not exists pg_temp.valuation_book (
    variant_id uuid primary key, sku text, account_id uuid, currency text,
    on_hand numeric(28, 4), amount bigint, last_receipt bigint, below_zero bigint,
    on_hand_before numeric(28, 4), amount_before bigint, unit_cost bigint,
    valued_units numeric(28, 4) not null default 0, crossed_units numeric(28, 4) not null default 0,
    valued_lines integer not null default 0
  ) on commit drop;
  -- the variants this event holds: one that sorts before them would take the locks out of order
  select k.variant_id, k.sku into held, held_sku from pg_temp.valuation_book k order by k.variant_id desc limit 1;
  for w in
    select distinct v.id, v.sku
      from pg_catalog.jsonb_array_elements_text(skus) s(sku_in)
      join kernel.item_variant v on v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(s.sku_in)
     where not exists (select 1 from pg_temp.valuation_book k where k.variant_id = v.id)
     order by v.id
  loop
    if held is not null and w.id < held then
      perform kernel.invalid(pg_catalog.format(
        'the valuation of %s is locked after that of %s in this event: an event locks its valuations in one order',
        w.sku, held_sku));
    end if;
    insert into kernel.valuation (business_id, variant_id, account_id, currency, updated_event_id)
    values (b, w.id, valued.id, valued.currency, ev)
    on conflict (business_id, variant_id) do nothing;
    select * into x from kernel.valuation k where k.business_id = b and k.variant_id = w.id for update;
    select coalesce(pg_catalog.sum(k.quantity_posted), 0) into q
      from kernel.balance k join kernel.account a on a.business_id = k.business_id and a.id = k.account_id
     where k.business_id = b and k.variant_id = w.id and a.kind = 'quantity';
    insert into pg_temp.valuation_book (variant_id, sku, account_id, currency, on_hand, amount, last_receipt, below_zero,
                                        on_hand_before, amount_before)
    values (w.id, w.sku, x.account_id, x.currency, q, x.amount_minor, x.last_receipt_cost_minor, x.below_zero_cost_minor,
            q, x.amount_minor);
    answer := answer || pg_catalog.jsonb_build_array(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
      'sku', w.sku, 'on_hand', q::text, 'amount_minor', x.amount_minor,
      'average_minor', case when q > 0 then pg_catalog.round(x.amount_minor::numeric / q)::bigint end)));
  end loop;
  return answer;
end;
$$;

-- ---------------------------------------------------------------- kernel.value_line

-- One valued line moves the event's book: how is receipt, restock, cost or reversal. It answers the line's amount
-- and what goes on the cost account's line (zero: no line).
create function kernel.value_line(variant uuid, sku text, account uuid, units numeric, amount bigint, how text)
returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  k record;
  line_amount bigint;
  to_cost bigint := 0;
  average bigint;
  unit bigint;
  covered numeric(28, 4);
  beyond numeric(28, 4);
  held boolean := false;
begin
  if pg_catalog.to_regclass('pg_temp.valuation_book') is not null then
    select * into k from pg_temp.valuation_book v where v.variant_id = variant;
    held := found;
  end if;
  if not held then
    perform kernel.refuse('valuation.not-locked', pg_catalog.jsonb_build_object('sku', sku),
      pg_catalog.format('%s is valued without its valuation lock: the kernel''s record functions take it first', sku));
  end if;
  if k.account_id <> account then
    perform kernel.invalid(pg_catalog.format('%s is valued in another account', sku));
  end if;
  if how = 'cost' then
    -- at cost: the average of what is on hand; the last units take the remainder; at nothing on hand, the last
    -- receipt's cost; below zero, the cost units below zero were sold at
    units := -units;
    if k.on_hand > 0 then
      average := pg_catalog.round(k.amount::numeric / k.on_hand)::bigint;
      unit := average;
      if units < k.on_hand then
        line_amount := pg_catalog.round(average * units)::bigint;
      else
        beyond := units - k.on_hand;
        if beyond > 0 then
          k.below_zero := average;
        end if;
        line_amount := k.amount + pg_catalog.round(average * beyond)::bigint;
      end if;
    else
      unit := case when k.on_hand < 0 then k.below_zero else k.last_receipt end;
      if unit is null then
        perform kernel.invalid(pg_catalog.format('%s has no cost yet: none was ever received', sku));
      end if;
      k.below_zero := unit;
      line_amount := pg_catalog.round(unit * units)::bigint;
    end if;
    k.on_hand := k.on_hand - units;
    k.amount := k.amount - line_amount;
    k.unit_cost := unit;
    to_cost := line_amount;
    line_amount := -line_amount;
    k.valued_units := k.valued_units - units;
  elsif how in ('receipt', 'restock') then
    -- units below zero are covered first: their share of the amount, less what they were sold at, is cost of goods
    if k.on_hand < 0 then
      covered := least(units, -k.on_hand);
      to_cost := pg_catalog.round(amount::numeric * covered / units)::bigint
                 - pg_catalog.round(coalesce(k.below_zero, 0) * covered)::bigint;
    end if;
    k.on_hand := k.on_hand + units;
    k.amount := k.amount + amount - to_cost;
    if k.on_hand >= 0 then
      k.below_zero := null;
    end if;
    if how = 'receipt' then
      k.last_receipt := pg_catalog.round(amount::numeric / units)::bigint;
      k.unit_cost := coalesce(k.unit_cost, k.last_receipt);
    end if;
    line_amount := amount - to_cost;
    k.valued_units := k.valued_units + units;
  elsif how = 'reversal' then
    -- a reversing line takes back what its line moved, not costed again
    k.on_hand := k.on_hand + units;
    k.amount := k.amount + amount;
    if k.on_hand >= 0 then
      k.below_zero := null;
    elsif k.below_zero is null then
      k.below_zero := k.last_receipt;
    end if;
    line_amount := amount;
    k.valued_units := k.valued_units + units;
  else
    perform kernel.invalid(pg_catalog.format('%s: a valued line is a receipt, a restock, at cost or a reversal', sku));
  end if;
  update pg_temp.valuation_book v
     set on_hand = k.on_hand, amount = k.amount, last_receipt = k.last_receipt, below_zero = k.below_zero,
         unit_cost = k.unit_cost, valued_units = k.valued_units, valued_lines = v.valued_lines + 1
   where v.variant_id = variant;
  update kernel.valuation x
     set amount_minor = k.amount, last_receipt_cost_minor = k.last_receipt, below_zero_cost_minor = k.below_zero,
         version = x.version + 1, updated_event_id = ev
   where x.business_id = b and x.variant_id = variant;
  return pg_catalog.jsonb_build_object('amount_minor', line_amount, 'cost_minor', to_cost);
end;
$$;

-- ---------------------------------------------------------------- kernel.write_entry: 0055's, with the lines that value a variant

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
      elsif m is null or m = 0 then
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
  if n < 2 then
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

-- ---------------------------------------------------------------- kernel.post_entry: 0055's, refusing a valued line

create or replace function kernel.post_entry(entry jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  -- a line that values a variant is the kernel's record functions' to write (M8, task 2b)
  if pg_catalog.jsonb_typeof(entry -> 'lines') = 'array'
     and exists (select 1 from pg_catalog.jsonb_array_elements(entry -> 'lines') x where x ? 'values') then
    perform kernel.invalid(
      'a line that values stock is written by the kernel''s record functions (stock, sales), not posted as an entry');
  end if;
  -- only kernel.reverse_event may write an entry that reverses another, and only the kernel puts one under a document
  return kernel.write_entry(entry - 'reverses_entry_id' - 'document_id', null);
end;
$$;

-- ---------------------------------------------------------------- kernel.append_event: 0023's, with the event's valuation

create or replace function kernel.append_event(event jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  actor uuid;
  for_whom uuid;
  approver uuid;
  key text := event ->> 'idempotency_key';
  next_seq bigint;
  prev bytea;
  h bytea;
  k record;
  valued jsonb;
begin
  if pg_catalog.current_setting('ledger.event_written', true) = 'yes' then
    perform kernel.refuse('event.one-per-transaction', pg_catalog.jsonb_build_object('event_id', ev),
      'a transaction writes one event');
  end if;
  if key is null or event ->> 'command' is null or event ->> 'correlation_id' is null then
    perform kernel.invalid('an event needs a command, an idempotency key and a correlation id');
  end if;
  select a.id into actor from foundation.actor a where a.business_id = b and a.code = event ->> 'actor';
  if not found then
    perform kernel.invalid(pg_catalog.format('the actor %s does not exist', coalesce(event ->> 'actor', '(none)')));
  end if;
  -- the person an agent acted for (M3, task 4)
  if event ->> 'on_behalf_of' is not null then
    select a.id into for_whom from foundation.actor a where a.business_id = b and a.code = event ->> 'on_behalf_of';
    if not found then
      perform kernel.invalid(pg_catalog.format('the actor %s does not exist', event ->> 'on_behalf_of'));
    end if;
  end if;
  -- who approved a held command, on its own event (M4, task 5)
  if event ->> 'approved_by' is not null then
    select a.id into approver from foundation.actor a where a.business_id = b and a.code = event ->> 'approved_by';
    if not found then
      perform kernel.invalid(pg_catalog.format('the actor %s does not exist', event ->> 'approved_by'));
    end if;
  end if;
  if exists (select 1 from kernel.event e where e.business_id = b and e.idempotency_key = key) then
    perform kernel.refuse('event.key-unique', pg_catalog.jsonb_build_object('idempotency_key', key),
      pg_catalog.format('the key %s is already used', key));
  end if;

  -- the event's valuation (M8, task 2b): for each variant it locked, the units its valued lines moved are the units
  -- that crossed the boundary; the result names, per variant valued, what it stood at, the unit cost and what it is now
  if pg_catalog.to_regclass('pg_temp.valuation_book') is not null then
    for k in select * from pg_temp.valuation_book v order by v.variant_id loop
      if k.valued_units <> k.crossed_units then
        perform kernel.refuse('valuation.units-agree',
          pg_catalog.jsonb_build_object('sku', k.sku, 'valued', k.valued_units::text, 'crossed', k.crossed_units::text),
          pg_catalog.format('%s: the valued lines move %s units and the quantity lines %s across the boundary: they agree',
                            k.sku, k.valued_units, k.crossed_units));
      end if;
    end loop;
    select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', v.sku, 'on_hand_before', v.on_hand_before::text,
             'amount_before_minor', v.amount_before, 'unit_cost_minor', v.unit_cost, 'amount_after_minor', v.amount)
             order by v.sku)
      into valued from pg_temp.valuation_book v where v.valued_lines > 0;
    if valued is not null then
      event := pg_catalog.jsonb_set(event, '{result}',
                 coalesce(event -> 'result', '{}'::jsonb) || pg_catalog.jsonb_build_object('valuation', valued));
    end if;
    delete from pg_temp.valuation_book;
  end if;

  -- one writer at a time per business takes the next number, so the numbers have no gaps and the chain no fork
  perform pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended(b::text, 726500118));
  select e.seq, e.hash into next_seq, prev
    from kernel.event e where e.business_id = b order by e.seq desc limit 1;
  next_seq := coalesce(next_seq, 0) + 1;
  -- SHA-512 from this migration on (decision 0009); the label is part of what is hashed, so it cannot be changed later
  h := pg_catalog.sha512(pg_catalog.convert_to(
         coalesce(pg_catalog.encode(prev, 'hex'), '') || '|' || next_seq || '|' || ev || '|' || (event ->> 'command') || '|'
         || coalesce(event -> 'inputs', 'null'::jsonb)::text || '|' || coalesce(event -> 'result', 'null'::jsonb)::text || '|'
         || actor || '|' || key || coalesce('|' || for_whom, '') || coalesce('|approved:' || approver, '') || '|alg:sha512',
         'UTF8'));

  begin
    insert into kernel.event (business_id, seq, id, command, inputs, result, actor_id, reason, source,
                              idempotency_key, correlation_id, prev_hash, hash, inputs_digest, reverses_event_id, on_behalf_of,
                              approved_by, hash_alg)
    values (b, next_seq, ev, event ->> 'command', coalesce(event -> 'inputs', '{}'::jsonb), coalesce(event -> 'result', '{}'::jsonb),
            actor, event ->> 'reason', event -> 'source', key, event ->> 'correlation_id', prev, h,
            event ->> 'inputs_digest', nullif(pg_catalog.current_setting('ledger.reverses_event_id', true), '')::uuid, for_whom,
            approver, 'sha512');
  exception when check_violation then
    perform kernel.invalid('the event is not well formed');
  end;
  perform pg_catalog.set_config('ledger.event_written', 'yes', true);
  return pg_catalog.jsonb_build_object('id', ev, 'seq', next_seq, 'hash', pg_catalog.encode(h, 'hex'));
end;
$$;

-- ---------------------------------------------------------------- kernel.reverse_event: 0044's, every entry, valued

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
  entries uuid[];
  o kernel.entry;
  done text;
  lines jsonb;
  skus jsonb;
  written jsonb;
  first_written jsonb;
  doc uuid;
  doc_number text;
  first_number text;
begin
  select v.id into first_event from kernel.event v where v.business_id = b and v.idempotency_key = key;
  if first_event is null then
    perform kernel.invalid(pg_catalog.format('there is no event %s', key));
  end if;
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
                                                                'effective_at', reversal -> 'effective_at'), null);
    first_written := coalesce(first_written, written);
  end loop;
  -- each document of the event once, in the order of its first entry
  for doc in
    select e.document_id
      from kernel.entry e join pg_catalog.unnest(entries) with ordinality u(id, n) on u.id = e.id
     where e.business_id = b
     group by e.document_id order by pg_catalog.min(u.n)
  loop
    doc_number := kernel.move_document(doc, 'reversed', true);
    first_number := coalesce(first_number, doc_number);
  end loop;
  -- the event written last in this transaction points to the first
  perform pg_catalog.set_config('ledger.reverses_event_id', first_event::text, true);
  return pg_catalog.jsonb_build_object('reversed', key, 'entry_id', first_written -> 'entry_id', 'document', first_number);
end;
$$;

-- ---------------------------------------------------------------- kernel.reconcile: 0032's, with figure valuation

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
     where x.business_id = b and x.amount_minor <> coalesce(v.m, 0))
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
$$;
