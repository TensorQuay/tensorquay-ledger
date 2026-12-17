-- M5, task 6: rules of the expression kind (design m5-dictionary-rules-calculations.md, sections 6.4, 6.5 and "Task 6
-- in detail"). A rule's condition is an expression, checked by the gate when the rule is saved and judged by the gate
-- on the facts of each command it applies to. M4's thresholds and their functions stay as they are.

-- A refusal of permission from the kernel: exit 5, as the gate's own (the gate reads LG005 as forbidden).
create function kernel.forbid(message text) returns void
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  raise exception using errcode = 'LG005', message = message;
end;
$$;

-- A rule of the expression kind, of a layer, written in this command's event: the text and the currency of its
-- condition, as the gate checked them.
create function control.set_expression_rule(r jsonb, layer text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  unit_id uuid;
  roles text[] := '{}';
  role_code text;
begin
  if code is null or r ->> 'applies_to' is null or r ->> 'effect' is null
     or coalesce(pg_catalog.btrim(r ->> 'condition'), '') = '' then
    perform kernel.invalid('a rule needs a code, what it applies to, an effect and a condition');
  end if;
  if r ->> 'effect' not in ('refuse', 'approval', 'warn') then
    perform kernel.invalid(pg_catalog.format('rule %s: the effect is refuse, approval or warn', code));
  end if;
  if layer not in ('module', 'country', 'trade', 'business') then
    perform kernel.invalid(pg_catalog.format('rule %s: the layer is module, country, trade or business', code));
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
    insert into control.rule (business_id, code, layer, org_unit_id, applies_to, kind, condition, effect, roles,
                              valid_from, valid_to, expires_after, created_event_id)
    values (b, code, layer, unit_id, r ->> 'applies_to', 'expression',
            pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('text', r ->> 'condition',
                                                                        'currency', upper(r ->> 'currency'))),
            r ->> 'effect', roles, (r ->> 'valid_from')::date, (r ->> 'valid_to')::date,
            coalesce((r ->> 'expires_after')::interval, interval '7 days'), ev);
  exception when check_violation then
    perform kernel.invalid(pg_catalog.format(
      'rule %s is not well formed: a code is lower-case letters, digits, dots and dashes; it applies to command:<name>, group:<name> or *; its last day is not before its first',
      code));
  end;
  return pg_catalog.jsonb_build_object('kind', 'rule', 'code', code, 'layer', layer);
end;
$$;

-- `rule.set`: a business writes business rules only; a threshold or a condition (M4's function is unchanged).
create function control.set_any_rule(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  if coalesce(r ->> 'layer', 'business') <> 'business' then
    perform kernel.forbid(pg_catalog.format(
      'a business sets business rules: a rule of the %s layer is written by the installer', r ->> 'layer'));
  end if;
  if r ? 'condition' then
    return control.set_expression_rule(r, 'business');
  end if;
  return control.set_rule(r);
end;
$$;

-- The installer's rules (design, section 13): module, country and trade rules, written at set-up by the database's
-- owner, never by the service. The rule and its own event, by the owner.
create function control.install_rule(r jsonb) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
declare
  written jsonb := control.set_expression_rule(r, coalesce(r ->> 'layer', 'module'));
begin
  perform kernel.append_event(pg_catalog.jsonb_build_object(
    'command', 'rule.install', 'inputs', r, 'result', written, 'actor', 'owner',
    'idempotency_key', 'install:' || (r ->> 'code') || ':' || kernel.current_event_id(),
    'correlation_id', 'rule.install-' || kernel.current_event_id()));
  return written;
end;
$$;

-- The live expression rules that apply to a command: what they apply to, the command's own date, the unit it landed in
-- and those above it, the roles of its actor or person. facts: {command, group, actor, person?, units, date}.
create function control.expression_rules(facts jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'code', x.code, 'layer', x.layer, 'effect', x.effect, 'applies_to', x.applies_to, 'roles', x.roles,
           'text', x.condition ->> 'text', 'currency', x.condition ->> 'currency',
           'expires_after', x.expires_after::text) order by x.code), '[]'::jsonb)
    from control.rule x
   where x.business_id = foundation.current_business() and x.retired_event_id is null and x.kind = 'expression'
     and (x.applies_to = '*' or x.applies_to = 'command:' || (facts ->> 'command')
          or x.applies_to = 'group:' || (facts ->> 'group'))
     and (x.valid_from is null or x.valid_from <= (facts ->> 'date')::date)
     and (x.valid_to is null or x.valid_to >= (facts ->> 'date')::date)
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
$$;

-- The facts of a command the gate cannot read from its inputs: the codes of the units it landed in, the live roles of
-- its actor, and the business's today. facts: {actor, units}.
create function control.command_context(facts jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.jsonb_build_object(
    'units', coalesce((select pg_catalog.jsonb_agg(u.code order by u.path) from foundation.org_unit u
                        where u.business_id = foundation.current_business()
                          and u.id::text in (select pg_catalog.jsonb_array_elements_text(coalesce(facts -> 'units', '[]'::jsonb)))),
                      '[]'::jsonb),
    'roles', coalesce((select pg_catalog.jsonb_agg(distinct g.role_code) from control.role_grant g
                        join foundation.actor a on a.business_id = g.business_id and a.id = g.actor_id
                       where g.business_id = foundation.current_business() and a.code = facts ->> 'actor'
                         and g.revoked_at is null
                         and (g.valid_from is null or g.valid_from <= pg_catalog.clock_timestamp())
                         and (g.valid_to is null or g.valid_to > pg_catalog.clock_timestamp())), '[]'::jsonb),
    'today', (select (pg_catalog.now() at time zone z.time_zone)::date::text from foundation.business z
               where z.id = foundation.current_business()))
$$;

revoke all on function control.install_rule(jsonb) from public;
grant execute on function control.set_any_rule(jsonb) to ledger_app;
grant execute on function control.expression_rules(jsonb) to ledger_app;
grant execute on function control.command_context(jsonb) to ledger_app;
