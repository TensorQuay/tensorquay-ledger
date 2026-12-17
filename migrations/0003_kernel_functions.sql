-- The kernel functions of the walking skeleton (milestone M1, task 4).
--
-- The service writes nothing itself. In one transaction, with the business of the session set, it calls
--   kernel.add_record(kind, record)   accounts, and items with their variants
--   kernel.post_entry(entry)          an entry, its lines and the balances it moves
--   kernel.append_event(event)        last: the one event of the transaction, numbered and linked to the one before
-- Every function runs with the owner's rights and a fixed search path, and names every object in full.
--
-- A refusal by a rule raises SQLSTATE LG002, with {"rule": ..., "facts": {...}} as JSON in the detail, so the
-- gate can return it as it is. Input that is not well formed raises LG004 and names what is wrong.

-- ---------------------------------------------------------------- helpers (owner only)

create function kernel.refuse(rule text, facts jsonb, message text) returns void
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  raise exception using errcode = 'LG002', message = message,
    detail = pg_catalog.jsonb_build_object('rule', rule, 'facts', facts)::text;
end;
$$;

create function kernel.invalid(message text) returns void
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  raise exception using errcode = 'LG004', message = message;
end;
$$;

-- The id of the event of this transaction. It is chosen the first time it is needed, so that the records and the
-- entry written before the event can point to it; the event itself is written last, with that id.
create function kernel.current_event_id() returns uuid
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
declare
  id text := pg_catalog.current_setting('ledger.event_id', true);
begin
  if id is null or id = '' then
    id := pg_catalog.uuidv7()::text;
    perform pg_catalog.set_config('ledger.event_id', id, true);
  end if;
  return id::uuid;
end;
$$;

-- ---------------------------------------------------------------- kernel.add_record

create function kernel.add_record(kind text, record jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  new_id uuid;
  code text := record ->> 'code';
  variant jsonb;
  variant_ids jsonb := '[]'::jsonb;
  vid uuid;
  account_kind text;
  currency text;
  allow_negative boolean;
begin
  if code is null then
    perform kernel.invalid('a record needs a code');
  end if;

  if kind = 'account' then
    account_kind := record ->> 'kind';
    currency := nullif(record ->> 'currency', '');
    if account_kind is null or account_kind not in ('money', 'quantity', 'boundary') then
      perform kernel.invalid(pg_catalog.format('account %s: kind must be money, quantity or boundary', code));
    end if;
    if account_kind = 'money' and currency is null then
      perform kernel.invalid(pg_catalog.format('account %s: a money account needs a currency', code));
    end if;
    if account_kind <> 'money' and currency is not null then
      perform kernel.invalid(pg_catalog.format('account %s: only a money account has a currency', code));
    end if;
    -- a boundary stands for the world outside the business and may go below zero; the others may not, unless asked
    allow_negative := coalesce((record ->> 'allow_negative')::boolean, account_kind = 'boundary');
    if exists (select 1 from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(code)) then
      perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'account', 'code', code),
        pg_catalog.format('the code %s is already used by an account', code));
    end if;
    begin
      insert into kernel.account (business_id, kind, code, name, currency, allow_negative, created_event_id)
      values (b, account_kind, code, coalesce(record ->> 'name', code), currency, allow_negative, ev)
      returning id into new_id;
    exception when check_violation then
      perform kernel.invalid(pg_catalog.format('account %s is not well formed', code));
    end;
    return pg_catalog.jsonb_build_object('kind', 'account', 'id', new_id, 'code', code);

  elsif kind = 'item' then
    if pg_catalog.jsonb_typeof(record -> 'variants') is distinct from 'array'
       or pg_catalog.jsonb_array_length(record -> 'variants') = 0 then
      perform kernel.invalid(pg_catalog.format('item %s needs at least one variant', code));
    end if;
    if exists (select 1 from kernel.item i where i.business_id = b and pg_catalog.upper(i.code) = pg_catalog.upper(code)) then
      perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'item', 'code', code),
        pg_catalog.format('the code %s is already used by an item', code));
    end if;
    begin
      insert into kernel.item (business_id, code, kind, name, created_event_id)
      values (b, code, coalesce(record ->> 'kind', 'good'), coalesce(record ->> 'name', code), ev)
      returning id into new_id;
    exception when check_violation then
      perform kernel.invalid(pg_catalog.format('item %s is not well formed', code));
    end;
    for variant in select * from pg_catalog.jsonb_array_elements(record -> 'variants') loop
      if variant ->> 'sku' is null then
        perform kernel.invalid(pg_catalog.format('item %s: every variant needs a sku', code));
      end if;
      if exists (select 1 from kernel.item_variant v where v.business_id = b
                   and pg_catalog.upper(v.sku) = pg_catalog.upper(variant ->> 'sku')) then
        perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'variant', 'sku', variant ->> 'sku'),
          pg_catalog.format('the sku %s is already used', variant ->> 'sku'));
      end if;
      begin
        insert into kernel.item_variant (business_id, item_id, sku, created_event_id)
        values (b, new_id, variant ->> 'sku', ev)
        returning id into vid;
      exception when check_violation then
        perform kernel.invalid(pg_catalog.format('sku %s is not well formed', variant ->> 'sku'));
      end;
      variant_ids := variant_ids || pg_catalog.jsonb_build_object('id', vid, 'sku', variant ->> 'sku');
    end loop;
    return pg_catalog.jsonb_build_object('kind', 'item', 'id', new_id, 'code', code, 'variants', variant_ids);

  else
    perform kernel.invalid(pg_catalog.format('%s is not a kind of record (account or item)', coalesce(kind, 'nothing')));
  end if;
  return null;
