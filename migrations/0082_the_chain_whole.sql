-- 0082: the audit chain covers the whole event and what it wrote (milestone M8). Whoever changed the database directly could turn
-- S$500.00 into S$400.00 in an entry and in the balances, or change an event's reason, source or time, and neither the chain nor
-- the nightly check noticed. From this migration on:
--
-- - an event's hash (form 3) covers every part of the event, each with its name and its length, and a digest of every row it
--   wrote in the books: entries, lines, their own fields, documents, their lines, links and statuses;
-- - the reason and the digest of the inputs are covered by digests with a salt beside each, so that an erasure can take a salt
--   away and nobody can try a guess at a name or a phone;
-- - the verification also looks from the other side, for rows that belong to no event;
-- - the event is the last thing a transaction writes.
--
-- Events before this migration keep their hash, and the answer says from which event on the books are covered.

-- ---------------------------------------------------------------- the event

alter table kernel.event
  add column form smallint,
  add column reason_salt bytea,
  add column reason_digest text,
  add column inputs_salt bytea,
  add column wrote_digest text,
  -- an event from before has none of them: its form is the one its hash_alg says (sha256: 1, sha512: 2)
  add constraint event_form_is_whole check (
    case when form is null then reason_salt is null and reason_digest is null and inputs_salt is null and wrote_digest is null
         else form = 3 and hash_alg = 'sha512' and wrote_digest is not null
              and (reason is null or (reason_salt is not null and reason_digest is not null)) end);

create index document_event_key on kernel.document (business_id, created_event_id);
create index document_link_event_key on kernel.document_link (business_id, event_id);
create index line_custom_event_key on kernel.line_custom (business_id, created_event_id);
create index event_redactions on kernel.event (business_id, seq) where command = 'party.redact';

-- ---------------------------------------------------------------- how it is hashed

-- One part of what is hashed: its name, its length in bytes and its value. A value that is missing is not one that is empty, and
-- nothing moves from one part into the next.
create function kernel.part(name text, value text) returns text
language sql immutable
set search_path = pg_catalog, pg_temp
as $$
  select name || '=' || coalesce(pg_catalog.octet_length(value) || ':' || value, '-') || ';'
$$;

-- A moment as a number, microseconds since 1970: as a text it would hang on the time zone of whoever asks.
create function kernel.moment(at timestamptz) returns bigint
language sql immutable
set search_path = pg_catalog, pg_temp
as $$
  select (extract(epoch from at) * 1000000)::bigint
$$;

-- 32 bytes nobody can guess: two random identifiers, of 122 random bits each.
create function kernel.salt() returns bytea
language sql volatile
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.sha256(pg_catalog.uuid_send(pg_catalog.gen_random_uuid()) || pg_catalog.uuid_send(pg_catalog.gen_random_uuid()))
$$;

create function kernel.salted(salt bytea, value text) returns text
language sql immutable
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.encode(pg_catalog.sha512(salt || pg_catalog.convert_to(value, 'UTF8')), 'hex')
$$;

