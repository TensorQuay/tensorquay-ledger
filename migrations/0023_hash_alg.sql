-- 0023: every digest names its algorithm, and new digests are SHA-512 (milestone M5, task 1b; decision 0009;
-- docs/design/m5-dictionary-rules-calculations.md, "Task 1b in detail").
--
-- The rows already written keep their SHA-256 digests, byte for byte, and are labelled `sha256`, which is what they are.
-- From here on the chain, the inputs digests, held commands and new credentials use SHA-512. The verifier hashes each
-- event by its own label, and a `sha256` event after a `sha512` one is a fault: there is no way back down. No earlier
-- migration is edited.

-- the events: one label covers the row's hash and its inputs digest
alter table kernel.event add column hash_alg text not null default 'sha256' check (hash_alg in ('sha256', 'sha512'));
alter table kernel.event alter column hash_alg drop default;
alter table kernel.event drop constraint event_inputs_digest_check;
alter table kernel.event add constraint event_inputs_digest_check check (
  inputs_digest is null
  or (hash_alg = 'sha256' and inputs_digest ~ '^[0-9a-f]{64}$')
  or (hash_alg = 'sha512' and inputs_digest ~ '^[0-9a-f]{128}$'));

-- held commands: the label of their inputs digest; those held from now on are SHA-512
alter table control.pending_command add column hash_alg text not null default 'sha256' check (hash_alg in ('sha256', 'sha512'));
alter table control.pending_command alter column hash_alg set default 'sha512';
alter table control.pending_command add constraint pending_command_inputs_digest_check check (
  inputs_digest is null
  or (hash_alg = 'sha256' and inputs_digest ~ '^[0-9a-f]{64}$')
  or (hash_alg = 'sha512' and inputs_digest ~ '^[0-9a-f]{128}$'));

-- credentials: the label of the secret's digest, whose length follows it
alter table foundation.credential add column hash_alg text not null default 'sha256' check (hash_alg in ('sha256', 'sha512'));
alter table foundation.credential drop constraint credential_secret_digest_check;
alter table foundation.credential add constraint credential_secret_digest_check check (
  (hash_alg = 'sha256' and pg_catalog.length(secret_digest) = 32)
  or (hash_alg = 'sha512' and pg_catalog.length(secret_digest) = 64));

create or replace function kernel.verify_chain(b uuid) returns jsonb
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
  switched boolean := false;
  body text;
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
    body := coalesce(pg_catalog.encode(prev, 'hex'), '') || '|' || e.seq || '|' || e.id || '|' || e.command || '|'
            || e.inputs::text || '|' || e.result::text || '|' || e.actor_id || '|' || e.idempotency_key
            || coalesce('|' || e.on_behalf_of, '') || coalesce('|approved:' || e.approved_by, '');
    -- each event by its own label; the label of a SHA-512 event is part of what it hashed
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
  return pg_catalog.jsonb_build_object('ok', true, 'events', n, 'latest_hash', pg_catalog.encode(prev, 'hex'));
end;
$$;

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

create or replace function foundation.verify_credential(credential uuid, secret text)
returns table (actor text, kind text, on_behalf_of text)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select a.code, a.kind, p.code
    from foundation.credential c
    join foundation.actor a on a.business_id = c.business_id and a.id = c.actor_id
    left join foundation.actor p on p.business_id = a.business_id and p.id = a.principal_id
   where c.business_id = foundation.current_business() and c.id = credential
     -- each credential by its own label: an old one keeps working until it is rotated (decision 0009)
     and c.secret_digest = case c.hash_alg when 'sha512' then sha512(convert_to(secret, 'UTF8'))
                                           else sha256(convert_to(secret, 'UTF8')) end
     and c.revoked_at is null and (c.expires_at is null or c.expires_at > clock_timestamp())
     and a.status = 'active' and a.kind in ('person', 'agent')
     and (a.principal_id is null or p.status = 'active')
$$;

create or replace function kernel.issue_credential(c jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  holder record;
  expires timestamptz;
  new_id uuid;
begin
  select x.id, x.code, x.kind, x.status into holder from foundation.actor x where x.business_id = b and x.code = c ->> 'actor';
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no actor %s', c ->> 'actor'));
  end if;
  if holder.kind not in ('person', 'agent') or holder.status <> 'active' then
    perform kernel.invalid(pg_catalog.format('%s cannot sign in: only an active person or agent holds a credential', holder.code));
  end if;
  if coalesce(c ->> 'secret', '') !~ '^[0-9a-f]{64}$' then
    perform kernel.invalid('a credential is made from a secret of 64 hexadecimal digits');
  end if;
  begin
    expires := (c ->> 'expires_at')::timestamptz;
  exception when others then
    perform kernel.invalid(pg_catalog.format('%s is not a time', c ->> 'expires_at'));
  end;
  insert into foundation.credential (business_id, actor_id, secret_digest, label, expires_at, created_event_id, hash_alg)
  values (b, holder.id, pg_catalog.sha512(pg_catalog.convert_to(c ->> 'secret', 'UTF8')), c ->> 'label', expires, ev,
          'sha512')
  returning id into new_id;
  perform kernel.raise_access_epoch();
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('kind', 'credential',
    'credential_id', pg_catalog.replace(new_id::text, '-', ''), 'actor', holder.code, 'expires_at', expires));
end;
$$;
