-- M2, task 6: history cannot change; the chain is verified; a journal is reversed by a new event. Written after its
-- tests (crates/ledger-gate/tests/history.rs).

-- No role, the owner of the tables included, may update, delete or truncate what history is made of (KER-016).
create function kernel.refuse_change() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  perform kernel.refuse('history.unchangeable', pg_catalog.jsonb_build_object('table', tg_table_name, 'operation', tg_op),
    pg_catalog.format('%s of %s is refused: history is not changed, it is added to', tg_op, tg_table_name));
  return null;
end;
$$;
-- statement triggers: they fire even when no row matches, so an attempt is refused whatever the table holds
create trigger event_unchangeable before update or delete or truncate on kernel.event
  for each statement execute function kernel.refuse_change();
create trigger entry_unchangeable before update or delete or truncate on kernel.entry
  for each statement execute function kernel.refuse_change();
create trigger entry_line_unchangeable before update or delete or truncate on kernel.entry_line
  for each statement execute function kernel.refuse_change();
create trigger document_line_unchangeable before update or delete or truncate on kernel.document_line
  for each statement execute function kernel.refuse_change();

alter table kernel.entry add column reverses_entry_id uuid,
  add foreign key (business_id, reverses_entry_id) references kernel.entry (business_id, id);
-- an entry is reversed once
create unique index entry_reversed_once on kernel.entry (business_id, reverses_entry_id)
  where reverses_entry_id is not null;
alter table kernel.event add column reverses_event_id uuid,
  add foreign key (business_id, reverses_event_id) references kernel.event (business_id, id);

-- Verify the chain of a business (EVT-010, EVT-017, EVT-018): numbers from 1 without a gap, each event pointing to the
-- hash of the one before, and each hash recomputed as append_event computes it. The first fault is named.
create function kernel.verify_chain(b uuid) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  e record;
  expected bigint := 0;
  prev bytea;
  h bytea;
  n bigint := 0;
begin
  for e in select * from kernel.event x where x.business_id = b order by x.seq loop
    expected := expected + 1;
    if e.seq <> expected then
      return pg_catalog.jsonb_build_object('ok', false, 'at', expected,
        'problem', pg_catalog.format('event %s is missing: the next one is %s', expected, e.seq));
    end if;
    if e.prev_hash is distinct from prev then
      return pg_catalog.jsonb_build_object('ok', false, 'at', e.seq,
        'problem', pg_catalog.format('event %s does not point to the hash of the event before it', e.seq));
    end if;
    h := pg_catalog.sha256(pg_catalog.convert_to(
           coalesce(pg_catalog.encode(prev, 'hex'), '') || '|' || e.seq || '|' || e.id || '|' || e.command || '|'
           || e.inputs::text || '|' || e.result::text || '|' || e.actor_id || '|' || e.idempotency_key, 'UTF8'));
    if h is distinct from e.hash then
      return pg_catalog.jsonb_build_object('ok', false, 'at', e.seq,
        'problem', pg_catalog.format('event %s is not what was recorded: its hash does not match', e.seq));
    end if;
    prev := e.hash;
    n := n + 1;
  end loop;
  return pg_catalog.jsonb_build_object('ok', true, 'events', n, 'latest_hash', pg_catalog.encode(prev, 'hex'));