-- A digest of what an event wrote in the books, worked out from the rows as they stand. Every column by its name. Left out is
-- one, document.status: it moves later, and the statuses it is made of are in (kernel.verify_rows compares the two). A column
-- that comes later is in here or named there: the test every_column_an_event_wrote_is_covered asks the catalogue.
create function kernel.wrote(b uuid, ev uuid) returns text
language plpgsql stable
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  return pg_catalog.encode(pg_catalog.sha512(pg_catalog.convert_to(
    kernel.part('entry', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'id', e.id, 'kind', e.kind, 'phase', e.phase, 'effective_at', kernel.moment(e.effective_at),
             'resolves_entry_id', e.resolves_entry_id, 'expires_at', kernel.moment(e.expires_at),
             'reverses_entry_id', e.reverses_entry_id, 'document_id', e.document_id, 'org_unit_id', e.org_unit_id)::text, E'\n' order by e.id)
        from kernel.entry e
       where e.business_id = b and e.event_id = ev))
    || kernel.part('entry_line', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'entry_id', l.entry_id, 'line_no', l.line_no, 'account_id', l.account_id, 'variant_id', l.variant_id,
             'quantity', l.quantity, 'amount_minor', l.amount_minor, 'currency', l.currency, 'party_id', l.party_id,
             'org_unit_id', l.org_unit_id, 'dims', l.dims, 'values_variant_id', l.values_variant_id,
             'values_quantity', l.values_quantity)::text, E'\n' order by l.entry_id, l.line_no)
        from kernel.entry e join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
       where e.business_id = b and e.event_id = ev))
    || kernel.part('line_custom', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'entry_id', c.entry_id, 'line_no', c.line_no, 'custom', c.custom)::text, E'\n' order by c.entry_id, c.line_no)
        from kernel.line_custom c
       where c.business_id = b and c.created_event_id = ev))
    || kernel.part('document', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'id', d.id, 'doc_type', d.doc_type, 'number', d.number, 'effective_at', kernel.moment(d.effective_at),
             'org_unit_id', d.org_unit_id, 'party_id', d.party_id, 'currency', d.currency,
             'total_minor', d.total_minor, 'tax_minor', d.tax_minor, 'source', d.source,
             'outside_ref', d.outside_ref)::text, E'\n' order by d.id)
        from kernel.document d
       where d.business_id = b and d.created_event_id = ev))
    || kernel.part('document_line', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'document_id', l.document_id, 'line_no', l.line_no, 'variant_id', l.variant_id,
             'description', l.description, 'quantity', l.quantity, 'unit_price_minor', l.unit_price_minor,
             'total_minor', l.total_minor, 'dims', l.dims, 'tax_code', l.tax_code, 'tax_rate', l.tax_rate,
             'tax_minor', l.tax_minor, 'discount_minor', l.discount_minor,
             'order_discount_minor', l.order_discount_minor, 'cost_minor', l.cost_minor, 'of_line_no', l.of_line_no)::text, E'\n' order by l.document_id, l.line_no)
        from kernel.document d join kernel.document_line l on l.business_id = d.business_id and l.document_id = d.id
       where d.business_id = b and d.created_event_id = ev))
    || kernel.part('document_link', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'from_document_id', k.from_document_id, 'to_document_id', k.to_document_id, 'kind', k.kind,
             'at', kernel.moment(k.at))::text, E'\n' order by k.from_document_id, k.to_document_id, k.kind)
        from kernel.document_link k
       where k.business_id = b and k.event_id = ev))
    || kernel.part('document_status', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'document_id', s.document_id, 'seq', s.seq, 'status', s.status, 'at', kernel.moment(s.at))::text, E'\n' order by s.document_id, s.seq)
        from kernel.document_status s
       where s.business_id = b and s.event_id = ev)), 'UTF8')), 'hex');
end;
$$;

-- The hash of an event of form 3, from its row. append_event asks it for the row it is about to write, the verification for the
-- row that is there: one function, so the two can't part.
create function kernel.event_hash(e kernel.event, wrote text) returns bytea
language plpgsql stable
set search_path = pg_catalog, pg_temp
as $$
begin
  return pg_catalog.sha512(pg_catalog.convert_to(
    kernel.part('form', e.form::text) || kernel.part('hash_alg', e.hash_alg) || kernel.part('business_id', e.business_id::text)
    || kernel.part('prev_hash', pg_catalog.encode(e.prev_hash, 'hex')) || kernel.part('seq', e.seq::text)
    || kernel.part('id', e.id::text) || kernel.part('recorded_at', kernel.moment(e.recorded_at)::text)
    || kernel.part('command', e.command) || kernel.part('inputs', e.inputs::text) || kernel.part('result', e.result::text)
    || kernel.part('actor_id', e.actor_id::text) || kernel.part('on_behalf_of', e.on_behalf_of::text)
    || kernel.part('approved_by', e.approved_by::text) || kernel.part('reason_digest', e.reason_digest)
    || kernel.part('source', e.source::text) || kernel.part('idempotency_key', e.idempotency_key)
    || kernel.part('correlation_id', e.correlation_id) || kernel.part('inputs_digest', e.inputs_digest)
    || kernel.part('reverses_event_id', e.reverses_event_id::text) || kernel.part('wrote', wrote), 'UTF8'));
