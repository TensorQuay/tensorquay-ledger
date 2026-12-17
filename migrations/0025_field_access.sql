-- M5, task 5: the classes of the business's own fields, and who may set them (design m5-dictionary-rules-calculations.md,
-- section 5.3 and "Task 5 in detail"). A field's class decides who sees its values, as for the core fields (M3, task 7);
-- a personal value is kept apart and never in an event; a field may name the roles that may set it. Task 4's functions
-- stay as they are: the class and the roles are set by wrappers, and a trigger keeps personal values out of
-- kernel.record_custom.

-- a field anyone who may read the record sees, unless it says otherwise; task 4 gave no choice and stored internal
alter table foundation.field_def alter column field_class set default 'public';
update foundation.field_def set field_class = 'public' where origin = 'business' and field_class = 'internal';

-- a fifth class: payment details (RUL-012)
alter table control.permission drop constraint permission_resource_check;
alter table control.permission add constraint permission_resource_check check (
  resource ~ '^((command|read):[a-z]+(\.[a-z_]+)+|group:([a-z-]+|\*)|class:(public|internal|personal|cost|bank))$');

-- a party's personal values, by slot, for one version: never in kernel.record_custom, never in an event
create table kernel.record_custom_personal (
  business_id       uuid not null references foundation.business (id),
  kind              text not null check (kind = 'party'),
  record_id         uuid not null,
  version           integer not null check (version >= 1),
  custom            jsonb not null check (jsonb_typeof(custom) = 'object'),
  created_event_id  uuid not null,
  primary key (business_id, kind, record_id, version),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id)
    deferrable initially deferred
);

-- only a redaction changes it: its values blanked, and nothing else
create function kernel.personal_custom_guarded() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if new.custom = '{}'::jsonb
     and (new.business_id, new.kind, new.record_id, new.version, new.created_event_id)
         = (old.business_id, old.kind, old.record_id, old.version, old.created_event_id)
     and exists (select 1 from kernel.party p where p.business_id = old.business_id and p.id = old.record_id
                   and p.redacted_at is not null) then
    return new;
  end if;
  perform kernel.refuse('history.unchangeable', pg_catalog.jsonb_build_object('table', tg_table_name, 'operation', tg_op),
    pg_catalog.format('%s of %s is refused: only a redaction blanks a personal value', tg_op, tg_table_name));
  return null;
end;
$$;
create trigger record_custom_personal_guarded before update on kernel.record_custom_personal
  for each row execute function kernel.personal_custom_guarded();
create trigger record_custom_personal_kept before delete or truncate on kernel.record_custom_personal
  for each statement execute function kernel.refuse_change();

-- a redaction blanks the party's personal values with its name and phone
create function kernel.redaction_blanks_personal_custom() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  update kernel.record_custom_personal c set custom = '{}'::jsonb
   where c.business_id = new.business_id and c.kind = 'party' and c.record_id = new.id and c.custom <> '{}'::jsonb;
  return null;
end;
$$;
create trigger party_redaction_blanks_personal_custom after update of redacted_at on kernel.party
  for each row when (old.redacted_at is null and new.redacted_at is not null)
  execute function kernel.redaction_blanks_personal_custom();

-- a personal value never goes with the others
create function kernel.no_personal_in_record_custom() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if exists (select 1 from pg_catalog.jsonb_object_keys(new.custom) k
               join foundation.field_def f on f.business_id = new.business_id and f.record_type = new.kind and f.slot = k
              where f.field_class = 'personal') then
    perform kernel.invalid(pg_catalog.format(
      'a personal value is kept apart, never with the other values of %s', new.kind));
  end if;
  return new;
end;
$$;
create trigger record_custom_holds_no_personal before insert on kernel.record_custom
  for each row execute function kernel.no_personal_in_record_custom();

-- The values of a session's sight: the slots whose field's class the session holds (M3's foundation.holds_class).
create function kernel.custom_seen(b uuid, record_type text, custom jsonb) returns jsonb
language sql stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_object_agg(kv.key, kv.value), '{}'::jsonb)
    from pg_catalog.jsonb_each($3) kv
    join foundation.field_def f on f.business_id = $1 and f.record_type = $2 and f.slot = kv.key
   where foundation.holds_class(f.field_class)
