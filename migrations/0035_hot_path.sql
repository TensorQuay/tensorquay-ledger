-- M6, task 8a: what grew with the shop (design m6-foundation-exit.md, "Task 8a in detail"). Task 8's capped run of a busy
-- shop (20,000 variants) found a sale's work growing with the size of the shop. This migration:
--   - finds a balance by an index: the balance's key with its empty parts written as a value (the unique key stays);
--   - finds a variant by its index (upper(sku)), and still by the SKU exactly, in the state token's reads;
--   - evaluates the current event once in units_written, so that its comparisons use an index;
--   - indexes the document statuses by event;
--   - verifies the chain in parts (kernel.verify_chain_part), each part a statement of its own; kernel.verify_chain
--     stays, as every part in one statement.
-- The functions replaced are the latest of each: write_entry (0012), lock_versions (0018), resolve_hold (0008) and
-- units_written (0015); each is as it was but for its lookups.

create index balance_lookup on kernel.balance (business_id, account_id,
  coalesce(variant_id, '00000000-0000-0000-0000-000000000000'::uuid), coalesce(currency, ''),
  coalesce(party_id, '00000000-0000-0000-0000-000000000000'::uuid));

create index document_status_event_key on kernel.document_status (business_id, event_id);

-- kernel.write_entry, from 0012_dimensions.sql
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
  if pg_catalog.jsonb_typeof(entry -> 'lines') is distinct from 'array'
     or pg_catalog.jsonb_array_length(entry -> 'lines') < 2 then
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
    party_id uuid, party_code text, dims jsonb
  ) on commit drop;
  delete from pg_temp.entry_lines_m2;

  for line in select * from pg_catalog.jsonb_array_elements(entry -> 'lines') loop
    n := n + 1;
    select a.id, a.code, a.kind, a.currency, a.allow_negative into acc
      from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(line ->> 'account');
    if not found then
      perform kernel.invalid(pg_catalog.format('line %s: the account %s does not exist', n, coalesce(line ->> 'account', '(none)')));
    end if;
    vid := null; q := null; m := null; cur := null; pid := null;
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
      begin
        m := (line ->> 'amount_minor')::bigint;
      exception when others then
        perform kernel.invalid(pg_catalog.format('line %s: %s is not an amount', n, line ->> 'amount_minor'));
      end;
      cur := line ->> 'currency';
      if m is null or m = 0 then
        perform kernel.invalid(pg_catalog.format('line %s: a money line moves something', n));
      end if;
      if cur is distinct from acc.currency then
        perform kernel.invalid(pg_catalog.format('line %s: %s holds %s, not %s', n, acc.code, acc.currency, coalesce(cur, '(none)')));
      end if;
    end if;
    insert into pg_temp.entry_lines_m2
    values (n, acc.id, acc.code, acc.allow_negative, vid, line ->> 'sku', q, m, cur, pid, line ->> 'party', line_dims);
  end loop;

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

  -- every journal is a document: a new one takes the next number; the post of a hold belongs to the hold's document
  if entry ? 'reverses_entry_id' then
    -- a reversal: under the document of the entry it reverses (only kernel.reverse_event sets this; post_entry strips it)
    select d.id, d.number into doc from kernel.entry o join kernel.document d on d.business_id = o.business_id and d.id = o.document_id
     where o.business_id = b and o.id = (entry ->> 'reverses_entry_id')::uuid;
  elsif resolves is null then
    perform kernel.check_dims(effective);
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
                                 dims)
  select b, entry_id, l.line_no, l.account_id, l.variant_id, l.quantity, l.amount_minor, l.currency, l.party_id, l.dims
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
  return pg_catalog.jsonb_build_object('entry_id', entry_id, 'lines', n,
    'phase', case when is_pending then 'pending' else 'posted' end, 'document', doc.number, 'unit', unit_code,
    'balances', touched);
end;
$$;