end;
$$;

-- ---------------------------------------------------------------- the event is the last thing written

-- 0003's: once the transaction's event is written there is none to write under any more.
create or replace function kernel.current_event_id() returns uuid
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
declare
  id text := pg_catalog.current_setting('ledger.event_id', true);
begin
  if coalesce(pg_catalog.current_setting('ledger.event_written', true), '') = 'yes' then
    perform kernel.refuse('event.written-last', pg_catalog.jsonb_build_object('event_id', id),
      'the event of this transaction is already written: nothing is written after it');
  end if;
  if id is null or id = '' then
    id := pg_catalog.uuidv7()::text;
    perform pg_catalog.set_config('ledger.event_id', id, true);
  end if;
  return id::uuid;
end;
$$;

-- 0059's: the row is made whole, then hashed, then written.
create or replace function kernel.append_event(event jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid;
  actor uuid;
  for_whom uuid;
  approver uuid;
  key text := event ->> 'idempotency_key';
  r kernel.event;
  last record;
  k record;
  valued jsonb;
begin
  if pg_catalog.current_setting('ledger.event_written', true) = 'yes' then
    perform kernel.refuse('event.one-per-transaction', pg_catalog.jsonb_build_object('event_id',
      pg_catalog.current_setting('ledger.event_id', true)), 'a transaction writes one event');
  end if;
  ev := kernel.current_event_id();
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
  select e.seq, e.hash into last from kernel.event e where e.business_id = b order by e.seq desc limit 1;

  -- the row as it will stand, then its hash, from the row itself: the verification works it out by the same function
  r.business_id := b;
  r.seq := coalesce(last.seq, 0) + 1;
  r.id := ev;
  r.command := event ->> 'command';
  r.inputs := coalesce(event -> 'inputs', '{}'::jsonb);
  r.result := coalesce(event -> 'result', '{}'::jsonb);
  r.actor_id := actor;
  r.on_behalf_of := for_whom;
  r.approved_by := approver;
  r.source := event -> 'source';
  r.idempotency_key := key;
  r.correlation_id := event ->> 'correlation_id';
  r.reverses_event_id := nullif(pg_catalog.current_setting('ledger.reverses_event_id', true), '')::uuid;
  r.recorded_at := pg_catalog.clock_timestamp();
  r.prev_hash := last.hash;
  r.hash_alg := 'sha512';
  r.form := 3;
  -- what may have to go one day is hashed by a digest with a salt beside it: without the salt no guess can be tried
  if event ->> 'reason' is not null then
    r.reason := event ->> 'reason';
    r.reason_salt := kernel.salt();
    r.reason_digest := kernel.salted(r.reason_salt, r.reason);
  end if;
  if event ->> 'inputs_digest' is not null then
    r.inputs_salt := kernel.salt();
    r.inputs_digest := kernel.salted(r.inputs_salt, event ->> 'inputs_digest');
  end if;
  r.wrote_digest := kernel.wrote(b, ev);
  r.hash := kernel.event_hash(r, r.wrote_digest);

  begin
    insert into kernel.event select r.*;
  exception when check_violation then
    perform kernel.invalid('the event is not well formed');
  end;
  perform pg_catalog.set_config('ledger.event_written', 'yes', true);
  return pg_catalog.jsonb_build_object('id', ev, 'seq', r.seq, 'hash', pg_catalog.encode(r.hash, 'hex'));
end;
$$;

-- ---------------------------------------------------------------- the verification

-- Whether an erasure later in the chain names this event among those it emptied: `reasons_blanked` or `digests_emptied`.
create function kernel.emptied(b uuid, seq bigint, what text) returns boolean
language sql stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select exists (select 1 from kernel.event r
                  where r.business_id = b and r.command = 'party.redact' and r.seq > $2
                    and r.result -> $3 @> pg_catalog.to_jsonb($2))
$$;

-- What is wrong with an event of form 3, by itself and with what it wrote; null when nothing is.
create function kernel.event_fault(e kernel.event) returns text
language plpgsql stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  wrote text := kernel.wrote(e.business_id, e.id);
begin
  if kernel.event_hash(e, wrote) is distinct from e.hash then
    -- the digest kept beside says which of the two it is; it is a hint, the rows are what counts
    if wrote is distinct from e.wrote_digest and kernel.event_hash(e, e.wrote_digest) is not distinct from e.hash then
      return 'what it wrote in the books is not what was recorded';
    end if;
    return 'it is not what was recorded: its hash does not match';
  end if;
  if wrote is distinct from e.wrote_digest then
    return 'the digest kept beside it is not of what it wrote';
  end if;
  if e.reason is not null then
    if e.reason_digest is distinct from kernel.salted(e.reason_salt, e.reason) then
      return 'its reason is not the one given';
    end if;
  elsif e.reason_digest is not null and (e.reason_salt is not null or not kernel.emptied(e.business_id, e.seq, 'reasons_blanked')) then
    return 'its reason is gone, and no erasure names it';
  elsif e.reason_digest is null and e.reason_salt is not null then
    return 'it has a salt for a reason it never had';
  end if;
  if e.inputs_digest is null then
    if e.inputs_salt is not null then
      return 'it has a salt for a digest it never had';
    end if;
  elsif e.inputs_salt is null then
    if not kernel.emptied(e.business_id, e.seq, 'digests_emptied') then
      return 'the salt of its inputs is gone, and no erasure names it';
    end if;
  end if;
  return null;
end;
$$;

-- The chain in parts, 0035's: up to max_events events after after_seq, continuing from prev_hash (the hash of event after_seq;
-- null at the start) and from the form reached (0 at the start). A form is never taken back.
drop function kernel.verify_chain_part(uuid, bigint, bytea, boolean, integer);
create function kernel.verify_chain_part(b uuid, after_seq bigint, prev_hash bytea, form_reached integer, max_events integer)
returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  e kernel.event;
  expected bigint := after_seq;
  prev bytea := prev_hash;
  h bytea;
  n bigint := 0;
  reached integer := coalesce(form_reached, 0);
  form integer;
  body text;
  fault text;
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
    form := coalesce(e.form, case e.hash_alg when 'sha256' then 1 when 'sha512' then 2 end);
    if form is null then
      return pg_catalog.jsonb_build_object('ok', false, 'at', e.seq,
        'problem', pg_catalog.format('event %s names an algorithm this ledger does not know: %s', e.seq, e.hash_alg));
    end if;
    if form < reached then
      return pg_catalog.jsonb_build_object('ok', false, 'at', e.seq,
        'problem', pg_catalog.format('event %s goes back to an older algorithm or form (%s after %s)', e.seq, form, reached));
    end if;
    reached := form;
    if form = 3 then
      fault := kernel.event_fault(e);
      if fault is not null then
        return pg_catalog.jsonb_build_object('ok', false, 'at', e.seq, 'problem', pg_catalog.format('event %s: %s', e.seq, fault));
      end if;
    else
      body := coalesce(pg_catalog.encode(prev, 'hex'), '') || '|' || e.seq || '|' || e.id || '|' || e.command || '|'
              || e.inputs::text || '|' || e.result::text || '|' || e.actor_id || '|' || e.idempotency_key
              || coalesce('|' || e.on_behalf_of, '') || coalesce('|approved:' || e.approved_by, '');
      h := case form when 1 then pg_catalog.sha256(pg_catalog.convert_to(body, 'UTF8'))
                     else pg_catalog.sha512(pg_catalog.convert_to(body || '|alg:sha512', 'UTF8')) end;
      if h is distinct from e.hash then
        return pg_catalog.jsonb_build_object('ok', false, 'at', e.seq,
          'problem', pg_catalog.format('event %s is not what was recorded: its hash does not match', e.seq));
      end if;
    end if;
    prev := e.hash;
    n := n + 1;
  end loop;
  return pg_catalog.jsonb_build_object('ok', true, 'checked', n, 'last_seq', expected,
    'last_hash', pg_catalog.encode(prev, 'hex'), 'form', reached, 'done', n < max_events);
