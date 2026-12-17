-- 0053: the approval page's sign-in (milestone M7, task 10b; docs/design/m7-shared-services.md, "Task 10b in detail"
-- and "T10b-1 in detail").
--
-- A person signs in on the approval page with a code from an authenticator app (TOTP, RFC 6238). The service makes
-- the code's secret, seals it (AES-256-GCM, under a key the database never sees) and keeps it here sealed; a backup of
-- the database alone cannot make a code. The service checks a code; the database keeps what must hold under two
-- sign-ins at once. The service role reads and writes these tables only through the functions below.
--
-- An enrolment link is one row of foundation.sign_in_link: issued by signin.enrol (its token kept as its SHA-512
-- digest), opened once (the secret made then, sealed, waiting), confirmed by the gate's own step with a code. A
-- confirmed enrolment is the person's one row of foundation.sign_in_code.

create table foundation.sign_in_link (
  business_id         uuid not null references foundation.business (id),
  id                  uuid not null default uuidv7(),
  actor_id            uuid not null,
  token_digest        bytea not null check (pg_catalog.length(token_digest) = 64),
  hash_alg            text not null default 'sha512' check (hash_alg = 'sha512'),
  expires_at          timestamptz not null,
  created_event_id    uuid not null,
  opened_at           timestamptz,
  secret_sealed       bytea,
  seal_alg            text check (seal_alg = 'aes-256-gcm'),
  key_id              text,
  code_hash_alg       text check (code_hash_alg in ('sha1', 'sha256', 'sha512')),
  confirmed_event_id  uuid,
  primary key (business_id, id),
  unique (business_id, token_digest),
  foreign key (business_id, actor_id) references foundation.actor (business_id, id),
  -- opened is the moment the secret was made: the one is never there without the other
  check ((opened_at is null) = (secret_sealed is null)),
  check (confirmed_event_id is null or opened_at is not null)
);

create table foundation.sign_in_code (
  business_id         uuid not null references foundation.business (id),
  actor_id            uuid not null,
  secret_sealed       bytea not null,
  seal_alg            text not null check (seal_alg = 'aes-256-gcm'),
  key_id              text not null,
  hash_alg            text not null check (hash_alg in ('sha1', 'sha256', 'sha512')),
  digits              int not null default 6 check (digits between 6 and 8),
  period              int not null default 30 check (period between 15 and 120),
  link_id             uuid not null,
  confirmed_event_id  uuid not null,
  confirmed_at        timestamptz not null default clock_timestamp(),
  last_step           bigint not null,
  failures            int not null default 0,
  first_failure_at    timestamptz,
  locked_until        timestamptz,
  primary key (business_id, actor_id),
  foreign key (business_id, actor_id) references foundation.actor (business_id, id),
  foreign key (business_id, link_id) references foundation.sign_in_link (business_id, id)
);

-- nothing of either table is read or written by the service role but through the functions below
revoke all on foundation.sign_in_link, foundation.sign_in_code from ledger_app;

-- a wrong code, and a person locked out by wrong codes, are refusals: kept where a refused credential is
alter table control.access_log drop constraint access_log_what_check;
alter table control.access_log add constraint access_log_what_check
  check (what in ('sign-in-failed', 'read-personal', 'sign-in-code-failed', 'sign-in-locked'));