end;
$$;

-- ---------------------------------------------------------------- kernel.post_entry

create function kernel.post_entry(entry jsonb) returns jsonb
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
begin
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
  create temporary table if not exists pg_temp.entry_lines (
    line_no integer, account_id uuid, account_code text, allow_negative boolean,
    variant_id uuid, sku text, quantity numeric(28, 4), amount_minor bigint, currency text
  ) on commit drop;
  delete from pg_temp.entry_lines;

  for line in select * from pg_catalog.jsonb_array_elements(entry -> 'lines') loop
    n := n + 1;
    select a.id, a.code, a.kind, a.currency, a.allow_negative into acc
      from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(line ->> 'account');
    if not found then
      perform kernel.invalid(pg_catalog.format('line %s: the account %s does not exist', n, coalesce(line ->> 'account', '(none)')));
    end if;
    vid := null; q := null; m := null; cur := null;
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
    insert into pg_temp.entry_lines values (n, acc.id, acc.code, acc.allow_negative, vid, line ->> 'sku', q, m, cur);
  end loop;

  -- an entry balances for each item and in each currency
  for off in
    select l.sku as what, null::text as currency, pg_catalog.sum(l.quantity)::text as off_by
      from pg_temp.entry_lines l where l.variant_id is not null
      group by l.variant_id, l.sku having pg_catalog.sum(l.quantity) <> 0
    union all
    select null, l.currency, pg_catalog.sum(l.amount_minor)::text
      from pg_temp.entry_lines l where l.variant_id is null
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

  insert into kernel.entry (business_id, event_id, kind, phase, effective_at)
  values (b, ev, entry_kind, 'posted', effective)
  returning id into entry_id;
  insert into kernel.entry_line (business_id, entry_id, line_no, account_id, variant_id, quantity, amount_minor, currency)
  select b, entry_id, l.line_no, l.account_id, l.variant_id, l.quantity, l.amount_minor, l.currency from pg_temp.entry_lines l;

  -- the balances, under row locks taken in a fixed order (account, then variant or currency), so that two entries
  -- touching the same balances cannot wait on each other
  for bal in
    select l.account_id, pg_catalog.min(l.account_code) as account_code, pg_catalog.bool_or(l.allow_negative) as allow_negative,
           l.variant_id, pg_catalog.min(l.sku) as sku, l.currency,
           coalesce(pg_catalog.sum(l.quantity), 0) as dq, coalesce(pg_catalog.sum(l.amount_minor), 0) as dm
      from pg_temp.entry_lines l
      group by l.account_id, l.variant_id, l.currency
      order by l.account_id, l.variant_id nulls first, l.currency nulls first
  loop
    select k.quantity_posted, k.amount_posted_minor into old_q, old_m
      from kernel.balance k
      where k.business_id = b and k.account_id = bal.account_id
        and k.variant_id is not distinct from bal.variant_id and k.currency is not distinct from bal.currency
      for update;
    if not found then
      old_q := 0; old_m := 0;
      insert into kernel.balance (business_id, account_id, variant_id, currency, quantity_posted, amount_posted_minor, updated_event_id)
      values (b, bal.account_id, bal.variant_id, bal.currency, 0, 0, ev);
    end if;
    if not bal.allow_negative and (old_q + bal.dq < 0 or old_m + bal.dm < 0) then
      if bal.variant_id is not null then
        perform kernel.refuse('account.no-negative',
          pg_catalog.jsonb_build_object('account', bal.account_code, 'sku', bal.sku,
            'available', old_q::numeric(28, 4)::text, 'asked', (-bal.dq)::numeric(28, 4)::text),
          pg_catalog.format('%s holds %s of %s; the entry takes %s', bal.account_code, old_q, bal.sku, -bal.dq));
      else
        perform kernel.refuse('account.no-negative',
          pg_catalog.jsonb_build_object('account', bal.account_code, 'currency', bal.currency,
            'available', old_m, 'asked', -bal.dm),
          pg_catalog.format('%s holds %s %s; the entry takes %s', bal.account_code, old_m, bal.currency, -bal.dm));
      end if;
    end if;
    update kernel.balance k
       set quantity_posted = k.quantity_posted + bal.dq,
           amount_posted_minor = k.amount_posted_minor + bal.dm,
           version = k.version + 1,
           updated_event_id = ev
     where k.business_id = b and k.account_id = bal.account_id
       and k.variant_id is not distinct from bal.variant_id and k.currency is not distinct from bal.currency;
  end loop;

  return pg_catalog.jsonb_build_object('entry_id', entry_id, 'lines', n);
