-- M2, task 1: parties, with versions and roles. Written after its tests (crates/ledger-gate/tests/parties.rs).
--
-- A party is identity only; what it is called and how to reach it is in its versions, the one place personal values
-- are kept. The roles a party may have are data: rows of party_role_kind, four of which ship with every business.

create table kernel.party_role_kind (
  business_id  uuid not null references foundation.business (id),
  role         text not null check (role ~ '^[a-z][a-z0-9_]{0,40}$'),
  primary key (business_id, role)
);

create table kernel.party (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  code              text not null check (code ~ '^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$'),
  kind              text not null check (kind in ('person', 'organisation')),
  created_event_id  uuid not null,
  primary key (business_id, id),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id)
    deferrable initially deferred
);
create unique index party_code_key on kernel.party (business_id, upper(code));

-- name, phone and email are personal: they are here and nowhere else, so that they can be blanked (task 8)
create table kernel.party_version (
  business_id             uuid not null references foundation.business (id),
  party_id                uuid not null,
  version                 integer not null check (version >= 1),
  name                    text not null check (length(btrim(name)) > 0),
  phone                   text,
  email                   text,
  valid_from              timestamptz not null,
  created_event_id        uuid not null,
  superseded_by_event_id  uuid,
  primary key (business_id, party_id, version),
  foreign key (business_id, party_id) references kernel.party (business_id, id),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id)
    deferrable initially deferred,
  foreign key (business_id, superseded_by_event_id) references kernel.event (business_id, id)
    deferrable initially deferred
);
create unique index party_version_current on kernel.party_version (business_id, party_id)
  where superseded_by_event_id is null;

create table kernel.party_role (
  business_id  uuid not null,
  party_id     uuid not null,
  role         text not null,
  primary key (business_id, party_id, role),
  foreign key (business_id, party_id) references kernel.party (business_id, id),
  foreign key (business_id, role) references kernel.party_role_kind (business_id, role)
);

-- The roles that ship with the core, for every business, now and when one is created.
create function kernel.ship_party_roles() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into kernel.party_role_kind (business_id, role)
  select new.id, r from pg_catalog.unnest(array['customer', 'supplier', 'employee', 'own_business']) as r;
  return new;
end;
$$;
create trigger business_ships_party_roles after insert on foundation.business
  for each row execute function kernel.ship_party_roles();
insert into kernel.party_role_kind (business_id, role)
select b.id, r from foundation.business b, pg_catalog.unnest(array['customer', 'supplier', 'employee', 'own_business']) as r;

-- The event keeps a digest of the inputs as they were sent. Its stored inputs may leave personal values out
-- (EVT-005), so a repeated request is recognised by the digest. The digest is a lookup aid, not part of the chain.
alter table kernel.event add column inputs_digest text check (inputs_digest ~ '^[0-9a-f]{64}$');

