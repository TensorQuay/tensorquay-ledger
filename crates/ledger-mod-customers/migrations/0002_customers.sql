-- M8, task 6a, section 19. The party and the event stay in the kernel. Only this module knows what
-- a merger or erasure means for its records. The two triggers on kernel.party go with the module.

-- The task kind came with 0001. Ship the import kind for existing and future businesses.
insert into control.import_kind (business_id, kind, owner)
  select id, 'customers', 'customers' from foundation.business;

create or replace function mod_customers.ship_kinds() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into control.task_kind (business_id, kind, owner) values (new.id, 'contact', 'customers') on conflict do nothing;
  insert into control.import_kind (business_id, kind, owner) values (new.id, 'customers', 'customers') on conflict do nothing;
  return new;
end;
$$;

-- The pack's definitions. The installer records ownership, version and event in control.pack_object.
create table mod_customers.channel (
  business_id  uuid not null references foundation.business (id),
  code         text not null check (code ~ '^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$'),
  phone        boolean not null,
  primary key (business_id, code)
);

create table mod_customers.contact_reason (
  business_id  uuid not null references foundation.business (id),
  code         text not null check (code ~ '^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$'),
  service      boolean not null,
  primary key (business_id, code)
);

create table mod_customers.consent (
  business_id      uuid not null references foundation.business (id),
  id               uuid not null default uuidv7(),
  party_id         uuid not null,
  channel          text not null,
  status           text not null check (status in ('given', 'withdrawn', 'unknown')),
  source           text not null check (btrim(source) <> ''),
  evidence         text,
  at               timestamptz not null,
  event_id         uuid not null,
  from_consent_id  uuid,
  primary key (business_id, id),
  foreign key (business_id, party_id) references kernel.party (business_id, id),
  foreign key (business_id, channel) references mod_customers.channel (business_id, code),
  foreign key (business_id, event_id) references kernel.event (business_id, id) deferrable initially deferred,
  foreign key (business_id, from_consent_id) references mod_customers.consent (business_id, id),
  check (from_consent_id is null or (source = 'merge' and evidence is null))
);
-- The same ordering serves both the current row and the history.
create index consent_by_channel on mod_customers.consent (business_id, party_id, channel, at, event_id, id);

create table mod_customers.note (
  business_id  uuid not null references foundation.business (id),
  id           uuid not null default uuidv7(),
  party_id     uuid not null,
  body         text,
  event_id     uuid not null,
  primary key (business_id, id),
  foreign key (business_id, party_id) references kernel.party (business_id, id),
  foreign key (business_id, event_id) references kernel.event (business_id, id) deferrable initially deferred
);
create index note_by_party on mod_customers.note (business_id, party_id, id);

create table mod_customers.contact (
  business_id          uuid not null references foundation.business (id),
  id                   uuid not null default uuidv7(),
  party_id             uuid not null,
  due_on               date not null,
  channel              text not null,
  reason               text not null,
  assignee_actor_id    uuid not null,
  registry_checked_on  date,
  status               text not null default 'planned' check (status in ('planned', 'done', 'cancelled', 'stopped')),
  task_id              uuid not null,
  planned_event_id     uuid not null,
  closed_event_id      uuid,
  primary key (business_id, id),
  unique (business_id, task_id),
  foreign key (business_id, party_id) references kernel.party (business_id, id),
  foreign key (business_id, channel) references mod_customers.channel (business_id, code),
  foreign key (business_id, reason) references mod_customers.contact_reason (business_id, code),
  foreign key (business_id, assignee_actor_id) references foundation.actor (business_id, id),
  foreign key (business_id, task_id) references control.task (business_id, id),
  foreign key (business_id, planned_event_id) references kernel.event (business_id, id) deferrable initially deferred,
  foreign key (business_id, closed_event_id) references kernel.event (business_id, id) deferrable initially deferred,
  check ((status = 'planned') = (closed_event_id is null))
);
create index planned_by_party on mod_customers.contact (business_id, party_id, due_on) where status = 'planned';

