-- 0054: the approval page's sessions and the checks of a code (milestone M7, task 10b, part 2;
-- docs/design/m7-shared-services.md, "T10b-2 in detail").
--
-- A person signs in on the page with their name and a code from their app. The service checks the code against the
-- sealed secret it alone can open; the database keeps what must hold under two sign-ins at once: the last step used
-- (a code works once), the wrong codes counted within 15 minutes, and the lock the fifth of them sets for 15 minutes.
-- A right code opens a session: one person, one request, 10 minutes, its token and its form's token kept as their
-- SHA-512 digests; a session decides once.

create table foundation.page_session (
  business_id     uuid not null references foundation.business (id),
  id              uuid not null default uuidv7(),
  actor_id        uuid not null,
  request         text not null,
  token_digest    bytea not null check (pg_catalog.length(token_digest) = 64),
  form_digest     bytea not null check (pg_catalog.length(form_digest) = 64),
  hash_alg        text not null default 'sha512' check (hash_alg = 'sha512'),
  created_at      timestamptz not null default clock_timestamp(),
  expires_at      timestamptz not null,
  decision        text check (decision in ('approve', 'reject')),
  decided_at      timestamptz,
  primary key (business_id, id),
  unique (business_id, token_digest),
  foreign key (business_id, actor_id) references foundation.actor (business_id, id),
  check ((decision is null) = (decided_at is null))
);
revoke all on foundation.page_session from ledger_app;

-- What the gate needs to check a person's code: 'ready' with the sealed secret, its key's name, its hash and the last
-- step used; 'locked' while the person is locked out; 'none' for anyone not an enrolled, active person. The page
-- answers all three alike.
create function foundation.sign_in_code_of(who text)
returns table (status text, secret_sealed bytea, key_id text, hash_alg text, digits int, period int, last_step bigint)
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_column
declare
  b uuid := foundation.current_business();
  c record;
begin
  select s.secret_sealed, s.key_id, s.hash_alg, s.digits, s.period, s.last_step, s.locked_until
    into c
    from foundation.sign_in_code s join foundation.actor a on a.business_id = s.business_id and a.id = s.actor_id
   where s.business_id = b and a.code = who and a.kind = 'person' and a.status = 'active';
  if not found then
    return query select 'none'::text, null::bytea, null::text, null::text, null::int, null::int, null::bigint;
  elsif c.locked_until > pg_catalog.clock_timestamp() then
    return query select 'locked'::text, null::bytea, null::text, null::text, null::int, null::int, null::bigint;
  else
    return query select 'ready'::text, c.secret_sealed, c.key_id, c.hash_alg, c.digits, c.period, c.last_step;
  end if;
end;
$$;

-- A sign-in's outcome, under the row's lock: `step` is the step of a right code, null for a wrong one. 'ok' when the
-- step is later than the last one used (it becomes the last); otherwise the attempt counts as wrong: 'wrong', or
-- 'locked' when it is the fifth within 15 minutes (the person is then locked out for 15 minutes) or the person is
-- locked out already. Each wrong attempt goes to the access log; a lockout too.
create function foundation.record_sign_in(who text, step bigint) returns text
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  c record;
  now_at timestamptz := pg_catalog.clock_timestamp();
  counted int;
begin
  select s.actor_id, s.last_step, s.failures, s.first_failure_at, s.locked_until
    into c
    from foundation.sign_in_code s join foundation.actor a on a.business_id = s.business_id and a.id = s.actor_id
   where s.business_id = b and a.code = who
     for update of s;
  if not found then
    insert into control.access_log (business_id, what, subject) values (b, 'sign-in-code-failed', 'page:' || who);
    return 'wrong';
  end if;
  if c.locked_until > now_at then
    insert into control.access_log (business_id, actor_id, what, subject)
    values (b, c.actor_id, 'sign-in-code-failed', 'page:' || who);
    return 'locked';
  end if;
  if step is not null and step > c.last_step then
    update foundation.sign_in_code s
       set last_step = step, failures = 0, first_failure_at = null, locked_until = null
     where s.business_id = b and s.actor_id = c.actor_id;
    return 'ok';
  end if;
  -- a wrong code, or one already used: counted within a window of 15 minutes from the first
  if c.first_failure_at is null or c.first_failure_at <= now_at - interval '15 minutes' then
    counted := 1;
    update foundation.sign_in_code s set failures = 1, first_failure_at = now_at
     where s.business_id = b and s.actor_id = c.actor_id;
  else
    counted := c.failures + 1;
    update foundation.sign_in_code s set failures = counted
     where s.business_id = b and s.actor_id = c.actor_id;
  end if;
  insert into control.access_log (business_id, actor_id, what, subject)
  values (b, c.actor_id, 'sign-in-code-failed', 'page:' || who);
  if counted >= 5 then
    update foundation.sign_in_code s set locked_until = now_at + interval '15 minutes'
     where s.business_id = b and s.actor_id = c.actor_id;
    insert into control.access_log (business_id, actor_id, what, subject)
    values (b, c.actor_id, 'sign-in-locked', 'page:' || who);
    return 'locked';
  end if;
  return 'wrong';
end;
$$;

-- A session for one person and one request, for 10 minutes.
create function foundation.open_page_session(who text, request text, token bytea, form bytea) returns uuid
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  actor uuid;
  made uuid;
begin
  select a.id into actor from foundation.actor a
   where a.business_id = b and a.code = who and a.kind = 'person' and a.status = 'active';
  if not found then
    raise exception 'no active person %', who;
  end if;
  insert into foundation.page_session (business_id, actor_id, request, token_digest, form_digest, expires_at)
  values (b, actor, request, token, form, pg_catalog.clock_timestamp() + interval '10 minutes')
  returning id into made;
  return made;
end;
$$;

-- A session's person, if the token is one, for this request, unexpired and its person still an active person: with
-- the session's id, whether the form's token is its own, and the decision it made, if any.
-- (Its parameters are named apart from the table's columns: in a function of SQL, a column wins over a parameter of
-- the same name, and `p.request = request` would hold for every session. Found by the page's test.)
create function foundation.page_session_of(session_token bytea, asked text, form_token bytea)
returns table (session_id uuid, actor text, form_ok boolean, decision text)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select p.id, a.code, form_token is not null and p.form_digest = form_token, p.decision
    from foundation.page_session p
    join foundation.actor a on a.business_id = p.business_id and a.id = p.actor_id
   where p.business_id = foundation.current_business() and p.token_digest = session_token and p.request = asked
     and p.expires_at > pg_catalog.clock_timestamp() and a.status = 'active'
$$;

-- A session's one decision: kept the first time; the same decision again is 'same', another one 'other'.
create function foundation.decide_page_session(session uuid, made text) returns text
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  was text;
begin
  select p.decision into was from foundation.page_session p where p.business_id = b and p.id = session for update;
  if not found then
    return 'none';
  end if;
  if was is null then
    update foundation.page_session p set decision = made, decided_at = pg_catalog.clock_timestamp()
     where p.business_id = b and p.id = session;
    return 'first';
  end if;
  return case when was = made then 'same' else 'other' end;
end;
$$;

grant execute on function foundation.sign_in_code_of(text) to ledger_app;
grant execute on function foundation.record_sign_in(text, bigint) to ledger_app;
grant execute on function foundation.open_page_session(text, text, bytea, bytea) to ledger_app;
grant execute on function foundation.page_session_of(bytea, text, bytea) to ledger_app;
grant execute on function foundation.decide_page_session(uuid, text) to ledger_app;