end;
$$;

-- The books from their own side, after the events: every row has its event, and what it belongs to. Whoever goes from the events
-- to their rows never sees a row under an event that is none. Then what no event covers, said in words. The answer is
-- {ok: true, covered_from, note?} or {ok: false, problem, table, row}.
create function kernel.verify_rows(b uuid) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  found record;
  first_covered bigint;
  before bigint;
begin
  select * into found from (
    (select 'entry' as at, e.id::text as row, 'an entry belongs to no event' as what from kernel.entry e
      where e.business_id = b and not exists (select 1 from kernel.event v where v.business_id = b and v.id = e.event_id) limit 1)
    union all
    (select 'entry_line', l.entry_id || ' line ' || l.line_no, 'a line belongs to no entry' from kernel.entry_line l
      where l.business_id = b and not exists (select 1 from kernel.entry e where e.business_id = b and e.id = l.entry_id) limit 1)
    union all
    (select 'line_custom', c.entry_id || ' line ' || c.line_no, 'the own fields of a line belong to no event, or to no line'
       from kernel.line_custom c
      where c.business_id = b
        and (not exists (select 1 from kernel.event v where v.business_id = b and v.id = c.created_event_id)
             or not exists (select 1 from kernel.entry_line l
                             where l.business_id = b and l.entry_id = c.entry_id and l.line_no = c.line_no)) limit 1)
    union all
    (select 'document', d.number, 'a document belongs to no event' from kernel.document d
      where d.business_id = b and not exists (select 1 from kernel.event v where v.business_id = b and v.id = d.created_event_id) limit 1)
    union all
    (select 'document_line', l.document_id || ' line ' || l.line_no, 'a line belongs to no document' from kernel.document_line l
      where l.business_id = b and not exists (select 1 from kernel.document d where d.business_id = b and d.id = l.document_id) limit 1)
    union all
    (select 'document_link', k.from_document_id || ' to ' || k.to_document_id, 'a link belongs to no event, or to no document'
       from kernel.document_link k
      where k.business_id = b
        and (not exists (select 1 from kernel.event v where v.business_id = b and v.id = k.event_id)
             or not exists (select 1 from kernel.document d where d.business_id = b and d.id = k.from_document_id)
             or not exists (select 1 from kernel.document d where d.business_id = b and d.id = k.to_document_id)) limit 1)
    union all
    (select 'document_status', s.document_id || ' status ' || s.seq, 'a status belongs to no event, or to no document'
       from kernel.document_status s
      where s.business_id = b
        and (not exists (select 1 from kernel.event v where v.business_id = b and v.id = s.event_id)
             or not exists (select 1 from kernel.document d where d.business_id = b and d.id = s.document_id)) limit 1)
    union all
    -- the one column of a document no event covers: it is the last of its statuses, which are covered
    (select 'document', d.number, 'the status of a document is not the last it was given' from kernel.document d
      where d.business_id = b
        and d.status is distinct from (select s.status from kernel.document_status s
                                        where s.business_id = b and s.document_id = d.id order by s.seq desc limit 1) limit 1)
  ) x limit 1;
  if found.at is not null then
    return pg_catalog.jsonb_build_object('ok', false, 'table', found.at, 'row', found.row,
      'problem', pg_catalog.format('%s: %s in %s', found.what, found.row, found.at));
  end if;
  select pg_catalog.min(e.seq) into first_covered from kernel.event e where e.business_id = b and e.form = 3;
  before := coalesce(first_covered - 1, (select pg_catalog.max(e.seq) from kernel.event e where e.business_id = b), 0);
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('ok', true, 'covered_from', first_covered,
    'note', case when before > 0 then pg_catalog.format('events 1 to %s are from an earlier version: a change to what they wrote '
                                                        'in the books, something added to it, or a change to their reason, source '
                                                        'or time is not found',
                                                        pg_catalog.to_char(before, 'FM999,999,999,999')) end));