-- A session with no business sees no rows. As in 0017 and 0025, personal text can be read only
-- through the views, which check both the business and the field class of the current session.
alter table mod_customers.channel enable row level security;
alter table mod_customers.contact_reason enable row level security;
alter table mod_customers.consent enable row level security;
alter table mod_customers.note enable row level security;
alter table mod_customers.contact enable row level security;
create policy channel_of_business on mod_customers.channel for select to ledger_app
  using (foundation.session_business_is(business_id));
create policy reason_of_business on mod_customers.contact_reason for select to ledger_app
  using (foundation.session_business_is(business_id));
create policy consent_of_business on mod_customers.consent for select to ledger_app
  using (foundation.session_business_is(business_id));
create policy note_of_business on mod_customers.note for select to ledger_app
  using (foundation.session_business_is(business_id));
create policy contact_of_business on mod_customers.contact for select to ledger_app
  using (foundation.session_business_is(business_id));

revoke select on mod_customers.consent, mod_customers.note from ledger_app;
grant select (business_id, id, party_id, channel, status, source, at, event_id, from_consent_id)
  on mod_customers.consent to ledger_app;
grant select (business_id, id, party_id, event_id) on mod_customers.note to ledger_app;

create view mod_customers.consent_seen with (security_barrier) as
  select business_id, id, party_id, channel, status, source, at, event_id, from_consent_id,
         evidence is not null as has_evidence,
         case when foundation.holds_class('personal') then evidence end as evidence
    from mod_customers.consent where foundation.session_business_is(business_id);
create view mod_customers.note_seen with (security_barrier) as
  select business_id, id, party_id, event_id, case when foundation.holds_class('personal') then body end as body
    from mod_customers.note where foundation.session_business_is(business_id);

-- Only the installer (ledger_owner) defines the two sections. Neither function is granted to ledger_app.
create function mod_customers.define_channel(d jsonb) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into mod_customers.channel (business_id, code, phone)
    values (foundation.current_business(), d ->> 'code', (d ->> 'phone')::boolean);
  return pg_catalog.jsonb_build_object('code', d ->> 'code', 'phone', d -> 'phone');
exception
  when unique_violation then perform kernel.invalid(pg_catalog.format('channel %s already exists', d ->> 'code'));
  when check_violation or not_null_violation or invalid_text_representation then
    perform kernel.invalid('a channel needs a code and a phone flag');
end;
$$;

create function mod_customers.define_contact_reason(d jsonb) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into mod_customers.contact_reason (business_id, code, service)
    values (foundation.current_business(), d ->> 'code', (d ->> 'service')::boolean);
  return pg_catalog.jsonb_build_object('code', d ->> 'code', 'service', d -> 'service');
exception
  when unique_violation then perform kernel.invalid(pg_catalog.format('contact reason %s already exists', d ->> 'code'));
  when check_violation or not_null_violation or invalid_text_representation then
    perform kernel.invalid('a contact reason needs a code and a service flag');
end;
$$;

-- A merge points only to a different, unmerged party. Follow the entire chain even when the
-- customer was known under a duplicate's code or a plan still bears the duplicate's id.
create function mod_customers.survivor(party uuid) returns uuid
language sql stable
set search_path = pg_catalog, pg_temp
as $$
  with recursive chain as (
    select p.business_id, p.id, p.merged_into_id from kernel.party p
     where foundation.session_business_is(p.business_id) and p.id = $1
    union all
    select p.business_id, p.id, p.merged_into_id from chain c
      join kernel.party p on p.business_id = c.business_id and p.id = c.merged_into_id
  )
  select id from chain where merged_into_id is null
$$;
grant execute on function mod_customers.survivor(uuid) to ledger_app;