create or replace function kernel.add_record(kind text, record jsonb) returns jsonb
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
  party_kind text;
  role_word text;
  v_from timestamptz;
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

  elsif kind = 'party' then
    party_kind := record ->> 'kind';
    if party_kind is null or party_kind not in ('person', 'organisation') then
      perform kernel.invalid(pg_catalog.format('party %s: kind must be person or organisation', code));
    end if;
    if pg_catalog.jsonb_typeof(record -> 'roles') is distinct from 'array'
       or pg_catalog.jsonb_array_length(record -> 'roles') = 0 then
      perform kernel.invalid(pg_catalog.format('party %s needs at least one role', code));
    end if;
    for role_word in select pg_catalog.jsonb_array_elements_text(record -> 'roles') loop
      if not exists (select 1 from kernel.party_role_kind k where k.business_id = b and k.role = role_word) then
        perform kernel.invalid(pg_catalog.format('party %s: %s is not a party role of this business', code, role_word));
      end if;
    end loop;
    if exists (select 1 from kernel.party p where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(code)) then
      perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'party', 'code', code),
        pg_catalog.format('the code %s is already used by a party', code));
    end if;
    v_from := coalesce((record ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
    begin
      insert into kernel.party (business_id, code, kind, created_event_id)
      values (b, code, party_kind, ev)
      returning id into new_id;
      insert into kernel.party_version (business_id, party_id, version, name, phone, email, valid_from, created_event_id)
      values (b, new_id, 1, record ->> 'name', nullif(record ->> 'phone', ''), nullif(record ->> 'email', ''), v_from, ev);
      insert into kernel.party_role (business_id, party_id, role)
      select distinct b, new_id, r from pg_catalog.jsonb_array_elements_text(record -> 'roles') as r;
    exception when check_violation or not_null_violation then
      perform kernel.invalid(pg_catalog.format('party %s is not well formed', code));
    end;
    return pg_catalog.jsonb_build_object('kind', 'party', 'id', new_id, 'code', code, 'version', 1);

  else
    perform kernel.invalid(pg_catalog.format('%s is not a kind of record (account, item or party)', coalesce(kind, 'nothing')));
  end if;
  return null;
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
                              idempotency_key, correlation_id, prev_hash, hash, inputs_digest)
    values (b, next_seq, ev, event ->> 'command', coalesce(event -> 'inputs', '{}'::jsonb), coalesce(event -> 'result', '{}'::jsonb),
            actor, event ->> 'reason', event -> 'source', key, event ->> 'correlation_id', prev, h,
            event ->> 'inputs_digest');
  exception when check_violation then
    perform kernel.invalid('the event is not well formed');
  end;
  perform pg_catalog.set_config('ledger.event_written', 'yes', true);
  return pg_catalog.jsonb_build_object('id', ev, 'seq', next_seq, 'hash', pg_catalog.encode(h, 'hex'));
end;
$$;

-- A new version of a party: what is given replaces, what is not is kept; the version before is superseded.
create function kernel.add_version(kind text, change jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := change ->> 'code';
  pid uuid;
  pcode text;
  cur kernel.party_version;
  v_from timestamptz;
begin
  if kind is distinct from 'party' then
    perform kernel.invalid(pg_catalog.format('%s has no versions yet (party has)', coalesce(kind, 'nothing')));
  end if;
  select p.id, p.code into pid, pcode from kernel.party p
   where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(code);
  if pid is null then
    perform kernel.invalid(pg_catalog.format('the party %s does not exist', code));
  end if;
  if not (change ? 'name' or change ? 'phone' or change ? 'email') then
    perform kernel.invalid(pg_catalog.format('party %s: an update gives at least one of name, phone or email', code));
  end if;
  select * into cur from kernel.party_version v
   where v.business_id = b and v.party_id = pid and v.superseded_by_event_id is null
   for update;
  v_from := coalesce((change ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
  if v_from < cur.valid_from then
    perform kernel.invalid(pg_catalog.format(
      'party %s: a version cannot take effect before the one it follows (%s)', code, cur.valid_from));
  end if;
  update kernel.party_version v set superseded_by_event_id = ev
   where v.business_id = b and v.party_id = pid and v.version = cur.version;
  begin
    insert into kernel.party_version (business_id, party_id, version, name, phone, email, valid_from, created_event_id)
    values (b, pid, cur.version + 1,
            coalesce(change ->> 'name', cur.name),
            case when change ? 'phone' then nullif(change ->> 'phone', '') else cur.phone end,
            case when change ? 'email' then nullif(change ->> 'email', '') else cur.email end,
            v_from, ev);
  exception when check_violation or not_null_violation then
    perform kernel.invalid(pg_catalog.format('party %s: the new version is not well formed', code));
  end;
  return pg_catalog.jsonb_build_object('kind', 'party', 'id', pid, 'code', pcode, 'version', cur.version + 1);
end;
$$;

grant execute on function kernel.add_version(text, jsonb) to ledger_app;
