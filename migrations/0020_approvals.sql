-- 0020: approvals (milestone M4, task 5; docs/design/m4-gate-tql.md, sections 5.2 and 6.2; decision 0007).
--
-- A command a rule holds is kept as a request, numbered APR-000001 and on, with its inputs, its proposer (and the
-- person an agent acted for), the rule, the units it lands in, and who may approve. It is decided once: committed,
-- refused (approved but no longer valid), rejected, or expired. A transaction writes one event, so the event of an
-- approval is the held command's own, naming its proposer as the actor and the approver in `approved_by`; the hash
-- covers `approved_by` only where it is set, so every earlier event keeps its hash.

-- who approved, on the event
alter table kernel.event add column approved_by uuid,
  add foreign key (business_id, approved_by) references foundation.actor (business_id, id);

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
           || e.inputs::text || '|' || e.result::text || '|' || e.actor_id || '|' || e.idempotency_key
           || coalesce('|' || e.on_behalf_of, '') || coalesce('|approved:' || e.approved_by, ''), 'UTF8'));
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
  h := pg_catalog.sha256(pg_catalog.convert_to(
         coalesce(pg_catalog.encode(prev, 'hex'), '') || '|' || next_seq || '|' || ev || '|' || (event ->> 'command') || '|'
         || coalesce(event -> 'inputs', 'null'::jsonb)::text || '|' || coalesce(event -> 'result', 'null'::jsonb)::text || '|'
         || actor || '|' || key || coalesce('|' || for_whom, '') || coalesce('|approved:' || approver, ''), 'UTF8'));

  begin
    insert into kernel.event (business_id, seq, id, command, inputs, result, actor_id, reason, source,
                              idempotency_key, correlation_id, prev_hash, hash, inputs_digest, reverses_event_id, on_behalf_of,
                              approved_by)
    values (b, next_seq, ev, event ->> 'command', coalesce(event -> 'inputs', '{}'::jsonb), coalesce(event -> 'result', '{}'::jsonb),
            actor, event ->> 'reason', event -> 'source', key, event ->> 'correlation_id', prev, h,
            event ->> 'inputs_digest', nullif(pg_catalog.current_setting('ledger.reverses_event_id', true), '')::uuid, for_whom,
            approver);
  exception when check_violation then
    perform kernel.invalid('the event is not well formed');
  end;
  perform pg_catalog.set_config('ledger.event_written', 'yes', true);
  return pg_catalog.jsonb_build_object('id', ev, 'seq', next_seq, 'hash', pg_catalog.encode(h, 'hex'));
end;
$$;

create table control.pending_command (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  number            text not null check (number ~ '^APR-[0-9]{6,}$'),
  command           text not null,
  inputs            jsonb not null,
  inputs_digest     text,
  proposed_by       uuid not null,
  on_behalf_of      uuid,
  rule_code         text not null,
  units             text[] not null default '{}',
  approvers         jsonb not null default '[]',
  status            text not null default 'pending'
                    check (status in ('pending', 'committed', 'refused', 'rejected', 'expired')),
  reason            text,
  request_event_id  uuid not null,
  decided_by        uuid,
  decided_event_id  uuid,
  decided_at        timestamptz,
  expires_at        timestamptz not null,
  created_at        timestamptz not null default clock_timestamp(),
  primary key (business_id, id),
  unique (business_id, number),
  foreign key (business_id, proposed_by) references foundation.actor (business_id, id),
  foreign key (business_id, on_behalf_of) references foundation.actor (business_id, id),
  foreign key (business_id, decided_by) references foundation.actor (business_id, id)
);

-- a request moves out of pending once, and its history does not change after
create function control.pending_command_moves() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if old.status <> 'pending' then
    perform kernel.refuse('approval.not-pending', pg_catalog.jsonb_build_object('request', old.number, 'status', old.status),
      pg_catalog.format('the request %s is already %s', old.number, old.status));
  end if;
  if new.number <> old.number or new.command <> old.command or new.inputs <> old.inputs or new.proposed_by <> old.proposed_by then
    perform kernel.invalid('a request keeps what it asks');
  end if;
  return new;