-- A writer locks the party before checking its state. Redaction, merge and a withdrawal serialize
-- on this same row. An old code can be used to read but cannot accept new information.
create function mod_customers.writable_party(code text) returns uuid
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
declare
  p kernel.party;
  survivor_code text;
begin
  select x.* into p from kernel.party x
   where x.business_id = foundation.current_business() and pg_catalog.upper(x.code) = pg_catalog.upper($1)
   for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('the party %s does not exist', code));
  end if;
  if p.merged_into_id is not null then
    select s.code into survivor_code from kernel.party s
     where s.business_id = p.business_id and s.id = mod_customers.survivor(p.id);
    perform kernel.refuse('consent.party-merged', pg_catalog.jsonb_build_object('party', p.code, 'survivor', survivor_code),
      pg_catalog.format('%s was merged into %s. Use %s instead', p.code, survivor_code, survivor_code));
  end if;
  if p.redacted_at is not null then
    perform kernel.refuse('consent.party-redacted', pg_catalog.jsonb_build_object('party', p.code),
      pg_catalog.format('party %s was redacted', p.code));
  end if;
  return p.id;
end;
$$;

-- The guard is shared by the two personal records. Its argument is the one column erasure
-- blanks. Comparing everything else also protects columns added in a later migration.
create function mod_customers.guard_personal() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if pg_catalog.to_jsonb(old) ->> tg_argv[0] is not null
     and pg_catalog.to_jsonb(new) ->> tg_argv[0] is null
     and pg_catalog.to_jsonb(new) - tg_argv[0] = pg_catalog.to_jsonb(old) - tg_argv[0]
     and exists (select 1 from kernel.party p where p.business_id = old.business_id and p.id = old.party_id
                   and p.redacted_at is not null) then
    return new;
  end if;
  perform kernel.refuse('history.unchangeable', pg_catalog.jsonb_build_object('table', tg_table_name, 'operation', tg_op),
    pg_catalog.format('only erasure of a redacted party can blank personal text in %s', tg_table_name));
  return null;
end;
$$;
create trigger consent_guarded before update on mod_customers.consent for each row execute function mod_customers.guard_personal('evidence');
create trigger note_guarded before update on mod_customers.note
  for each row execute function mod_customers.guard_personal('body');
create trigger consent_kept before delete or truncate on mod_customers.consent
  for each statement execute function kernel.refuse_change();
create trigger note_kept before delete or truncate on mod_customers.note
  for each statement execute function kernel.refuse_change();

-- Read this in the writing transaction, after locking the party. A late form takes its
-- chronological place. Event order breaks a tie, then row id for rows in the same event.
create function mod_customers.consent_now(party uuid, channel text) returns mod_customers.consent
language sql stable
set search_path = pg_catalog, pg_temp
as $$
  select c.* from mod_customers.consent c
   where c.business_id = foundation.current_business() and c.party_id = $1 and c.channel = $2
   order by c.at desc, c.event_id desc, c.id desc limit 1
$$;

