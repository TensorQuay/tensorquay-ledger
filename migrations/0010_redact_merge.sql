-- M2, task 8: erasing a person; merging two parties who are one. Written after its tests
-- (crates/ledger-gate/tests/redact_merge.rs).

alter table kernel.party
  add column redacted_at timestamptz,
  add column merged_into_id uuid,
  add foreign key (business_id, merged_into_id) references kernel.party (business_id, id),
  add check (merged_into_id is distinct from id);

-- A version is never removed, and changes only as the kernel changes it: superseded once by the next version, or its
-- personal values blanked by redact_party (which says so for its transaction).
create function kernel.guard_party_version() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if tg_op = 'DELETE' then
    perform kernel.refuse('history.unchangeable', pg_catalog.jsonb_build_object('table', tg_table_name, 'operation', tg_op),
      'a version of a party is never removed');
  end if;
  if old.superseded_by_event_id is null and new.superseded_by_event_id is not null
     and (new.name, new.phone, new.email, new.valid_from, new.version, new.created_event_id)
         is not distinct from (old.name, old.phone, old.email, old.valid_from, old.version, old.created_event_id) then
    return new;
  end if;
  if pg_catalog.current_setting('ledger.redacting', true) = 'yes'
     and new.name = '[redacted]' and new.phone is null and new.email is null
     and (new.superseded_by_event_id, new.valid_from, new.version, new.created_event_id)
         is not distinct from (old.superseded_by_event_id, old.valid_from, old.version, old.created_event_id) then
    return new;
  end if;
  perform kernel.refuse('history.unchangeable', pg_catalog.jsonb_build_object('table', tg_table_name, 'operation', tg_op),
    'a version of a party is changed only by the kernel: superseded, or its personal values blanked');
  return null;
end;
$$;
create trigger party_version_guarded before update or delete on kernel.party_version
  for each row execute function kernel.guard_party_version();