-- signin.enrol: a link for an active person, valid for 24 hours. The token is made by the handler and shown once in
-- the reply; the event keeps the actor, the link and its expiry.
create function kernel.enrol_sign_in(c jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  who record;
  digest bytea;
  new_id uuid;
  expires timestamptz := pg_catalog.clock_timestamp() + interval '24 hours';
begin
  select x.id, x.code, x.kind, x.status into who from foundation.actor x where x.business_id = b and x.code = c ->> 'actor';
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no actor %s', c ->> 'actor'));
  end if;
  if who.kind <> 'person' then
    perform kernel.invalid(pg_catalog.format(
      '%s cannot be enrolled: only a person signs in on the approval page, never an agent or the service''s own actors',
      who.code));
  end if;
  if who.status <> 'active' then
    perform kernel.invalid(pg_catalog.format('%s cannot be enrolled: %s is not active', who.code, who.code));
  end if;
  if coalesce(c ->> 'token_digest', '') !~ '^[0-9a-f]{128}$' then
    perform kernel.invalid('an enrolment link is kept as the SHA-512 digest of its token');
  end if;
  digest := pg_catalog.decode(c ->> 'token_digest', 'hex');
  insert into foundation.sign_in_link (business_id, actor_id, token_digest, expires_at, created_event_id)
  values (b, who.id, digest, expires, ev)
  returning id into new_id;
  return pg_catalog.jsonb_build_object('kind', 'sign-in link', 'actor', who.code,
    'link_id', pg_catalog.replace(new_id::text, '-', ''), 'expires_at', expires);
end;
$$;

-- Opening an enrolment link, once: the service made the secret and sealed it for this row; it is kept, waiting for
-- its confirmation. The answer says what the link is: 'open' (opened now: the actor and the business, for the app's
-- link), 'opened' (opened before, or confirmed), 'expired' (past its 24 hours, revoked, or its person no longer an
-- active person), 'unknown'. No event: nothing is enrolled yet.
create function foundation.open_enrolment(token bytea, sealed bytea, seal text, key text, code_hash text)
returns table (status text, actor text, business text, link_id uuid)
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_column
declare
  b uuid := foundation.current_business();
  l record;
begin
  select x.id, x.actor_id, x.expires_at, x.opened_at, a.code, a.kind, a.status as actor_status
    into l
    from foundation.sign_in_link x join foundation.actor a on a.business_id = x.business_id and a.id = x.actor_id
   where x.business_id = b and x.token_digest = token
     for update of x;
  if not found then
    return query select 'unknown'::text, null::text, null::text, null::uuid;
    return;
  end if;
  if l.opened_at is not null then
    return query select 'opened'::text, null::text, null::text, null::uuid;
    return;
  end if;
  if l.expires_at <= pg_catalog.clock_timestamp() or l.kind <> 'person' or l.actor_status <> 'active' then
    return query select 'expired'::text, null::text, null::text, null::uuid;
    return;
  end if;
  update foundation.sign_in_link x
     set opened_at = pg_catalog.clock_timestamp(), secret_sealed = sealed, seal_alg = seal, key_id = key,
         code_hash_alg = code_hash
   where x.business_id = b and x.id = l.id;
  return query select 'open'::text, l.code, (select f.name from foundation.business f where f.id = b), l.id;
end;
$$;

-- What a link is, and what an opened one waits for: its sealed secret, for the gate to check the confirming code.
-- 'waiting' only when it was opened, is unexpired and unconfirmed, and its person is still an active person;
-- 'unopened' with its person (the secret is sealed to them before it is kept); otherwise 'used', 'expired' or
-- 'unknown', with nothing else.
create function foundation.enrolment_waiting(token bytea)
returns table (status text, link_id uuid, actor text, secret_sealed bytea, seal_alg text, key_id text,
               code_hash_alg text)
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_column
declare
  b uuid := foundation.current_business();
  l record;
begin
  select x.id, x.expires_at, x.opened_at, x.confirmed_event_id, x.secret_sealed, x.seal_alg, x.key_id,
         x.code_hash_alg, a.code, a.kind, a.status as actor_status
    into l
    from foundation.sign_in_link x join foundation.actor a on a.business_id = x.business_id and a.id = x.actor_id
   where x.business_id = b and x.token_digest = token;
  if not found then
    return query select 'unknown'::text, null::uuid, null::text, null::bytea, null::text, null::text, null::text;
  elsif l.confirmed_event_id is not null then
    return query select 'used'::text, null::uuid, null::text, null::bytea, null::text, null::text, null::text;
  elsif l.expires_at <= pg_catalog.clock_timestamp() or l.kind <> 'person' or l.actor_status <> 'active' then
    return query select 'expired'::text, null::uuid, null::text, null::bytea, null::text, null::text, null::text;
  elsif l.opened_at is null then
    -- its person, for the secret to be sealed to before the link is opened
    return query select 'unopened'::text, l.id, l.code, null::bytea, null::text, null::text, null::text;
  else
    return query select 'waiting'::text, l.id, l.code, l.secret_sealed, l.seal_alg, l.key_id, l.code_hash_alg;
  end if;
end;
$$;

-- signin.confirm, the gate's own step (never a command of the API): run as the link's person, after the gate checked
-- the code. The enrolment replaces any earlier one; its last step is the confirming code's.
create function kernel.confirm_sign_in(c jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  me uuid := nullif(pg_catalog.current_setting('ledger.actor_id', true), '')::uuid;
  l record;
begin
  select x.id, x.actor_id, x.expires_at, x.opened_at, x.confirmed_event_id, x.secret_sealed, x.seal_alg, x.key_id,
         x.code_hash_alg, a.code
    into l
    from foundation.sign_in_link x join foundation.actor a on a.business_id = x.business_id and a.id = x.actor_id
   where x.business_id = b and x.id = (c ->> 'link')::uuid
     for update of x;
  if not found or l.opened_at is null or l.confirmed_event_id is not null
     or l.expires_at <= pg_catalog.clock_timestamp() then
    perform kernel.invalid('the enrolment link is not waiting for its confirmation');
  end if;
  if me is distinct from l.actor_id then
    perform kernel.invalid('an enrolment is confirmed by its own person only');
  end if;
  if coalesce(c ->> 'step', '') !~ '^[0-9]{1,18}$' then
    perform kernel.invalid('a confirmation names the step of its code');
  end if;
  insert into foundation.sign_in_code as s (business_id, actor_id, secret_sealed, seal_alg, key_id, hash_alg, link_id,
                                            confirmed_event_id, last_step)
  values (b, l.actor_id, l.secret_sealed, l.seal_alg, l.key_id, l.code_hash_alg, l.id, ev, (c ->> 'step')::bigint)
  on conflict (business_id, actor_id) do update
     set secret_sealed = excluded.secret_sealed, seal_alg = excluded.seal_alg, key_id = excluded.key_id,
         hash_alg = excluded.hash_alg, digits = 6, period = 30, link_id = excluded.link_id,
         confirmed_event_id = excluded.confirmed_event_id, confirmed_at = pg_catalog.clock_timestamp(),
         last_step = excluded.last_step, failures = 0, first_failure_at = null, locked_until = null;
  update foundation.sign_in_link x set confirmed_event_id = ev where x.business_id = b and x.id = l.id;
  return pg_catalog.jsonb_build_object('kind', 'sign-in', 'actor', l.code, 'enrolled', true,
    'link_id', pg_catalog.replace(l.id::text, '-', ''));
end;
$$;

-- signin.revoke: the person's enrolment ends at once, and their links not yet confirmed expire.
create function kernel.revoke_sign_in(c jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  who record;
  gone int;
begin
  select x.id, x.code into who from foundation.actor x where x.business_id = b and x.code = c ->> 'actor';
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no actor %s', c ->> 'actor'));
  end if;
  delete from foundation.sign_in_code s where s.business_id = b and s.actor_id = who.id;
  get diagnostics gone = row_count;
  update foundation.sign_in_link x set expires_at = least(x.expires_at, pg_catalog.clock_timestamp())
   where x.business_id = b and x.actor_id = who.id and x.confirmed_event_id is null;
  return pg_catalog.jsonb_build_object('kind', 'sign-in', 'actor', who.code, 'revoked', gone > 0);
end;
$$;

-- signin.list: who is enrolled, by which hash, since when, who is locked out until when, and who has a link waiting.
-- Never a secret or a digest.
create function control.sign_ins() returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'actor', a.code, 'hash_alg', s.hash_alg, 'digits', s.digits, 'period', s.period,
           'enrolled_at', s.confirmed_at,
           'locked_until', case when s.locked_until > pg_catalog.clock_timestamp() then s.locked_until end)
           order by a.code), '[]'::jsonb)
    from foundation.sign_in_code s
    join foundation.actor a on a.business_id = s.business_id and a.id = s.actor_id
   where s.business_id = foundation.current_business()
$$;

grant execute on function kernel.enrol_sign_in(jsonb) to ledger_app;
grant execute on function foundation.open_enrolment(bytea, bytea, text, text, text) to ledger_app;
grant execute on function foundation.enrolment_waiting(bytea) to ledger_app;
grant execute on function kernel.confirm_sign_in(jsonb) to ledger_app;
grant execute on function kernel.revoke_sign_in(jsonb) to ledger_app;
grant execute on function control.sign_ins() to ledger_app;