-- Both a row of customer.add and consent.record use this function. Its reply is safe to keep
-- in an event. The actual evidence is only ever available through the class-filtered read.
create function mod_customers.record_consent(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  party uuid := mod_customers.writable_party(d ->> 'party');
  proof text := d ->> 'evidence';
  said_at timestamptz;
  recorded_at timestamptz := pg_catalog.clock_timestamp();
  made mod_customers.consent;
  latest mod_customers.consent;
begin
  if not exists (select 1 from mod_customers.channel x where x.business_id = b and x.code = d ->> 'channel') then
    perform kernel.refuse('consent.channel', pg_catalog.jsonb_build_object('channel', d ->> 'channel'),
      pg_catalog.format('%s is not a customer channel here', d ->> 'channel'));
  end if;
  if coalesce(d ->> 'status', '') not in ('given', 'withdrawn', 'unknown') then
    perform kernel.invalid('consent status must be given, withdrawn or unknown');
  end if;
  if pg_catalog.jsonb_typeof(d -> 'source') is distinct from 'string' or d ->> 'source' !~ '[^[:space:]]' then
    perform kernel.invalid('consent needs a source');
  end if;
  if pg_catalog.jsonb_typeof(d -> 'evidence') not in ('string', 'null') then
    perform kernel.invalid('consent evidence must be text');
  end if;
  if proof !~ '[^[:space:]]' then
    proof := null;
  end if;
  if d ->> 'status' = 'given' and proof is null then
    perform kernel.refuse('consent.needs-evidence', pg_catalog.jsonb_build_object('channel', d ->> 'channel'),
      pg_catalog.format('consent given for %s needs evidence', d ->> 'channel'));
  end if;
  begin
    said_at := coalesce((d ->> 'at')::timestamptz, recorded_at);
  exception when invalid_datetime_format or datetime_field_overflow or invalid_time_zone_displacement_value then
    perform kernel.invalid('consent needs a valid date and time');
  end;
  if not pg_catalog.isfinite(said_at) then
    perform kernel.invalid('consent needs a valid date and time');
  end if;
  if said_at > recorded_at then
    perform kernel.refuse('consent.at-future', pg_catalog.jsonb_build_object('at', d ->> 'at'),
      pg_catalog.format('consent at %s is in the future', d ->> 'at'));
  end if;
  insert into mod_customers.consent (business_id, party_id, channel, status, source, evidence, at, event_id)
    values (b, party, d ->> 'channel', d ->> 'status', d ->> 'source', proof, said_at, kernel.current_event_id())
    returning * into made;
  latest := mod_customers.consent_now(party, made.channel);
  return pg_catalog.jsonb_build_object('id', made.id, 'channel', made.channel, 'status', made.status,
    'source', made.source, 'at', made.at, 'has_evidence', made.evidence is not null, 'now', latest.status);
end;
$$;
grant execute on function mod_customers.record_consent(jsonb) to ledger_app;

create function mod_customers.add_note(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  party uuid := mod_customers.writable_party(d ->> 'party');
  made uuid;
begin
  if pg_catalog.jsonb_typeof(d -> 'body') is distinct from 'string' or d ->> 'body' !~ '[^[:space:]]' then
    perform kernel.invalid('a note needs a body');
  end if;
  insert into mod_customers.note (business_id, party_id, body, event_id)
    values (foundation.current_business(), party, d ->> 'body', kernel.current_event_id()) returning id into made;
  return pg_catalog.jsonb_build_object('note', made);
end;
$$;
grant execute on function mod_customers.add_note(jsonb) to ledger_app;

-- kernel.merge_party has both rows locked. Only the latest statement on each side matters,
-- regardless of the relative dates of the two statements. The survivor keeps its row when
-- its status already wins. An incoming winner is referenced by id, never by a copy of its text.
create function mod_customers.merge_consent() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  merged_at timestamptz := pg_catalog.clock_timestamp();
begin
  insert into mod_customers.consent (business_id, party_id, channel, status, source, at, event_id, from_consent_id)
  select new.business_id, new.merged_into_id, d.channel, d.status, 'merge', merged_at, kernel.current_event_id(), d.id
    from (select distinct on (c.channel) c.channel, c.status, c.id, c.at
            from mod_customers.consent c where c.business_id = new.business_id and c.party_id = new.id
           order by c.channel, c.at desc, c.event_id desc, c.id desc) d
    left join lateral mod_customers.consent_now(new.merged_into_id, d.channel) s on true
   where s.id is null
      or (d.status = 'withdrawn' and s.status <> 'withdrawn')
      or (d.status = 'given' and s.status = 'unknown');
  return null;
end;
$$;
create trigger party_merges_consent after update of merged_into_id on kernel.party
  for each row when (old.merged_into_id is null and new.merged_into_id is not null)
  execute function mod_customers.merge_consent();

-- A contact and its task close together. Scope the marker to this task and check
-- that its contact has already been closed by this event before allowing the update.
create function mod_customers.guard_task() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if old.kind = 'contact' and old.status = 'open' and new.status = 'closed' then
    if pg_catalog.current_setting('ledger.closing_contact_task', true) is distinct from old.id::text
       or not exists (select 1 from mod_customers.contact c
                       where c.business_id = old.business_id and c.task_id = old.id
                         and c.closed_event_id = new.closed_event_id) then
      perform kernel.refuse('contact.task-owned', pg_catalog.jsonb_build_object('contact', old.subject ->> 'contact'),
        pg_catalog.format('use contact.done or contact.cancel for contact %s', old.subject ->> 'contact'));
    end if;
  end if;
  return new;
end;
$$;
create trigger contact_task_guard before update of status on control.task for each row execute function mod_customers.guard_task();

create function mod_customers.close_contact_task(task uuid) returns void
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  perform pg_catalog.set_config('ledger.closing_contact_task', task::text, true);
  perform control.close_task(pg_catalog.jsonb_build_object('task', task));
  perform pg_catalog.set_config('ledger.closing_contact_task', '', true);
end;
$$;
revoke all on function mod_customers.close_contact_task(uuid) from public;

-- As in 0025, the party has already been marked redacted. Stop each outstanding plan in
-- the same event, closing the task if still open. Erasure never creates a follow-up flag.
create function mod_customers.redact_customer() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  stopped_task uuid;
begin
  update mod_customers.note set body = null
   where business_id = new.business_id and party_id = new.id and body is not null;
  update mod_customers.consent set evidence = null
   where business_id = new.business_id and party_id = new.id and evidence is not null;
  for stopped_task in
    update mod_customers.contact set status = 'stopped', closed_event_id = kernel.current_event_id()
     where business_id = new.business_id and party_id = new.id and status = 'planned'
     returning task_id
  loop
    perform mod_customers.close_contact_task(t.id)
      from control.task t where t.business_id = new.business_id and t.id = stopped_task and t.status = 'open';
  end loop;
  return null;
end;
$$;
create trigger party_redacts_customer after update of redacted_at on kernel.party
  for each row when (old.redacted_at is null and new.redacted_at is not null)
  execute function mod_customers.redact_customer();

-- customer.get resolves the party first. Use the same session as the party read and its
-- personal access log. A contact may have been planned before a merge, on an earlier id.
create function mod_customers.customer_details(party uuid) returns jsonb
language sql stable
set search_path = pg_catalog, pg_temp
as $$
  with channels as (
    select c.channel,
           pg_catalog.jsonb_agg(pg_catalog.to_jsonb(c) - 'business_id' - 'party_id'
                                order by c.at, c.event_id, c.id) as history
      from mod_customers.consent_seen c
     where c.party_id = $1
     group by c.channel
  )
  select pg_catalog.jsonb_build_object(
    'consent', coalesce((
      select pg_catalog.jsonb_object_agg(channel, pg_catalog.jsonb_build_object(
               'status', history -> -1 ->> 'status', 'history', history)) from channels
    ), '{}'::jsonb),
    'notes', coalesce((
      select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
               'id', n.id, 'event_id', n.event_id, 'body', n.body) order by n.id)
        from mod_customers.note_seen n where n.party_id = $1
    ), '[]'::jsonb),
    'contacts', coalesce((
      select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
               'id', c.id, 'due_on', c.due_on, 'channel', c.channel, 'reason', c.reason,
               'assignee', a.code, 'status', c.status, 'task', c.task_id, 'registry_checked_on', c.registry_checked_on)
               order by c.due_on, c.id)
        from mod_customers.contact c
        join foundation.actor a on a.business_id = c.business_id and a.id = c.assignee_actor_id
       where foundation.session_business_is(c.business_id)
         and c.status = 'planned' and mod_customers.survivor(c.party_id) = $1
    ), '[]'::jsonb))