$$;

-- the service role reads the values through views that give only what the session may see
revoke select on kernel.record_custom from ledger_app;
revoke select on kernel.line_custom from ledger_app;
revoke select on kernel.record_custom_personal from ledger_app;

create view kernel.record_custom_seen with (security_barrier) as
  select r.business_id, r.kind, r.record_id, r.version, kernel.custom_seen(r.business_id, r.kind, r.custom) as custom,
         r.created_event_id
    from kernel.record_custom r
   where foundation.session_business_is(r.business_id);

create view kernel.record_custom_personal_seen with (security_barrier) as
  select r.business_id, r.kind, r.record_id, r.version,
         case when foundation.holds_class('personal') then r.custom else '{}'::jsonb end as custom,
         r.created_event_id
    from kernel.record_custom_personal r
   where foundation.session_business_is(r.business_id);

-- a line's values are seen as its line is (M3, task 5), and only the classes the session holds
create view kernel.line_custom_seen with (security_barrier) as
  select l.business_id, l.entry_id, l.line_no, kernel.custom_seen(l.business_id, 'line', l.custom) as custom,
         l.created_event_id
    from kernel.line_custom l
   where foundation.session_business_is(l.business_id)
     and exists (select 1 from kernel.entry e where e.business_id = l.business_id and e.id = l.entry_id
                   and (foundation.sees_unit(e.org_unit_id) or foundation.sees_own_event(e.business_id, e.event_id)));

-- a view's functions run as its reader
grant execute on function kernel.custom_seen(uuid, text, jsonb) to ledger_app;
grant select on kernel.record_custom_seen to ledger_app;
grant select on kernel.record_custom_personal_seen to ledger_app;
grant select on kernel.line_custom_seen to ledger_app;

-- A field's class and the roles that may set it, from a command's inputs.
create function kernel.set_field_access(d jsonb) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  f foundation.field_def := kernel.field_named(b, d ->> 'record_type', coalesce(d ->> 'new_name', d ->> 'name'));
  role_code text;
begin
  if f.id is null then
    return;
  end if;
  if d ? 'field_class' then
    if d ->> 'field_class' not in ('public', 'internal', 'personal', 'cost', 'bank') then
      perform kernel.invalid(pg_catalog.format(
        'field %s: the class is public, internal, personal, cost or bank, not %s', f.name, d ->> 'field_class'));
    end if;
    if d ->> 'field_class' = 'personal' and f.record_type <> 'party' then
      perform kernel.invalid(pg_catalog.format(
        'field %s: a personal field is on a party; %s keeps no personal value', f.name, f.record_type));
    end if;
    if (d ->> 'field_class' = 'personal') <> (f.field_class = 'personal')
       and exists (select 1 from kernel.record_custom r where r.business_id = b and r.custom ? f.slot
                   union all
                   select 1 from kernel.record_custom_personal r where r.business_id = b and r.custom ? f.slot) then
      perform kernel.refuse('field.type-in-use', pg_catalog.jsonb_build_object('record_type', f.record_type, 'field', f.name),
        pg_catalog.format('%s of %s has values stored: whether it is personal stays as it is', f.name, f.record_type));
    end if;
  end if;
  if d ? 'editable_by' then
    if pg_catalog.jsonb_typeof(d -> 'editable_by') <> 'array' then
      perform kernel.invalid(pg_catalog.format('field %s: editable_by is a list of role codes', f.name));
    end if;
    for role_code in select * from pg_catalog.jsonb_array_elements_text(d -> 'editable_by') loop
      if not exists (select 1 from control.role r where r.business_id = b and r.code = role_code) then
        perform kernel.invalid(pg_catalog.format('field %s: there is no role %s', f.name, role_code));
      end if;
    end loop;
  end if;
  update foundation.field_def x
     set field_class = coalesce(d ->> 'field_class', x.field_class),
         editable_by = coalesce(d -> 'editable_by', x.editable_by)
   where x.business_id = b and x.id = f.id;
end;
$$;

