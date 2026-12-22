-- A request keeps every rule that held it, and runs only for actors who are still active (milestone M8, after 0072).
-- An approval set aside one rule, the first that held the command: a second approval rule then stopped it, and the
-- request closed as refused, whoever approved. And disabling an actor left its waiting requests to run in its name.

-- Every rule that held the command, the first as before in rule_code.
alter table control.pending_command add column rules text[] not null default '{}';
-- (the table's trigger refuses a change of a request already decided: this one adds what it held all along)
alter table control.pending_command disable trigger user;
update control.pending_command set rules = array[rule_code];
alter table control.pending_command enable trigger user;
alter table control.pending_command add constraint pending_command_rules check (rules[1] = rule_code);

-- 0021's: a request's rules may only grow.
create or replace function control.pending_command_moves() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if old.status <> 'pending' then
    perform kernel.refuse('approval.not-pending', pg_catalog.jsonb_build_object('request', old.number, 'status', old.status),
      pg_catalog.format('the request %s is already %s', old.number, old.status));
  end if;
  if new.status <> 'expired' and old.expires_at <= pg_catalog.clock_timestamp() then
    perform kernel.refuse('approval.not-pending', pg_catalog.jsonb_build_object('request', old.number, 'status', 'expired'),
      pg_catalog.format('the request %s is past its time: it expires', old.number));
  end if;
  if new.number <> old.number or new.command <> old.command or new.inputs <> old.inputs or new.proposed_by <> old.proposed_by then
    perform kernel.invalid('a request keeps what it asks');
  end if;
  if not new.rules @> old.rules then
    perform kernel.invalid('a request keeps the rules that held it');
  end if;
  return new;
end;
$$;

-- 0020's: every rule that held it, and the shortest of their waits (a rule without one waits seven days).
create or replace function control.hold_command(h jsonb) returns jsonb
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
                                       rule_code, rules, units, approvers, request_event_id, expires_at)
  values (b, number, h ->> 'command', h -> 'inputs', h ->> 'inputs_digest', proposer, person, h -> 'rules' ->> 0,
          array(select pg_catalog.jsonb_array_elements_text(h -> 'rules')),
          coalesce((select pg_catalog.array_agg(x) from pg_catalog.jsonb_array_elements_text(h -> 'units') x), '{}'),
          coalesce(h -> 'approvers', '[]'::jsonb), ev,
          pg_catalog.clock_timestamp() + coalesce((
            select pg_catalog.min(coalesce(w.wait::interval, interval '7 days'))
              from pg_catalog.jsonb_array_elements_text(h -> 'waits') w(wait)), interval '7 days'));
  return pg_catalog.jsonb_build_object('request', number);
end;
$$;

-- 0020's: with every rule, and whether the proposer and its person are active.
create or replace function control.open_request(number text) returns jsonb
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
           'rule', p.rule_code, 'rules', pg_catalog.to_jsonb(p.rules),
           -- whether who asked, and whom they asked for, may still act at all
           'active', a.status = 'active' and coalesce(x.status, 'active') = 'active',
           'gone', case when a.status <> 'active' then a.code when x.status <> 'active' then x.code end,
           'units', pg_catalog.to_jsonb(p.units), 'approvers', p.approvers,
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

-- A pending request held by more rules than when it was asked: they are added, and it waits still. The service may call
-- it: it can only make a request that waits harder to approve, never take a rule away.
create function control.hold_by_more(number text, more jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  held text[];
begin
  update control.pending_command p
     set rules = p.rules || array(select r from pg_catalog.jsonb_array_elements_text($2) with ordinality m(r, n)
                                   where r <> all (p.rules) order by n)
   where p.business_id = foundation.current_business() and p.number = $1 and p.status = 'pending'
  returning p.rules into held;
  if held is null then
    perform kernel.invalid(pg_catalog.format('there is no request %s that waits', $1));
  end if;
  return pg_catalog.to_jsonb(held);
end;
$$;
revoke all on function control.hold_by_more(text, jsonb) from public;
grant execute on function control.hold_by_more(text, jsonb) to ledger_app;

-- 0020's: `except` is a list, every rule an approval sets aside.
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
       -- an approval sets aside the rules that held the command (M4, task 5; every one of them, M8)
       and not coalesce(facts -> 'except' ? x.code, false)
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