$$;
grant execute on function mod_customers.customer_details(uuid) to ledger_app;

-- A contact has one closing event. All facts recorded at planning, including the task,
-- the reason and the registry date, stay with it.
create function mod_customers.guard_contact() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if old.status = 'planned' and new.status in ('done', 'cancelled', 'stopped')
     and new.closed_event_id = kernel.current_event_id()
     and pg_catalog.to_jsonb(new) - 'status' - 'closed_event_id' =
         pg_catalog.to_jsonb(old) - 'status' - 'closed_event_id' then
    return new;
  end if;
  perform kernel.refuse('history.unchangeable',
    pg_catalog.jsonb_build_object('table', tg_table_name, 'operation', tg_op),
    'a planned contact can only be closed once, with its other details unchanged');
  return null;
end;
$$;
revoke all on function mod_customers.guard_contact() from public;
create trigger contact_guarded before update on mod_customers.contact
  for each row execute function mod_customers.guard_contact();
create trigger contact_kept before delete or truncate on mod_customers.contact
  for each statement execute function kernel.refuse_change();

-- Check today first and, when planning, the appointment day as well. Each day
-- uses its own effective setting. Return the first day of expiry if a check fails
-- the age test, or NULL if it remains valid. The day of the check has age zero.
create function mod_customers.registry_expiry(checked date, lifetime text, via text, due date default null)
returns date
language plpgsql stable
set search_path = pg_catalog, pg_temp
as $$
declare
  today date;
  on_day date;
  configured text;
