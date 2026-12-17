-- M5, task 7: follow-ups (design m5-dictionary-rules-calculations.md, sections 5.2, 6.5, 7.4, 8.4 and "Task 7 in
-- detail"). A rule's effect may be a follow-up: a command run after the one it matched, once, by the job, as its own
-- command whose event names the first as its cause. A follow-up the gate refuses opens a task for a person.

alter table control.rule add column follow_up jsonb;
alter table control.rule drop constraint rule_effect_check;
alter table control.rule add constraint rule_effect_check check (effect in ('refuse', 'approval', 'warn', 'follow-up'));
alter table control.rule add constraint rule_follow_up_check
  check ((effect = 'follow-up') = (follow_up is not null and follow_up ? 'command'));

create table control.follow_up (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  rule_code         text not null,
  cause_event_id    uuid not null,
  command           text not null,
  inputs            jsonb not null check (jsonb_typeof(inputs) = 'object'),
  key               text not null,
  status            text not null default 'waiting' check (status in ('waiting', 'done', 'refused')),
  done_event_id     uuid,
  refused_event_id  uuid,
  reason            text,
  primary key (business_id, id),
  unique (business_id, key),
  foreign key (business_id, cause_event_id) references kernel.event (business_id, id) deferrable initially deferred,
  foreign key (business_id, done_event_id) references kernel.event (business_id, id) deferrable initially deferred,
  foreign key (business_id, refused_event_id) references kernel.event (business_id, id) deferrable initially deferred
);

-- a flag for a person: a refused follow-up now, a calculation's flag in task 8; closed by a command (task 9)
create table control.task (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  kind              text not null check (kind in ('follow-up', 'flag')),
  subject           jsonb not null,
  sentence          text not null,
  status            text not null default 'open' check (status in ('open', 'closed')),
  created_event_id  uuid not null,
  closed_event_id   uuid,
  note              text,
  primary key (business_id, id),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id) deferrable initially deferred,
  foreign key (business_id, closed_event_id) references kernel.event (business_id, id) deferrable initially deferred
);

-- The rule of the expression kind, as task 6 wrote it, with the follow-up: its command and its inputs, which the gate
-- checked names a command of its catalogue.
create or replace function control.set_expression_rule(r jsonb, layer text) returns jsonb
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
  follow jsonb;
begin
  if code is null or r ->> 'applies_to' is null or r ->> 'effect' is null
     or coalesce(pg_catalog.btrim(r ->> 'condition'), '') = '' then
    perform kernel.invalid('a rule needs a code, what it applies to, an effect and a condition');
  end if;
  if r ->> 'effect' not in ('refuse', 'approval', 'warn', 'follow-up') then
    perform kernel.invalid(pg_catalog.format('rule %s: the effect is refuse, approval, warn or follow-up', code));
  end if;
  if r ->> 'effect' = 'follow-up' then
    if coalesce(r ->> 'follow_command', '') = '' then
      perform kernel.invalid(pg_catalog.format('rule %s: a follow-up names the command it runs', code));
    end if;
    follow := pg_catalog.jsonb_build_object('command', r ->> 'follow_command',
                                            'inputs', coalesce(r -> 'follow_inputs', '{}'::jsonb));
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
                              valid_from, valid_to, expires_after, created_event_id, follow_up)
    values (b, code, layer, unit_id, r ->> 'applies_to', 'expression',
            pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('text', r ->> 'condition',
                                                                        'currency', upper(r ->> 'currency'))),
            r ->> 'effect', roles, (r ->> 'valid_from')::date, (r ->> 'valid_to')::date,
            coalesce((r ->> 'expires_after')::interval, interval '7 days'), ev, follow);
  exception when check_violation then
    perform kernel.invalid(pg_catalog.format(
      'rule %s is not well formed: a code is lower-case letters, digits, dots and dashes; it applies to command:<name>, group:<name> or *; its last day is not before its first',
      code));
  end;
  return pg_catalog.jsonb_build_object('kind', 'rule', 'code', code, 'layer', layer);
end;
$$;