end;
$$;
grant execute on function kernel.verify_chain(uuid) to ledger_app;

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
  key text := event ->> 'idempotency_key';
  next_seq bigint;
  prev bytea;
  h bytea;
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
  if exists (select 1 from kernel.event e where e.business_id = b and e.idempotency_key = key) then
    perform kernel.refuse('event.key-unique', pg_catalog.jsonb_build_object('idempotency_key', key),
      pg_catalog.format('the key %s is already used', key));
  end if;

  -- one writer at a time per business takes the next number, so the numbers have no gaps and the chain no fork
  perform pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended(b::text, 726500118));
  select e.seq, e.hash into next_seq, prev
    from kernel.event e where e.business_id = b order by e.seq desc limit 1;
  next_seq := coalesce(next_seq, 0) + 1;
  h := pg_catalog.sha256(pg_catalog.convert_to(
         coalesce(pg_catalog.encode(prev, 'hex'), '') || '|' || next_seq || '|' || ev || '|' || (event ->> 'command') || '|'
         || coalesce(event -> 'inputs', 'null'::jsonb)::text || '|' || coalesce(event -> 'result', 'null'::jsonb)::text || '|'
         || actor || '|' || key, 'UTF8'));

  begin
    insert into kernel.event (business_id, seq, id, command, inputs, result, actor_id, reason, source,
                              idempotency_key, correlation_id, prev_hash, hash, inputs_digest, reverses_event_id)
    values (b, next_seq, ev, event ->> 'command', coalesce(event -> 'inputs', '{}'::jsonb), coalesce(event -> 'result', '{}'::jsonb),
            actor, event ->> 'reason', event -> 'source', key, event ->> 'correlation_id', prev, h,
            event ->> 'inputs_digest', nullif(pg_catalog.current_setting('ledger.reverses_event_id', true), '')::uuid);
  exception when check_violation then
    perform kernel.invalid('the event is not well formed');
  end;
  perform pg_catalog.set_config('ledger.event_written', 'yes', true);
  return pg_catalog.jsonb_build_object('id', ev, 'seq', next_seq, 'hash', pg_catalog.encode(h, 'hex'));
end;
$$;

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
      select p.id into pid from kernel.party p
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

create or replace function kernel.post_entry(entry jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  -- only kernel.reverse_event may write an entry that reverses another
  return kernel.write_entry(entry - 'reverses_entry_id', null);
end;
$$;

-- Reverse the journal recorded under a key (EVT-011): a new posted entry with every line negated, under the same
-- document, which moves to `reversed`; the event that writes it points to the first. Once (EVT-013); and only if the
-- invariants still hold afterwards (EVT-014).
create function kernel.reverse_event(reversal jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  key text := reversal ->> 'event';
  first_event uuid;
  o kernel.entry;
  done text;
  lines jsonb;
  written jsonb;
  doc_number text;
begin
  select v.id into first_event from kernel.event v where v.business_id = b and v.idempotency_key = key;
  if first_event is null then
    perform kernel.invalid(pg_catalog.format('there is no event %s', key));
  end if;
  select e.* into o from kernel.entry e
   where e.business_id = b and e.event_id = first_event and e.phase = 'posted' and e.reverses_entry_id is null
   for update;
  if not found then
    perform kernel.invalid(pg_catalog.format(
      '%s cannot be reversed: it posted no entry (a hold is voided; records come with their own commands)', key));
  end if;
  select v.idempotency_key into done from kernel.entry r join kernel.event v on v.business_id = r.business_id and v.id = r.event_id
   where r.business_id = b and r.reverses_entry_id = o.id;
  if done is not null then
    perform kernel.refuse('event.reversed-once', pg_catalog.jsonb_build_object('event', key, 'by', done),
      pg_catalog.format('%s was already reversed, by %s', key, done));
  end if;
  select pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
           'account', a.code, 'sku', x.sku, 'currency', l.currency, 'party', p.code,
           'quantity', (-l.quantity)::text, 'amount_minor', -l.amount_minor)) order by l.line_no)
    into lines
    from kernel.entry_line l
    join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
    left join kernel.item_variant x on x.business_id = l.business_id and x.id = l.variant_id
    left join kernel.party p on p.business_id = l.business_id and p.id = l.party_id
   where l.business_id = b and l.entry_id = o.id;
  written := kernel.write_entry(pg_catalog.jsonb_build_object('kind', o.kind, 'lines', lines, 'reverses_entry_id', o.id), null);
  doc_number := kernel.move_document(o.document_id, 'reversed', true);
  -- the event written last in this transaction points to the first
  perform pg_catalog.set_config('ledger.reverses_event_id', first_event::text, true);
  return pg_catalog.jsonb_build_object('reversed', key, 'entry_id', written -> 'entry_id', 'document', doc_number);
end;
$$;
grant execute on function kernel.reverse_event(jsonb) to ledger_app;