begin
  select (pg_catalog.now() at time zone b.time_zone)::date into today
    from foundation.business b where b.id = foundation.current_business();
  foreach on_day in array array[today, due] loop
    exit when on_day is null;
    -- Even a stale or caller-supplied hint cannot extend the setting.
    configured := control.setting_on('customers.registry_valid_days', on_day) ->> 'value';
    if lifetime is distinct from configured then lifetime := configured; end if;
    if lifetime is null then
      perform kernel.refuse('contact.registry-off',
        pg_catalog.jsonb_build_object('channel', via, 'setting', 'customers.registry_valid_days'),
        'this business has not set how long a registry check stays valid');
    end if;
    if checked > on_day then
      perform kernel.refuse('contact.needs-consent', pg_catalog.jsonb_build_object('channel', via),
        pg_catalog.format('a registry check for %s cannot be later than %s', via, on_day));
    end if;
    if on_day - checked >= lifetime::numeric then
      return checked + greatest(0, pg_catalog.ceil(lifetime::numeric))::int;
    end if;
    exit when due = today;
  end loop;
  return null;
end;
$$;

-- The caller comes from the authenticated session. The task carries the assignee's code and
-- the contact keeps the actor's id. The command and the task are written in the same event.
create function mod_customers.plan_contact(d jsonb, lifetime text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  pid uuid := mod_customers.writable_party(d ->> 'party');
  cid uuid := pg_catalog.uuidv7();
  via text := d ->> 'channel';
  why text := d ->> 'reason';
  due date;
  checked date;
  phone boolean;
  service boolean;
  consent_status text;
  expired_on date;
  assignee foundation.actor;
  task uuid;
begin
  begin
    due := (d ->> 'due_on')::date;
    checked := (d ->> 'registry_checked_on')::date;
  exception when invalid_datetime_format or datetime_field_overflow then
    perform kernel.invalid('a contact needs dates in the form YYYY-MM-DD');
  end;
  if due is null or not pg_catalog.isfinite(due) or (checked is not null and not pg_catalog.isfinite(checked)) then
    perform kernel.invalid('a contact needs a due date and any registry date must be finite');
  end if;
  select ch.phone into phone from mod_customers.channel ch
   where ch.business_id = b and ch.code = via;
  if not found then
    perform kernel.refuse('consent.channel', pg_catalog.jsonb_build_object('channel', via),
      pg_catalog.format('%s is not a contact channel of this business', via));
  end if;
  select r.service into service from mod_customers.contact_reason r
   where r.business_id = b and r.code = why;
  if not found then
    perform kernel.refuse('contact.reason', pg_catalog.jsonb_build_object('reason', why),
      pg_catalog.format('%s is not a contact reason of this business', why));
  end if;
  select a.* into assignee from foundation.actor a
   where a.business_id = b and a.kind in ('person', 'agent') and a.status = 'active'
     and (a.principal_id is null or exists (
       select 1 from foundation.actor p where p.business_id = b and p.id = a.principal_id and p.status = 'active'))
     and case when d ->> 'assignee' is not null then a.code = d ->> 'assignee'
              else a.id = nullif(pg_catalog.current_setting('ledger.actor_id', true), '')::uuid end;
  if not found then
    perform kernel.refuse('contact.assignee', pg_catalog.jsonb_build_object('assignee', d ->> 'assignee'),
      pg_catalog.format('the assignee %s must be an active person or agent', coalesce(d ->> 'assignee', '(caller)')));
  end if;
  if checked is not null and not phone then
    perform kernel.refuse('contact.needs-consent', pg_catalog.jsonb_build_object('channel', via),
      pg_catalog.format('a registry check applies only to phone channels, not %s', via));
  end if;
  if not service then
    consent_status := coalesce((mod_customers.consent_now(pid, via)).status, 'none');
    if consent_status <> 'given' then
      if consent_status = 'withdrawn' or checked is null then
        perform kernel.refuse('contact.needs-consent',
          pg_catalog.jsonb_build_object('channel', via, 'consent', consent_status),
          pg_catalog.format('marketing on %s needs consent, the consent now is %s', via, consent_status));
      end if;
      expired_on := mod_customers.registry_expiry(checked, lifetime, via, due);
      if expired_on is not null then
        perform kernel.refuse('contact.registry-expired',
          pg_catalog.jsonb_build_object('channel', via, 'registry_checked_on', checked, 'valid_until', expired_on - 1),
          pg_catalog.format('the last valid day of the registry check of %s was %s', checked, expired_on - 1));
      end if;
    end if;
  end if;
  task := (control.open_task('contact',
            pg_catalog.jsonb_build_object('contact', cid, 'assignee', assignee.code, 'due_on', due),
            cid::text, pg_catalog.format('Contact by %s on %s for %s', via, due, why)) ->> 'task')::uuid;
  insert into mod_customers.contact
    (business_id, id, party_id, due_on, channel, reason, assignee_actor_id, registry_checked_on,
     status, task_id, planned_event_id)
  values (b, cid, pid, due, via, why, assignee.id, checked, 'planned', task, kernel.current_event_id());
  return pg_catalog.jsonb_build_object('contact', cid, 'status', 'planned', 'task', task);
end;
$$;
revoke all on function mod_customers.plan_contact(jsonb, text) from public;
grant execute on function mod_customers.plan_contact(jsonb, text) to ledger_app;

-- Both closing commands lock the party first, as a redaction does. A contact planned before
-- a merge keeps its original party_id, but the survivor supplies consent and receives any note.
create function mod_customers.finish_contact(d jsonb, cancelling boolean, lifetime text) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  cid uuid;
  recipient kernel.party;
  plan mod_customers.contact;
  latest mod_customers.consent;
  outcome text := 'done';
  withdrawn_on date;
  expired_on date;
  reason_to_stop text;
  flag uuid;
begin
  begin
    cid := (d ->> 'contact')::uuid;
  exception when invalid_text_representation then
    perform kernel.invalid('a contact is named by its id');
  end;
  select p.* into recipient
    from mod_customers.contact c join kernel.party p
      on p.business_id = c.business_id and p.id = mod_customers.survivor(c.party_id)
   where c.business_id = b and c.id = cid for update of p;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no contact %s', cid));
  end if;
  select c.* into plan from mod_customers.contact c
   where c.business_id = b and c.id = cid for update;
  if plan.status <> 'planned' then
    perform kernel.refuse('contact.status',
      pg_catalog.jsonb_build_object('contact', cid, 'status', plan.status),
      pg_catalog.format('contact %s is already %s', cid, plan.status));
  end if;

  if cancelling then
    if pg_catalog.jsonb_typeof(d -> 'why') is distinct from 'string' or d ->> 'why' !~ '[^[:space:]]' then
      perform kernel.invalid('cancelling a contact needs a reason');
    end if;
    outcome := 'cancelled';
  elsif recipient.redacted_at is not null then
    perform kernel.refuse('consent.party-redacted', pg_catalog.jsonb_build_object('party', recipient.code),
      pg_catalog.format('party %s has been redacted', recipient.code));
  elsif not exists (select 1 from mod_customers.contact_reason r
                      where r.business_id = b and r.code = plan.reason and r.service) then
    latest := mod_customers.consent_now(recipient.id, plan.channel);
    if latest.status = 'withdrawn' then
      select (latest.at at time zone f.time_zone)::date into withdrawn_on from foundation.business f where f.id = b;
      reason_to_stop := pg_catalog.format('consent withdrawn on %s', pg_catalog.to_char(withdrawn_on, 'YYYY-MM-DD'));
    elsif latest.status is distinct from 'given' then
      if plan.registry_checked_on is null then
        perform kernel.refuse('contact.needs-consent',
          pg_catalog.jsonb_build_object('channel', plan.channel, 'consent', coalesce(latest.status, 'none')),
          pg_catalog.format('marketing on %s needs consent, the consent now is %s', plan.channel, coalesce(latest.status, 'none')));
      end if;
      expired_on := mod_customers.registry_expiry(plan.registry_checked_on, lifetime, plan.channel);
      if expired_on is not null then
        reason_to_stop := pg_catalog.format('registry check of %s expired on %s',
          pg_catalog.to_char(plan.registry_checked_on, 'YYYY-MM-DD'), pg_catalog.to_char(expired_on, 'YYYY-MM-DD'));
      end if;
    end if;
    if reason_to_stop is not null then outcome := 'stopped'; end if;
  end if;

  update mod_customers.contact c set status = outcome, closed_event_id = kernel.current_event_id()
   where c.business_id = b and c.id = cid;
  perform mod_customers.close_contact_task(plan.task_id);
  if outcome = 'stopped' then
    flag := (control.open_task('flag', pg_catalog.jsonb_build_object('contact', cid), 'contact.' || cid::text,
              reason_to_stop || '; contact not made') ->> 'task')::uuid;
    return pg_catalog.jsonb_build_object('contact', cid, 'status', outcome, 'task', flag);
  end if;
  if outcome = 'done' and d ->> 'note' is not null then
    perform mod_customers.add_note(pg_catalog.jsonb_build_object('party', recipient.code, 'body', d -> 'note'));
  end if;
  return pg_catalog.jsonb_build_object('contact', cid, 'status', outcome);
end;
$$;
revoke all on function mod_customers.finish_contact(jsonb, boolean, text) from public;

create function mod_customers.done_contact(d jsonb, lifetime text) returns jsonb
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  select mod_customers.finish_contact(d, false, lifetime)
$$;
revoke all on function mod_customers.done_contact(jsonb, text) from public;
grant execute on function mod_customers.done_contact(jsonb, text) to ledger_app;

create function mod_customers.cancel_contact(d jsonb) returns jsonb
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  select mod_customers.finish_contact(d, true, null)
$$;
revoke all on function mod_customers.cancel_contact(jsonb) from public;
grant execute on function mod_customers.cancel_contact(jsonb) to ledger_app;