-- A follow-up a rule asked for, written with the command that caused it: its inputs filled in from the cause's
-- (a text written {name} is the cause's input of that name), its key follow:<cause event>:<rule>.
create function control.add_follow_up(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  follow jsonb;
  filled jsonb := '{}'::jsonb;
  name text;
  written jsonb;
  key text;
begin
  select x.follow_up into follow from control.rule x
   where x.business_id = b and x.code = d ->> 'rule' and x.retired_event_id is null and x.effect = 'follow-up';
  if follow is null then
    perform kernel.invalid(pg_catalog.format('there is no live follow-up rule %s', d ->> 'rule'));
  end if;
  for name, written in select * from pg_catalog.jsonb_each(follow -> 'inputs') loop
    if pg_catalog.jsonb_typeof(written) = 'string' and (written #>> '{}') ~ '^\{[a-z_]+\}$' then
      if d -> 'inputs' ? pg_catalog.btrim(written #>> '{}', '{}') then
        filled := filled || pg_catalog.jsonb_build_object(name, d -> 'inputs' -> pg_catalog.btrim(written #>> '{}', '{}'));
      end if;
    else
      filled := filled || pg_catalog.jsonb_build_object(name, written);
    end if;
  end loop;
  key := 'follow:' || ev || ':' || (d ->> 'rule');
  insert into control.follow_up (business_id, rule_code, cause_event_id, command, inputs, key)
  values (b, d ->> 'rule', ev, follow ->> 'command', filled, key);
  return pg_catalog.jsonb_build_object('follow_up', key, 'command', follow ->> 'command');
end;
$$;

-- The follow-ups the job has yet to run, oldest first.
create function control.due_follow_ups() returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'id', f.id, 'rule', f.rule_code, 'cause', f.cause_event_id, 'command', f.command, 'inputs', f.inputs,
           'key', f.key) order by f.id), '[]'::jsonb)
    from control.follow_up f
   where f.business_id = foundation.current_business() and f.status = 'waiting'
$$;

-- Done, by this event: the follow-up's own command, run by the job.
create function control.follow_up_done(key text) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  update control.follow_up f set status = 'done', done_event_id = kernel.current_event_id()
   where f.business_id = foundation.current_business() and f.key = $1 and f.status = 'waiting'
$$;

-- `followup.close`: the gate refused a follow-up; it becomes refused, and a task opens for a person.
create function control.close_follow_up(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  f control.follow_up;
  task_id uuid;
begin
  select x.* into f from control.follow_up x
   where x.business_id = b and x.id::text = d ->> 'follow_up' for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no follow-up %s', d ->> 'follow_up'));
  end if;
  if f.status <> 'waiting' then
    perform kernel.invalid(pg_catalog.format('the follow-up %s is %s already', f.id, f.status));
  end if;
  update control.follow_up x set status = 'refused', refused_event_id = ev, reason = d ->> 'why'
   where x.business_id = b and x.id = f.id;
  insert into control.task (business_id, kind, subject, sentence, created_event_id)
  values (b, 'follow-up',
          pg_catalog.jsonb_build_object('follow_up', f.id, 'rule', f.rule_code, 'command', f.command,
                                        'inputs', f.inputs, 'cause_event', f.cause_event_id),
          pg_catalog.format('The follow-up of rule %s, %s, was refused: %s. A person decides what to do.',
                            f.rule_code, f.command, coalesce(d ->> 'why', 'no reason given')),
          ev)
  returning id into task_id;
  return pg_catalog.jsonb_build_object('follow_up', f.id, 'status', 'refused', 'task', task_id);
end;
$$;

-- The job may close a refused follow-up; a follow-up's own command needs a permission the business gives the job.
create function control.ship_job_rights(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.permission (business_id, role_code, resource, scope_kind)
  select b, 'job', 'command:followup.close', 'all'
   where exists (select 1 from control.role r where r.business_id = b and r.code = 'job')
$$;

create function control.business_gets_job_rights() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  perform control.ship_job_rights(new.id);
  return null;
end;
$$;
-- after business_ships_access_roles (triggers of one event fire in the order of their names), so the role is there
create trigger business_ships_job_rights after insert on foundation.business
  for each row execute function control.business_gets_job_rights();

select control.ship_job_rights(b.id) from foundation.business b;

grant execute on function control.add_follow_up(jsonb) to ledger_app;
grant execute on function control.due_follow_ups() to ledger_app;
grant execute on function control.follow_up_done(text) to ledger_app;
grant execute on function control.close_follow_up(jsonb) to ledger_app;