end;
$$;
create trigger pending_command_moves before update on control.pending_command
  for each row execute function control.pending_command_moves();
create trigger pending_command_stays before delete or truncate on control.pending_command
  for each statement execute function kernel.refuse_change();

-- h: {command, inputs, inputs_digest, proposer, person?, rule, units, approvers, expires_after} -> {request}
create function control.hold_command(h jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  proposer uuid;
  person uuid;
  n bigint;
  number text;
begin
  select a.id into proposer from foundation.actor a where a.business_id = b and a.code = h ->> 'proposer';
  if proposer is null then
    perform kernel.invalid(pg_catalog.format('the actor %s does not exist', h ->> 'proposer'));
  end if;
  if h ->> 'person' is not null then
    select a.id into person from foundation.actor a where a.business_id = b and a.code = h ->> 'person';
  end if;
  -- one numbering at a time per business: no gap, no number twice
  perform pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended(b::text || '|APR', 0));
  select coalesce(pg_catalog.max(pg_catalog.substr(p.number, 5)::bigint), 0) + 1 into n
    from control.pending_command p where p.business_id = b;
  number := 'APR-' || pg_catalog.lpad(n::text, 6, '0');
  insert into control.pending_command (business_id, number, command, inputs, inputs_digest, proposed_by, on_behalf_of,
                                       rule_code, units, approvers, request_event_id, expires_at)
  values (b, number, h ->> 'command', h -> 'inputs', h ->> 'inputs_digest', proposer, person, h ->> 'rule',
          coalesce((select pg_catalog.array_agg(x) from pg_catalog.jsonb_array_elements_text(h -> 'units') x), '{}'),
          coalesce(h -> 'approvers', '[]'::jsonb), ev,
          pg_catalog.clock_timestamp() + coalesce((h ->> 'expires_after')::interval, interval '7 days'));
  return pg_catalog.jsonb_build_object('request', number);
end;
$$;

