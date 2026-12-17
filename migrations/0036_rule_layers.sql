-- M7, task 1a: a rule belongs to its layer (design m7-shared-services.md, "Task 1a in detail"; cases RUL-015 to RUL-020).
-- M5 promised that a lower layer cannot loosen a higher one, and held it in two ways: the rules of every layer apply
-- together, and a business cannot write a rule above its own layer. But a rule was replaced and retired by its code
-- alone: a business that saved a rule under a module rule's code retired the module rule, and rule.retire retired any
-- live rule. This migration:
--   - keeps a code in one layer at a time, whatever function writes the rule (a trigger on the table);
--   - lets rule.retire retire the business's own rules only;
--   - gives the installer its own door to retire a rule of the pack layers (owner only, as control.install_rule is).

-- A rule is replaced by retiring the live one and writing the new one, both by one event. The new one may not be of
-- another layer than the one that event retired.
create function control.rule_keeps_its_layer() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
declare
  held text;
begin
  select o.layer into held from control.rule o
   where o.business_id = new.business_id and o.code = new.code
     and o.retired_event_id = new.created_event_id and o.layer <> new.layer
   limit 1;
  if held is not null then
    perform kernel.forbid(pg_catalog.format(
      'the code %s belongs to a rule of the %s layer: a rule of the %s layer cannot take its place',
      new.code, held, new.layer));
  end if;
  return new;
end;
$$;
create trigger rule_keeps_its_layer before insert on control.rule
  for each row execute function control.rule_keeps_its_layer();

-- rule.retire, the business's: its own rules only. As 0019's, with the layer looked at first.
create or replace function control.retire_rule(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  held text;
begin
  select x.layer into held from control.rule x where x.business_id = b and x.code = code and x.retired_event_id is null;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no live rule %s', code));
  end if;
  if held <> 'business' then
    perform kernel.forbid(pg_catalog.format(
      'rule %s belongs to the %s layer: a business retires its own rules, and the installer retires that one', code, held));
  end if;
  update control.rule x set retired_event_id = ev where x.business_id = b and x.code = code and x.retired_event_id is null;
  return pg_catalog.jsonb_build_object('kind', 'rule', 'code', code, 'retired', true);
end;
$$;

-- The installer's door: a rule of the module, country or trade layer retired, with its own event, by the owner.
create function control.retire_installed_rule(code text) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  held text;
  retired jsonb;
begin
  select x.layer into held from control.rule x where x.business_id = b and x.code = code and x.retired_event_id is null;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no live rule %s', code));
  end if;
  if held = 'business' then
    perform kernel.invalid(pg_catalog.format(
      'rule %s is the business''s own: it retires it with rule.retire', code));
  end if;
  update control.rule x set retired_event_id = ev where x.business_id = b and x.code = code and x.retired_event_id is null;
  retired := pg_catalog.jsonb_build_object('kind', 'rule', 'code', code, 'layer', held, 'retired', true);
  perform kernel.append_event(pg_catalog.jsonb_build_object(
    'command', 'rule.uninstall', 'inputs', pg_catalog.jsonb_build_object('code', code), 'result', retired,
    'actor', 'owner', 'idempotency_key', 'uninstall:' || code || ':' || ev,
    'correlation_id', 'rule.uninstall-' || ev));
  return retired;
end;
$$;
revoke all on function control.retire_installed_rule(text) from public;