end;
$$;

-- The whole of it in one statement: the events, then the rows.
create or replace function kernel.verify_chain(b uuid) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  events jsonb := kernel.verify_chain_part(b, 0, null, 0, 2147483647);
  books jsonb;
begin
  if not (events ->> 'ok')::boolean then
    return events;
  end if;
  books := kernel.verify_rows(b);
  if not (books ->> 'ok')::boolean then
    return books;
  end if;
  return books || pg_catalog.jsonb_build_object('events', events -> 'checked', 'latest_hash', events -> 'last_hash');
end;
$$;

-- ---------------------------------------------------------------- a key sent again

-- Whether what is sent under a key is what its event was given, by the digest of the inputs: true or false. An event that an
-- erasure emptied can't tell any more, and is answered by its key, its command and its actor alone. Null where the caller
-- compares by itself: there is no such event, or one hashed before SHA-512, or without a digest.
create function kernel.same_inputs(b uuid, key text, digest text) returns boolean
language sql stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select case when e.form = 3 and e.inputs_salt is not null then e.inputs_digest = kernel.salted(e.inputs_salt, $3)
              when kernel.emptied(e.business_id, e.seq, 'digests_emptied') then true
              when e.form is null and e.hash_alg = 'sha512' then e.inputs_digest = $3 end
    from kernel.event e
   where e.business_id = $1 and e.idempotency_key = $2