-- kernel.lock_versions, from 0018_state_token.sql
create or replace function kernel.lock_versions(reads jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  out jsonb := '{}'::jsonb;
  r record;
  v bigint;
begin
  if b is null then
    perform kernel.refuse('session.no-business', '{}'::jsonb, 'no business is set for this transaction');
  end if;
  for r in
    -- each name looked up on its own, by its index: a join over the list chose to read every variant (M6, task 8a)
    select k.key, k.account_id, k.variant_id, k.currency, k.party_id from (
      select e.value ->> 'key' as key,
             (select a.id from kernel.account a
               where a.business_id = b and upper(a.code) = upper(e.value ->> 'account')) as account_id,
             (select x.id from kernel.item_variant x
               where x.business_id = b and pg_catalog.upper(x.sku) = pg_catalog.upper(e.value ->> 'sku')
                 and x.sku = e.value ->> 'sku') as variant_id,
             upper(e.value ->> 'currency') as currency,
             (select p.id from kernel.party p
               where p.business_id = b and upper(p.code) = upper(e.value ->> 'party')) as party_id
        from pg_catalog.jsonb_array_elements(coalesce(reads -> 'balances', '[]'::jsonb)) e) k
     order by k.account_id, k.variant_id nulls first, k.currency nulls first, k.party_id nulls first
  loop
    v := null;
    if r.account_id is not null then
      select k.version into v from kernel.balance k
       where k.business_id = b and k.account_id = r.account_id and coalesce(k.variant_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(r.variant_id, '00000000-0000-0000-0000-000000000000'::uuid)
         and coalesce(k.currency, '') = coalesce(r.currency, '')
         and coalesce(k.party_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(r.party_id, '00000000-0000-0000-0000-000000000000'::uuid)
         for update;
    end if;
    out := out || pg_catalog.jsonb_build_object(r.key, coalesce(v, 0));
  end loop;
  for r in
    select e.value ->> 'key' as key, e.value ->> 'kind' as kind, e.value ->> 'code' as code
      from pg_catalog.jsonb_array_elements(coalesce(reads -> 'records', '[]'::jsonb)) e
     order by e.value ->> 'kind', upper(e.value ->> 'code')
  loop
    v := null;
    if r.kind = 'party' then
      perform 1 from kernel.party p where p.business_id = b and upper(p.code) = upper(r.code) for update;
      select pg_catalog.max(pv.version) into v from kernel.party_version pv
        join kernel.party p on p.business_id = pv.business_id and p.id = pv.party_id
       where p.business_id = b and upper(p.code) = upper(r.code);
    elsif r.kind = 'item' then
      perform 1 from kernel.item i where i.business_id = b and upper(i.code) = upper(r.code) for update;
      select pg_catalog.max(iv.version) into v from kernel.item_version iv
        join kernel.item i on i.business_id = iv.business_id and i.id = iv.item_id
       where i.business_id = b and upper(i.code) = upper(r.code);
    end if;
    out := out || pg_catalog.jsonb_build_object(r.key, coalesce(v, 0));
  end loop;
  for r in
    select e.value ->> 'key' as key, e.value ->> 'number' as number
      from pg_catalog.jsonb_array_elements(coalesce(reads -> 'documents', '[]'::jsonb)) e
     order by e.value ->> 'number'
  loop
    perform 1 from kernel.document d where d.business_id = b and d.number = r.number for update;
    select pg_catalog.count(*) into v from kernel.document_status s
      join kernel.document d on d.business_id = s.business_id and d.id = s.document_id
     where d.business_id = b and d.number = r.number;
    out := out || pg_catalog.jsonb_build_object(r.key, coalesce(v, 0));
  end loop;
  return out;
end
$$;

-- kernel.resolve_hold, from 0008_documents.sql
create or replace function kernel.resolve_hold(resolution jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  hold_key text := resolution ->> 'hold';
  action text := resolution ->> 'action';
  h kernel.entry;
  done record;
  held_q numeric(28, 4);
  held_m bigint;
  part_q numeric(28, 4);
  part_m bigint;
  uneven boolean;
  lines jsonb;
  posted jsonb;
  void_id uuid;
  doc_number text;
begin
  select e.* into h from kernel.entry e join kernel.event v on v.business_id = e.business_id and v.id = e.event_id
   where e.business_id = b and v.idempotency_key = hold_key
   for update of e;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no hold %s', hold_key));
  end if;
  if h.phase <> 'pending' then
    perform kernel.invalid(pg_catalog.format('%s is not a hold: its entry is %s', hold_key, h.phase));
  end if;
  select r.phase, v.idempotency_key into done
    from kernel.entry r join kernel.event v on v.business_id = r.business_id and v.id = r.event_id
   where r.business_id = b and r.resolves_entry_id = h.id;
  if found then
    perform kernel.refuse('hold.resolved-once',
      pg_catalog.jsonb_build_object('hold', hold_key, 'resolved', case when done.phase = 'posted' then 'posted' else 'voided' end,
        'by', done.idempotency_key),
      pg_catalog.format('the hold %s was already %s, by %s', hold_key,
        case when done.phase = 'posted' then 'posted' else 'voided' end, done.idempotency_key));
  end if;

  if action = 'post' then
    select pg_catalog.max(pg_catalog.abs(l.quantity)), pg_catalog.max(pg_catalog.abs(l.amount_minor)),
           pg_catalog.count(distinct coalesce(pg_catalog.abs(l.quantity)::text, pg_catalog.abs(l.amount_minor)::text)) > 1
      into held_q, held_m, uneven
      from kernel.entry_line l where l.business_id = b and l.entry_id = h.id;
    if resolution ? 'quantity' or resolution ? 'amount_minor' then
      if (resolution ? 'quantity') <> (h.kind = 'quantity') then
        perform kernel.invalid(pg_catalog.format('%s is a %s hold: give %s', hold_key, h.kind,
          case when h.kind = 'quantity' then 'quantity' else 'amount_minor' end));
      end if;
      if uneven then
        perform kernel.invalid(pg_catalog.format(
          'the lines of %s do not all move the same amount: only all of it can be posted', hold_key));
      end if;
      begin
        part_q := (resolution ->> 'quantity')::numeric(28, 4);
        part_m := (resolution ->> 'amount_minor')::bigint;
      exception when others then
        perform kernel.invalid(pg_catalog.format('%s is not an amount to post', coalesce(resolution ->> 'quantity', resolution ->> 'amount_minor')));
      end;
      if coalesce(part_q, part_m) <= 0 or part_q > held_q or part_m > held_m then
        perform kernel.refuse('hold.exceeded',
          pg_catalog.jsonb_build_object('hold', hold_key,
            'held', coalesce(held_q::numeric(28, 4)::text, held_m::text),
            'asked', coalesce(part_q::numeric(28, 4)::text, part_m::text)),
          pg_catalog.format('%s holds %s on each line; %s cannot be posted', hold_key,
            coalesce(held_q::numeric(28, 4)::text, held_m::text), coalesce(part_q::numeric(28, 4)::text, part_m::text)));
      end if;
    end if;
    -- the lines as held, or that much of each, scaled alike
    select pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
             'account', a.code, 'sku', x.sku, 'currency', l.currency,
             'party', p.code,
             'quantity', case when l.quantity is null then null
                         else (pg_catalog.sign(l.quantity) * coalesce(part_q, pg_catalog.abs(l.quantity)))::text end,
             'amount_minor', case when l.amount_minor is null then null
                         else pg_catalog.sign(l.amount_minor)::bigint * coalesce(part_m, pg_catalog.abs(l.amount_minor)) end))
             order by l.line_no)
      into lines
      from kernel.entry_line l
      join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
      left join kernel.item_variant x on x.business_id = l.business_id and x.id = l.variant_id
      left join kernel.party p on p.business_id = l.business_id and p.id = l.party_id
     where l.business_id = b and l.entry_id = h.id;
  end if;

  -- the whole reservation is released first, in the fixed order of the locks, so that a part post can use it
  update kernel.balance k
     set quantity_pending_out = k.quantity_pending_out - r.out_q,
         amount_pending_out_minor = k.amount_pending_out_minor - r.out_m,
         version = k.version + 1,
         updated_event_id = ev
    from (select l.account_id, l.variant_id, l.currency, l.party_id,
                 coalesce(pg_catalog.sum(case when l.quantity < 0 then -l.quantity end), 0) as out_q,
                 coalesce(pg_catalog.sum(case when l.amount_minor < 0 then -l.amount_minor end), 0) as out_m
            from kernel.entry_line l where l.business_id = b and l.entry_id = h.id
           group by l.account_id, l.variant_id, l.currency, l.party_id) r
   where k.business_id = b and k.account_id = r.account_id
     and coalesce(k.variant_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(r.variant_id, '00000000-0000-0000-0000-000000000000'::uuid)
         and coalesce(k.currency, '') = coalesce(r.currency, '')
         and coalesce(k.party_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(r.party_id, '00000000-0000-0000-0000-000000000000'::uuid)
     and (r.out_q > 0 or r.out_m > 0);

  if action = 'post' then
    posted := kernel.write_entry(pg_catalog.jsonb_build_object('kind', h.kind, 'lines', lines), h.id);
    doc_number := kernel.move_document(h.document_id, 'posted', true);
    return pg_catalog.jsonb_build_object('hold', hold_key, 'resolved', 'posted', 'entry_id', posted -> 'entry_id',
      'document', doc_number);
  elsif action = 'void' then
    insert into kernel.entry (business_id, event_id, kind, phase, effective_at, resolves_entry_id, document_id)
    values (b, ev, h.kind, 'void', pg_catalog.clock_timestamp(), h.id, h.document_id)
    returning id into void_id;
    doc_number := kernel.move_document(h.document_id, 'voided', true);
    return pg_catalog.jsonb_build_object('hold', hold_key, 'resolved', 'voided', 'entry_id', void_id,
      'document', doc_number);
  else
    perform kernel.invalid(pg_catalog.format('%s is not a way to resolve a hold (post or void)', coalesce(action, 'nothing')));
  end if;
  return null;
end;
$$;

-- kernel.units_written, from 0015_scope.sql
create or replace function kernel.units_written() returns text[]
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.array_agg(distinct x.unit::text), '{}') from (
    select e.org_unit_id as unit from kernel.entry e
     where e.business_id = foundation.current_business() and e.event_id = (select kernel.current_event_id())
    union all
    select d.org_unit_id from kernel.document_status s
      join kernel.document d on d.business_id = s.business_id and d.id = s.document_id
     where s.business_id = foundation.current_business() and s.event_id = (select kernel.current_event_id())
  ) x
$$;

-- The chain in parts: up to max_events events after after_seq, continuing from prev_hash (the hash of event after_seq;
-- null at the start) and from whether SHA-512 had begun. It answers where it stopped (last_seq), the hash it reached,
-- whether SHA-512 had begun, how many it checked, and whether the chain ended; or where it is broken. The checks are
-- kernel.verify_chain's, event by event.
create function kernel.verify_chain_part(b uuid, after_seq bigint, prev_hash bytea, was_switched boolean, max_events integer)
returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  e record;
  expected bigint := after_seq;
  prev bytea := prev_hash;
  h bytea;
  n bigint := 0;
  switched boolean := coalesce(was_switched, false);
  body text;
begin
  if after_seq < 0 or max_events < 1 then
    perform kernel.invalid('a part begins at an event already checked, or at 0, and checks at least one event');
  end if;
  for e in select * from kernel.event x where x.business_id = b and x.seq > after_seq order by x.seq limit max_events loop
    expected := expected + 1;
    if e.seq <> expected then
      return pg_catalog.jsonb_build_object('ok', false, 'at', expected,
        'problem', pg_catalog.format('event %s is missing: the next one is %s', expected, e.seq));
    end if;
    if e.prev_hash is distinct from prev then
      return pg_catalog.jsonb_build_object('ok', false, 'at', e.seq,
        'problem', pg_catalog.format('event %s does not point to the hash of the event before it', e.seq));
    end if;
    body := coalesce(pg_catalog.encode(prev, 'hex'), '') || '|' || e.seq || '|' || e.id || '|' || e.command || '|'
            || e.inputs::text || '|' || e.result::text || '|' || e.actor_id || '|' || e.idempotency_key
            || coalesce('|' || e.on_behalf_of, '') || coalesce('|approved:' || e.approved_by, '');
    if e.hash_alg = 'sha256' then
      if switched then
        return pg_catalog.jsonb_build_object('ok', false, 'at', e.seq,
          'problem', pg_catalog.format('event %s goes back to an older algorithm (sha256 after sha512)', e.seq));
      end if;
      h := pg_catalog.sha256(pg_catalog.convert_to(body, 'UTF8'));
    elsif e.hash_alg = 'sha512' then
      switched := true;
      h := pg_catalog.sha512(pg_catalog.convert_to(body || '|alg:sha512', 'UTF8'));
    else
      return pg_catalog.jsonb_build_object('ok', false, 'at', e.seq,
        'problem', pg_catalog.format('event %s names an algorithm this ledger does not know: %s', e.seq, e.hash_alg));
    end if;
    if h is distinct from e.hash then
      return pg_catalog.jsonb_build_object('ok', false, 'at', e.seq,
        'problem', pg_catalog.format('event %s is not what was recorded: its hash does not match', e.seq));
    end if;
    prev := e.hash;
    n := n + 1;
  end loop;
  return pg_catalog.jsonb_build_object('ok', true, 'checked', n, 'last_seq', expected,
    'last_hash', pg_catalog.encode(prev, 'hex'), 'switched', switched, 'done', n < max_events);
end;
$$;
revoke all on function kernel.verify_chain_part(uuid, bigint, bytea, boolean, integer) from public;
grant execute on function kernel.verify_chain_part(uuid, bigint, bytea, boolean, integer) to ledger_app;