-- Erase a person (KER-018): the name, phone and email are blanked in every version. No event ever held them (EVT-005),
-- so the chain still verifies. The gate requires the reason, which the event keeps with who asked.
create function kernel.redact_party(code text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  pid uuid;
  pcode text;
  n integer;
begin
  select p.id, p.code into pid, pcode from kernel.party p
   where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(code) for update;
  if pid is null then
    perform kernel.invalid(pg_catalog.format('the party %s does not exist', code));
  end if;
  perform pg_catalog.set_config('ledger.redacting', 'yes', true);
  update kernel.party_version v set name = '[redacted]', phone = null, email = null
   where v.business_id = b and v.party_id = pid;
  get diagnostics n = row_count;
  perform pg_catalog.set_config('ledger.redacting', '', true);
  update kernel.party p set redacted_at = coalesce(p.redacted_at, pg_catalog.clock_timestamp())
   where p.business_id = b and p.id = pid;
  return pg_catalog.jsonb_build_object('kind', 'party', 'id', pid, 'code', pcode, 'redacted', true, 'versions', n);
end;
$$;
grant execute on function kernel.redact_party(text) to ledger_app;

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
    party_id uuid, party_code text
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
    values (n, acc.id, acc.code, acc.allow_negative, vid, line ->> 'sku', q, m, cur, pid, line ->> 'party');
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
    select * into doc from kernel.create_document('journal', case when is_pending then 'pending' else 'posted' end, effective);
  else
    select d.id, d.number into doc from kernel.entry h join kernel.document d on d.business_id = h.business_id and d.id = h.document_id
     where h.business_id = b and h.id = resolves;
  end if;
  insert into kernel.entry (business_id, event_id, kind, phase, effective_at, resolves_entry_id, expires_at, document_id,
                            reverses_entry_id)
  values (b, ev, entry_kind, case when is_pending then 'pending' else 'posted' end, effective, resolves, expires, doc.id,
          (entry ->> 'reverses_entry_id')::uuid)
  returning id into entry_id;
  insert into kernel.entry_line (business_id, entry_id, line_no, account_id, variant_id, quantity, amount_minor, currency, party_id)
  select b, entry_id, l.line_no, l.account_id, l.variant_id, l.quantity, l.amount_minor, l.currency, l.party_id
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
        and k.variant_id is not distinct from bal.variant_id and k.currency is not distinct from bal.currency
        and k.party_id is not distinct from bal.party_id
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
       and k.variant_id is not distinct from bal.variant_id and k.currency is not distinct from bal.currency
       and k.party_id is not distinct from bal.party_id;
  end loop;

  return pg_catalog.jsonb_build_object('entry_id', entry_id, 'lines', n,
    'phase', case when is_pending then 'pending' else 'posted' end, 'document', doc.number);
end;
$$;

-- Merge two parties who are one (KER-027). What the duplicate holds moves to the survivor by entries (one for
-- quantities, one for money), so nothing written before changes and every floor still holds party by party; from
-- then on the duplicate's code leads to the survivor.
create function kernel.merge_party(merge jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  s kernel.party;
  d kernel.party;
  into_code text;
  q_lines jsonb;
  m_lines jsonb;
  docs jsonb := '[]'::jsonb;
  written jsonb;
begin
  select * into s from kernel.party p where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(merge ->> 'survivor');
  if not found then
    perform kernel.invalid(pg_catalog.format('the party %s does not exist', merge ->> 'survivor'));
  end if;
  select * into d from kernel.party p where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(merge ->> 'duplicate');
  if not found then
    perform kernel.invalid(pg_catalog.format('the party %s does not exist', merge ->> 'duplicate'));
  end if;
  if s.id = d.id then
    perform kernel.invalid(pg_catalog.format('%s cannot be merged into itself', s.code));
  end if;
  -- both are locked, in a fixed order, so two merges cannot wait on each other
  perform 1 from kernel.party p where p.business_id = b and p.id in (s.id, d.id) order by p.id for update;
  select p.* into s from kernel.party p where p.business_id = b and p.id = s.id;
  select p.* into d from kernel.party p where p.business_id = b and p.id = d.id;
  if d.merged_into_id is not null then
    select p.code into into_code from kernel.party p where p.business_id = b and p.id = d.merged_into_id;
    perform kernel.refuse('party.merged-once', pg_catalog.jsonb_build_object('duplicate', d.code, 'merged_into', into_code),
      pg_catalog.format('%s was already merged into %s', d.code, into_code));
  end if;
  if s.merged_into_id is not null then
    select p.code into into_code from kernel.party p where p.business_id = b and p.id = s.merged_into_id;
    perform kernel.invalid(pg_catalog.format('%s was merged into %s: merge into %s', s.code, into_code, into_code));
  end if;
  if exists (select 1 from kernel.balance k where k.business_id = b and k.party_id = d.id
              and (k.quantity_pending_out <> 0 or k.amount_pending_out_minor <> 0)) then
    perform kernel.invalid(pg_catalog.format('%s has holds: post or void them before the merge', d.code));
  end if;

  select pg_catalog.jsonb_agg(l order by l ->> 'account', l ->> 'sku', l ->> 'party') into q_lines from (
    select pg_catalog.jsonb_build_object('account', a.code, 'sku', x.sku, 'quantity', (-k.quantity_posted)::text, 'party', d.code) as l
      from kernel.balance k join kernel.account a on a.business_id = k.business_id and a.id = k.account_id
      join kernel.item_variant x on x.business_id = k.business_id and x.id = k.variant_id
     where k.business_id = b and k.party_id = d.id and k.quantity_posted <> 0
    union all
    select pg_catalog.jsonb_build_object('account', a.code, 'sku', x.sku, 'quantity', k.quantity_posted::text, 'party', s.code)
      from kernel.balance k join kernel.account a on a.business_id = k.business_id and a.id = k.account_id
      join kernel.item_variant x on x.business_id = k.business_id and x.id = k.variant_id
     where k.business_id = b and k.party_id = d.id and k.quantity_posted <> 0) moved;
  select pg_catalog.jsonb_agg(l order by l ->> 'account', l ->> 'currency', l ->> 'party') into m_lines from (
    select pg_catalog.jsonb_build_object('account', a.code, 'currency', k.currency, 'amount_minor', -k.amount_posted_minor, 'party', d.code) as l
      from kernel.balance k join kernel.account a on a.business_id = k.business_id and a.id = k.account_id
     where k.business_id = b and k.party_id = d.id and k.variant_id is null and k.amount_posted_minor <> 0
    union all
    select pg_catalog.jsonb_build_object('account', a.code, 'currency', k.currency, 'amount_minor', k.amount_posted_minor, 'party', s.code)
      from kernel.balance k join kernel.account a on a.business_id = k.business_id and a.id = k.account_id
     where k.business_id = b and k.party_id = d.id and k.variant_id is null and k.amount_posted_minor <> 0) moved;
  if q_lines is not null then
    written := kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'lines', q_lines), null);
    docs := docs || pg_catalog.to_jsonb(written ->> 'document');
  end if;
  if m_lines is not null then
    written := kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'money', 'lines', m_lines), null);
    docs := docs || pg_catalog.to_jsonb(written ->> 'document');
  end if;
  update kernel.party p set merged_into_id = s.id where p.business_id = b and p.id = d.id;
  return pg_catalog.jsonb_build_object('survivor', s.code, 'duplicate', d.code, 'documents', docs);
end;
$$;
grant execute on function kernel.merge_party(jsonb) to ledger_app;