end;
$$;

-- ---------------------------------------------------------------- kernel.append_event

create function kernel.append_event(event jsonb) returns jsonb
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
                              idempotency_key, correlation_id, prev_hash, hash)
    values (b, next_seq, ev, event ->> 'command', coalesce(event -> 'inputs', '{}'::jsonb), coalesce(event -> 'result', '{}'::jsonb),
            actor, event ->> 'reason', event -> 'source', key, event ->> 'correlation_id', prev, h);
  exception when check_violation then
    perform kernel.invalid('the event is not well formed');
  end;
  perform pg_catalog.set_config('ledger.event_written', 'yes', true);
  return pg_catalog.jsonb_build_object('id', ev, 'seq', next_seq, 'hash', pg_catalog.encode(h, 'hex'));
end;
$$;

-- ---------------------------------------------------------------- checks at commit

-- Every entry written in a transaction balances, and its event exists, when the transaction commits.
create function kernel.check_entry_at_commit() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if not exists (select 1 from kernel.event v where v.business_id = new.business_id and v.id = new.event_id) then
    perform kernel.refuse('event.missing', pg_catalog.jsonb_build_object('entry_id', new.id),
      'an entry was written without its event');
  end if;
  if exists (
    select 1 from kernel.entry_line l where l.business_id = new.business_id and l.entry_id = new.id
    group by l.variant_id, l.currency
    having coalesce(pg_catalog.sum(l.quantity), 0) <> 0 or coalesce(pg_catalog.sum(l.amount_minor), 0) <> 0
  ) then
    perform kernel.refuse('entry.balances', pg_catalog.jsonb_build_object('entry_id', new.id),
      'an entry does not balance at commit');
  end if;
  return null;
end;
$$;

create constraint trigger entry_checked_at_commit
  after insert on kernel.entry
  deferrable initially deferred
  for each row execute function kernel.check_entry_at_commit();

-- ---------------------------------------------------------------- who may call what

grant execute on function kernel.add_record(text, jsonb) to ledger_app;
grant execute on function kernel.post_entry(jsonb) to ledger_app;
grant execute on function kernel.append_event(jsonb) to ledger_app;