$$;

-- A request for approval kept a plain digest of its inputs, which nothing read: it keeps none.
alter table control.pending_command disable trigger pending_command_moves;
update control.pending_command set inputs_digest = null where inputs_digest is not null;
alter table control.pending_command enable trigger pending_command_moves;
alter table control.pending_command add constraint pending_command_keeps_no_digest check (inputs_digest is null);
-- A refusal keeps one, to know the same request again; an erasure empties it.
alter table control.refused_key alter column inputs_digest drop not null;

-- ---------------------------------------------------------------- the erasure

-- 0080's: under a redaction an event's reason may go, whole, and its salt goes with it; and the salt of its inputs, or, of an
-- event from before, the plain digest itself. Nothing else of it moves.
create or replace function kernel.event_reason_goes() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if old.reason is not null and new.reason is null then
    new.reason_salt := null;
  end if;
  if pg_catalog.current_setting('ledger.redacting', true) = 'yes'
     and (new.reason is null or new.reason = old.reason)
     -- the salt is as it was, or it goes together with its reason. An event from before never had one, and may keep its reason
     and (new.reason_salt is not distinct from old.reason_salt or (new.reason_salt is null and new.reason is null))
     and (new.inputs_salt is null or new.inputs_salt = old.inputs_salt)
     and (new.inputs_digest is not distinct from old.inputs_digest or (old.form is null and new.inputs_digest is null))
     and pg_catalog.to_jsonb(new) - '{reason,reason_salt,inputs_salt,inputs_digest}'::text[]
         = pg_catalog.to_jsonb(old) - '{reason,reason_salt,inputs_salt,inputs_digest}'::text[] then
    return new;
  end if;
  perform kernel.refuse('history.unchangeable', pg_catalog.jsonb_build_object('table', tg_table_name, 'operation', tg_op),
    'of an event only its reason and the salt of its inputs go, whole, and only when a person is erased');
  return null;