create function kernel.define_field(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  added jsonb := kernel.add_field(d);
begin
  perform kernel.set_field_access(d);
  return added;
end;
$$;

create function kernel.change_field(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  changed jsonb := kernel.update_field(d);
begin
  perform kernel.set_field_access(d);
  return changed;
end;
$$;

-- The personal values of a party's version just written by this event, merged over those of the version before.
create function kernel.set_custom_personal(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  rec_id uuid;
  ver integer;
  made_by uuid;
  before jsonb;
  merged jsonb;
  slot text;
begin
  select p.id, v.version, v.created_event_id into rec_id, ver, made_by
    from kernel.party p join kernel.party_version v on v.business_id = p.business_id and v.party_id = p.id
   where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(d ->> 'code')
   order by v.version desc limit 1;
  if rec_id is null then
    perform kernel.invalid(pg_catalog.format('there is no party %s', d ->> 'code'));
  end if;
  if made_by is distinct from ev then
    perform kernel.invalid(pg_catalog.format(
      'version %s of party %s was not made by this event: its values are written with it, or not at all', ver, d ->> 'code'));
  end if;
  perform kernel.check_custom('party', coalesce(d -> 'custom', '{}'::jsonb));
  for slot in select * from pg_catalog.jsonb_object_keys(coalesce(d -> 'custom', '{}'::jsonb)) loop
    if not exists (select 1 from foundation.field_def f where f.business_id = b and f.record_type = 'party'
                     and f.slot = slot and f.field_class = 'personal') then
      perform kernel.invalid(pg_catalog.format('%s is not a personal field: it is kept with the other values', slot));
    end if;
  end loop;
  select r.custom into before from kernel.record_custom_personal r
   where r.business_id = b and r.kind = 'party' and r.record_id = rec_id and r.version < ver
   order by r.version desc limit 1;
  merged := coalesce(before, '{}'::jsonb) || coalesce(d -> 'custom', '{}'::jsonb);
  if merged = '{}'::jsonb then
    return pg_catalog.jsonb_build_object('kind', 'party', 'code', d ->> 'code');
  end if;
  insert into kernel.record_custom_personal (business_id, kind, record_id, version, custom, created_event_id)
  values (b, 'party', rec_id, ver, merged, ev);
  return pg_catalog.jsonb_build_object('kind', 'party', 'code', d ->> 'code', 'version', ver);
end;
$$;

-- Whether an actor may set a field that names the roles that may: it holds one of them now, or holds every group.
create function control.may_set_field(actor_code text, roles jsonb) returns boolean
language sql stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select exists (
    select 1 from control.role_grant g
      join foundation.actor a on a.business_id = g.business_id and a.id = g.actor_id
     where g.business_id = foundation.current_business() and a.code = $1 and g.revoked_at is null
       and (g.valid_from is null or g.valid_from <= pg_catalog.clock_timestamp())
       and (g.valid_to is null or g.valid_to > pg_catalog.clock_timestamp())
       and (g.role_code in (select pg_catalog.jsonb_array_elements_text($2))
            or exists (select 1 from control.permission p where p.business_id = g.business_id
                         and p.role_code = g.role_code and p.resource = 'group:*')))
$$;

-- "Fields only" (ACC-011): a manager may change the business's fields, and no other configuration
create function control.ship_field_rights(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.permission (business_id, role_code, resource, scope_kind)
  select b, 'manager', c.resource, 'all'
    from (values ('command:field.add'), ('command:field.rename'), ('command:field.retire'),
                 ('command:field.restore'), ('command:field.update')) c (resource)
   where exists (select 1 from control.role r where r.business_id = b and r.code = 'manager')
  on conflict do nothing
$$;

create function control.business_gets_field_rights() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  perform control.ship_field_rights(new.id);
  return null;
end;
$$;
-- after business_ships_access_roles (triggers of one event fire in the order of their names), so the role is there
create trigger business_ships_field_rights after insert on foundation.business
  for each row execute function control.business_gets_field_rights();

select control.ship_field_rights(b.id) from foundation.business b;

grant execute on function kernel.define_field(jsonb) to ledger_app;
grant execute on function kernel.change_field(jsonb) to ledger_app;
grant execute on function kernel.set_custom_personal(jsonb) to ledger_app;
grant execute on function control.may_set_field(text, jsonb) to ledger_app;
