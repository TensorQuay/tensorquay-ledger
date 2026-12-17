-- 0019: rules (milestone M4, task 4; docs/design/m4-gate-tql.md, section 5.3; decision 0007).
--
-- A rule has its final columns now: a layer, the unit it applies under, what it applies to (a command, a group of
-- commands, or everything), its dates, the roles it is for, a kind and a condition, and an effect: refuse, require
-- approval, or warn. M4 builds one kind, `threshold` (a fact over a bound); M5 adds `expression` behind the same seam.
-- A rule is changed by a new version: setting a code again retires the live rule of that code. Nothing is deleted.
--
-- control.judge(facts) gives every live rule that applies to a command and whose condition holds: the sums are taken
-- here, from the command's lines, so that the gate never computes with a number.

create table control.rule (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  code              text not null check (code ~ '^[a-z][a-z0-9._-]{0,62}$'),
  layer             text not null default 'business' check (layer in ('module', 'country', 'trade', 'business')),
  org_unit_id       uuid,
  applies_to        text not null check (applies_to ~ '^(command:[a-z]+(\.[a-z_]+)+|group:[a-z-]+|\*)$'),
  kind              text not null default 'threshold' check (kind in ('threshold', 'expression')),
  condition         jsonb not null,
  effect            text not null check (effect in ('refuse', 'approval', 'warn')),
  roles             text[] not null default '{}',
  valid_from        date,
  valid_to          date,
  expires_after     interval not null default interval '7 days',
  created_event_id  uuid not null,
  retired_event_id  uuid,
  primary key (business_id, id),
  foreign key (business_id, org_unit_id) references foundation.org_unit (business_id, id),
  check (valid_from is null or valid_to is null or valid_to >= valid_from),
  check (kind <> 'threshold' or (condition ->> 'fact' in ('amount_minor', 'quantity') and condition ? 'over'
         and (condition ->> 'fact' <> 'amount_minor' or condition ? 'currency')))
);
create unique index rule_code_live on control.rule (business_id, code) where retired_event_id is null;

create function control.set_rule(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  fact text := r ->> 'fact';
  bound numeric;
  unit_id uuid;
  roles text[] := '{}';
  role_code text;
begin
  if code is null or r ->> 'applies_to' is null or r ->> 'effect' is null or fact is null or r ->> 'over' is null then
    perform kernel.invalid('a rule needs a code, what it applies to, an effect, a fact and the bound it is over');
  end if;
  if r ->> 'effect' not in ('refuse', 'approval', 'warn') then
    perform kernel.invalid(pg_catalog.format('rule %s: the effect is refuse, approval or warn', code));
  end if;
  if fact not in ('amount_minor', 'quantity') then
    perform kernel.invalid(pg_catalog.format('rule %s: the fact is amount_minor or quantity', code));
  end if;
  if fact = 'amount_minor' and r ->> 'currency' is null then
    perform kernel.invalid(pg_catalog.format('rule %s: an amount is in a currency: give its currency', code));
  end if;
  begin
    bound := (r ->> 'over')::numeric;
  exception when others then
    perform kernel.invalid(pg_catalog.format('rule %s: the bound is a number', code));
  end;
  if bound < 0 then
    perform kernel.invalid(pg_catalog.format('rule %s: the bound is not below zero', code));
  end if;
  if r ? 'unit' then
    select u.id into unit_id from foundation.org_unit u where u.business_id = b and u.code = upper(r ->> 'unit');
    if unit_id is null then
      perform kernel.invalid(pg_catalog.format('rule %s: there is no unit %s', code, r ->> 'unit'));
    end if;
  end if;
  for role_code in select pg_catalog.jsonb_array_elements_text(coalesce(r -> 'roles', '[]'::jsonb)) loop
    if not exists (select 1 from control.role x where x.business_id = b and x.code = role_code) then
      perform kernel.invalid(pg_catalog.format('rule %s: there is no role %s', code, role_code));
    end if;
    roles := roles || role_code;
  end loop;
  -- a new version of the rule: the live one of this code is retired by the same event
  update control.rule x set retired_event_id = ev where x.business_id = b and x.code = code and x.retired_event_id is null;
  begin
    insert into control.rule (business_id, code, org_unit_id, applies_to, condition, effect, roles, valid_from, valid_to,
                              expires_after, created_event_id)
    values (b, code, unit_id, r ->> 'applies_to',
            pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('fact', fact, 'currency', upper(r ->> 'currency'),
                                                                        'over', bound::text)),
            r ->> 'effect', roles, (r ->> 'valid_from')::date, (r ->> 'valid_to')::date,
            coalesce((r ->> 'expires_after')::interval, interval '7 days'), ev);
  exception when check_violation then
    perform kernel.invalid(pg_catalog.format(
      'rule %s is not well formed: a code is lower-case letters, digits, dots and dashes; it applies to command:<name>, group:<name> or *; its last day is not before its first',
      code));
  end;
  return pg_catalog.jsonb_build_object('kind', 'rule', 'code', code);
end;
$$;

create function control.retire_rule(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
begin
  update control.rule x set retired_event_id = ev where x.business_id = b and x.code = code and x.retired_event_id is null;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no live rule %s', code));
  end if;
  return pg_catalog.jsonb_build_object('kind', 'rule', 'code', code, 'retired', true);
end;
$$;

-- facts: {"command", "group", "actor", "person"?, "units": [the ids of the units it landed in], "lines": [...]}
create function control.judge(facts jsonb) returns jsonb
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

revoke all on function control.set_rule(jsonb) from public;
revoke all on function control.retire_rule(jsonb) from public;
revoke all on function control.judge(jsonb) from public;
grant execute on function control.set_rule(jsonb) to ledger_app;
grant execute on function control.retire_rule(jsonb) to ledger_app;
grant execute on function control.judge(jsonb) to ledger_app;