end;
$$;

-- Erase a person: who else has the same phone or e-mail (0081), the erasure itself (0080), and then the digests of what was sent
-- about them, against which somebody with the database could try a guess. The one door for the service. Its event names the
-- events it emptied by number, `digests_emptied` beside `reasons_blanked`: without that the verification takes them for damaged.
create function kernel.erase_person(code text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  same jsonb := kernel.same_contact(code);
  done jsonb := kernel.redact_party(code);
  ids uuid[];
  codes text;
  quick text;
  seqs jsonb;
begin
  select pg_catalog.array_agg(p.id),
         pg_catalog.string_agg('(?<![[:alnum:]._-])' || pg_catalog.regexp_replace(p.code, '([^[:alnum:]])', '\\\1', 'g') || '(?![[:alnum:]_-])', '|'),
         pg_catalog.string_agg(pg_catalog.regexp_replace(p.code, '([^[:alnum:]])', '\\\1', 'g'), '|')
    into ids, codes, quick
    from kernel.party o join kernel.party p on p.business_id = o.business_id
         and coalesce(p.merged_into_id, p.id) = coalesce(o.merged_into_id, o.id)
   where o.business_id = b and pg_catalog.upper(o.code) = pg_catalog.upper(code);
  perform pg_catalog.set_config('ledger.redacting', 'yes', true);
  with about as (
    -- what made their versions and personal fields; what names their code; and what asked for an approval about them, a request
    -- for a party that was never made included: its phone was blanked just now
    select v.created_event_id as id from kernel.party_version v where v.business_id = b and v.party_id = any (ids)
    union select c.created_event_id from kernel.record_custom_personal c
           where c.business_id = b and c.kind = 'party' and c.record_id = any (ids)
    union select e.id from kernel.event e
           where e.business_id = b and (e.inputs::text ~* quick and e.inputs::text ~* codes or e.result::text ~* quick and e.result::text ~* codes)
    union select p.request_event_id from control.pending_command p
           where p.business_id = b and (p.inputs::text ~* codes or pg_catalog.strpos(p.inputs::text, '[redacted]') > 0)
  ), gone as (
    update kernel.event e set inputs_salt = null, inputs_digest = case when e.form = 3 then e.inputs_digest end
     where e.business_id = b and e.id in (select a.id from about a)
       and (e.inputs_salt is not null or (e.form is null and e.inputs_digest is not null)) returning e.seq)
  select coalesce(pg_catalog.jsonb_agg(g.seq order by g.seq), '[]'::jsonb) into seqs from gone g;
  -- whose refusals these are can't be told from a digest: each is known by its key, its command and its actor from now on
  update control.refused_key r set inputs_digest = null where r.business_id = b and r.inputs_digest is not null;
  perform pg_catalog.set_config('ledger.redacting', '', true);
  return done || pg_catalog.jsonb_build_object('digests_emptied', seqs, 'same_contact', same);
end;
$$;

-- ---------------------------------------------------------------- who may call what

revoke all on function kernel.part(text, text), kernel.moment(timestamptz), kernel.salt(), kernel.salted(bytea, text),
  kernel.wrote(uuid, uuid), kernel.event_hash(kernel.event, text), kernel.emptied(uuid, bigint, text),
  kernel.event_fault(kernel.event), kernel.verify_chain_part(uuid, bigint, bytea, integer, integer), kernel.verify_rows(uuid),
  kernel.same_inputs(uuid, text, text), kernel.erase_person(text) from public;
revoke all on function kernel.redact_party(text), kernel.same_contact(text) from ledger_app;
grant execute on function kernel.verify_chain_part(uuid, bigint, bytea, integer, integer), kernel.verify_rows(uuid),
  kernel.same_inputs(uuid, text, text), kernel.erase_person(text) to ledger_app;