-- the request, locked until the transaction ends; or invalid if there is none
create function control.open_request(number text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  found jsonb;
begin
  select pg_catalog.jsonb_build_object('request', p.number, 'status', p.status, 'command', p.command, 'inputs', p.inputs,
           'inputs_digest', p.inputs_digest, 'proposer', a.code, 'proposer_kind', a.kind, 'person', x.code,
           'rule', p.rule_code, 'units', pg_catalog.to_jsonb(p.units), 'approvers', p.approvers,
           'expired', p.expires_at <= pg_catalog.clock_timestamp())
    into found
    from control.pending_command p
    join foundation.actor a on a.business_id = p.business_id and a.id = p.proposed_by
    left join foundation.actor x on x.business_id = p.business_id and x.id = p.on_behalf_of
   where p.business_id = b and p.number = number
     for update of p;
  if found is null then
    perform kernel.invalid(pg_catalog.format('there is no request %s', number));
  end if;
  return found;
end;
$$;

-- c: {request, status, decided_by, reason?}: the decision, by the event of this transaction
create function control.close_request(c jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  decider uuid;
begin
  select a.id into decider from foundation.actor a where a.business_id = b and a.code = c ->> 'decided_by';
  update control.pending_command p
     set status = c ->> 'status', decided_by = decider, decided_event_id = ev,
         decided_at = pg_catalog.clock_timestamp(), reason = c ->> 'reason'
   where p.business_id = b and p.number = c ->> 'request';
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no request %s', c ->> 'request'));
  end if;
  return pg_catalog.jsonb_build_object('request', c ->> 'request', 'status', c ->> 'status');
end;
$$;

-- who may decide a request landing in these units: people, not disabled, other than the proposer and its person,
-- holding a live grant of a permission for approval.approve that reaches every unit. Each one's own limits are
-- checked when it decides.
create function control.approvers(a jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(distinct who.code order by who.code), '[]'::jsonb)
    from foundation.actor who
   where who.business_id = foundation.current_business() and who.kind = 'person' and who.status = 'active'
     and who.code not in (coalesce(a ->> 'proposer', ''), coalesce(a ->> 'person', ''))
     and not exists (
       select 1 from pg_catalog.jsonb_array_elements_text(coalesce(a -> 'units', '[]'::jsonb)) unit
        where not exists (
          select 1 from control.role_grant g
            join control.permission p on p.business_id = g.business_id and p.role_code = g.role_code
           where g.business_id = who.business_id and g.actor_id = who.id and g.revoked_at is null
             and (g.valid_from is null or g.valid_from <= pg_catalog.clock_timestamp())
             and (g.valid_to is null or g.valid_to > pg_catalog.clock_timestamp())
             and p.resource in ('group:*', 'group:approval', 'command:approval.approve')
             and (p.scope_kind in ('all', 'own') or exists (
                   select 1 from control.role_grant_unit gu
                     join foundation.org_unit gun on gun.business_id = gu.business_id and gun.id = gu.org_unit_id
                     join foundation.org_unit u on u.business_id = gun.business_id and u.id::text = unit
                    where gu.business_id = g.business_id and gu.grant_id = g.id and starts_with(u.path, gun.path)))))
$$;

create or replace function control.ship_roles(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.role (business_id, code, name, for_kind, origin) values
    (b, 'owner', 'Owner', 'person', 'core'),
    (b, 'manager', 'Manager', 'person', 'core'),
    (b, 'staff', 'Staff', 'person', 'core'),
    (b, 'accountant', 'Accountant', 'person', 'core'),
    (b, 'assistant-agent', 'Assistant agent', 'agent', 'core'),
    (b, 'back-office-agent', 'Back-office agent', 'agent', 'core'),
    (b, 'job', 'The job worker', 'job', 'core');
  insert into control.permission (business_id, role_code, resource, scope_kind, allowed_inputs) values
    (b, 'owner', 'group:*', 'all', null),
    (b, 'manager', 'group:master-data', 'unit', null),
    (b, 'manager', 'group:master-data-read', 'unit', null),
    (b, 'manager', 'group:journal', 'unit', null),
    (b, 'manager', 'group:journal-read', 'unit', null),
    (b, 'manager', 'group:self', 'all', null),
    -- deciding held commands (M4, task 5): the manager where its grants reach, within its own limits; the owner
    -- through group:*; agents never
    (b, 'manager', 'group:approval', 'unit', null),
    (b, 'staff', 'group:master-data-read', 'unit', null),
    (b, 'staff', 'command:party.add', 'unit', '{"roles": ["customer"]}'),
    (b, 'staff', 'group:self', 'all', null),
    (b, 'accountant', 'group:master-data-read', 'all', null),
    (b, 'accountant', 'group:journal-read', 'all', null),
    (b, 'accountant', 'group:audit', 'all', null),
    (b, 'accountant', 'group:self', 'all', null),
    (b, 'assistant-agent', 'group:master-data-read', 'unit', null),
    (b, 'assistant-agent', 'command:party.add', 'unit', '{"roles": ["customer"]}'),
    (b, 'assistant-agent', 'group:self', 'all', null),
    (b, 'back-office-agent', 'group:master-data', 'unit', null),
    (b, 'back-office-agent', 'group:master-data-read', 'unit', null),
    (b, 'back-office-agent', 'group:journal', 'unit', null),
    (b, 'back-office-agent', 'group:journal-read', 'unit', null),
    (b, 'back-office-agent', 'group:self', 'all', null),
    (b, 'job', 'command:hold.void', 'all', null),
    -- field classes (M3, task 7): who sees a personal field or a cost; the owner holds every class through group:*
    (b, 'manager', 'class:personal', 'all', null),
    (b, 'manager', 'class:cost', 'all', null),
    (b, 'staff', 'class:personal', 'all', null),
    (b, 'accountant', 'class:cost', 'all', null),
    (b, 'assistant-agent', 'class:personal', 'all', null),
    (b, 'back-office-agent', 'class:personal', 'all', null),
    (b, 'back-office-agent', 'class:cost', 'all', null);
$$;

-- the rules, judged as in 0019, with the rule an approval sets aside left out
create or replace function control.judge(facts jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with this as (
    select z.id as business_id, (pg_catalog.now() at time zone z.time_zone)::date as day
      from foundation.business z where z.id = foundation.current_business()
  ),
  lines as (
    select l.value as line from pg_catalog.jsonb_array_elements(coalesce(facts -> 'lines', '[]'::jsonb)) l
  ),
  applying as (
    select x.code, x.layer, x.effect, x.roles, x.applies_to, x.expires_after, x.condition,
           case x.condition ->> 'fact'
             when 'amount_minor' then (
               select coalesce(pg_catalog.sum((line ->> 'amount_minor')::numeric), 0) from lines
                where (line ->> 'amount_minor')::numeric > 0
                  and upper(line ->> 'currency') = x.condition ->> 'currency')
             when 'quantity' then (
               select coalesce(pg_catalog.sum((line ->> 'quantity')::numeric), 0) from lines
                where (line ->> 'quantity')::numeric > 0)
           end as value
      from control.rule x
      join this on this.business_id = x.business_id
     where x.retired_event_id is null and x.kind = 'threshold'
       -- an approval sets aside the rule that held the command (M4, task 5)
       and (facts ->> 'except' is null or x.code <> facts ->> 'except')
       and (x.applies_to = '*' or x.applies_to = 'command:' || (facts ->> 'command')
            or x.applies_to = 'group:' || (facts ->> 'group'))
       and (x.valid_from is null or x.valid_from <= this.day) and (x.valid_to is null or x.valid_to >= this.day)
       and (x.org_unit_id is null or exists (
             select 1 from foundation.org_unit u
               join foundation.org_unit ru on ru.business_id = u.business_id and ru.id = x.org_unit_id
              where u.business_id = x.business_id and starts_with(u.path, ru.path)
                and u.id::text in (select pg_catalog.jsonb_array_elements_text(coalesce(facts -> 'units', '[]'::jsonb)))))
       and (pg_catalog.cardinality(x.roles) = 0 or exists (
             select 1 from control.role_grant g
               join foundation.actor a on a.business_id = g.business_id and a.id = g.actor_id
              where g.business_id = x.business_id and a.code in (facts ->> 'actor', facts ->> 'person')
                and g.role_code = any (x.roles) and g.revoked_at is null
                and (g.valid_from is null or g.valid_from <= pg_catalog.clock_timestamp())
                and (g.valid_to is null or g.valid_to > pg_catalog.clock_timestamp())))
  )
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'code', code, 'layer', layer, 'effect', effect, 'applies_to', applies_to, 'roles', roles,
           'fact', condition ->> 'fact', 'currency', condition ->> 'currency', 'over', condition ->> 'over',
           'value', value::text, 'expires_after', expires_after::text) order by code), '[]'::jsonb)
    from applying
   where value > (condition ->> 'over')::numeric
$$;

-- the starter roles that exist already: the manager decides where its grants reach
insert into control.permission (business_id, role_code, resource, scope_kind)
select r.business_id, 'manager', 'group:approval', 'unit' from control.role r where r.code = 'manager' and r.origin = 'core'
on conflict do nothing;

revoke all on function control.hold_command(jsonb) from public;
revoke all on function control.open_request(text) from public;
revoke all on function control.close_request(jsonb) from public;
revoke all on function control.approvers(jsonb) from public;
grant execute on function control.hold_command(jsonb) to ledger_app;
grant execute on function control.open_request(text) to ledger_app;
grant execute on function control.close_request(jsonb) to ledger_app;
grant execute on function control.approvers(jsonb) to ledger_app;
