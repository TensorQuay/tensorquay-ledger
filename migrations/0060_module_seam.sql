-- M8, task 2c: the module seam in the database (design m8-shop-track.md, section 17; decision 0018).
--
-- - The kinds of task, of job and of import become registries: control.task_kind, control.job_kind,
--   control.import_kind (business, kind, owner). The closed checks of 0027/0032, 0031/0032 and 0047 go; the kinds are
--   foreign keys to them. The core's kinds are shipped to every business, now and when one is made, as 0004 ships the
--   party roles. A module's own migration ships its kinds the same way (section 17.2.3), so a kind exists exactly when
--   its module's schema does.
-- - control.task.subject_key, with one open task per kind and subject key; control.open_task opens one, or answers the
--   task already open: the only way a module writes a task.
-- - control.feed_cursor: where a feed consumer (a job) has read the events up to; control.move_feed_cursor moves it
--   only from where it was read.
-- - _ledger_module_migrations: the migrations of the modules, applied by the kernel's runner after the whole core
--   (ledger_kernel::migrate_modules), as sqlx's own table records the core's. Like it, outside the business rule.
-- Nothing new is granted to ledger_app for writing, except through open_task and move_feed_cursor.

-- ---------------------------------------------------------------- the registries

create table control.task_kind (
  business_id  uuid not null references foundation.business (id),
  kind         text not null check (kind ~ '^[a-z][a-z0-9.-]{0,62}$'),
  -- `core`, or the module that registered it
  owner        text not null check (owner ~ '^[a-z][a-z0-9]{0,30}$'),
  primary key (business_id, kind)
);

create table control.job_kind (
  business_id  uuid not null references foundation.business (id),
  kind         text not null check (kind ~ '^[a-z][a-z0-9.-]{0,62}$'),
  owner        text not null check (owner ~ '^[a-z][a-z0-9]{0,30}$'),
  primary key (business_id, kind)
);

create table control.import_kind (
  business_id  uuid not null references foundation.business (id),
  kind         text not null check (kind ~ '^[a-z][a-z0-9_]{0,62}$'),
  owner        text not null check (owner ~ '^[a-z][a-z0-9]{0,30}$'),
  primary key (business_id, kind)
);

alter table control.task_kind enable row level security;
alter table control.job_kind enable row level security;
alter table control.import_kind enable row level security;
create policy task_kind_of_business on control.task_kind for select to ledger_app
  using (foundation.session_business_is(business_id));
create policy job_kind_of_business on control.job_kind for select to ledger_app
  using (foundation.session_business_is(business_id));
create policy import_kind_of_business on control.import_kind for select to ledger_app
  using (foundation.session_business_is(business_id));

-- The core's kinds, for every business, now and when one is made.
create function control.ship_core_kinds() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into control.task_kind (business_id, kind, owner)
  select new.id, k, 'core' from pg_catalog.unnest(array['follow-up', 'flag', 'reconcile', 'chain']) k
  on conflict do nothing;
  insert into control.job_kind (business_id, kind, owner)
  select new.id, k, 'core' from pg_catalog.unnest(array['expire', 'follow-up', 'reconcile', 'verify']) k
  on conflict do nothing;
  insert into control.import_kind (business_id, kind, owner)
  select new.id, k, 'core' from pg_catalog.unnest(array['parties', 'items', 'opening_balances']) k
  on conflict do nothing;
  return new;
end;
$$;
revoke all on function control.ship_core_kinds() from public;
create trigger business_ships_core_kinds after insert on foundation.business
  for each row execute function control.ship_core_kinds();
insert into control.task_kind (business_id, kind, owner)
  select b.id, k, 'core' from foundation.business b, pg_catalog.unnest(array['follow-up', 'flag', 'reconcile', 'chain']) k;
insert into control.job_kind (business_id, kind, owner)
  select b.id, k, 'core' from foundation.business b, pg_catalog.unnest(array['expire', 'follow-up', 'reconcile', 'verify']) k;
insert into control.import_kind (business_id, kind, owner)
  select b.id, k, 'core' from foundation.business b, pg_catalog.unnest(array['parties', 'items', 'opening_balances']) k;

-- the closed checks give way to the registries
alter table control.task drop constraint task_kind_check;
alter table control.task add constraint task_kind_registered
  foreign key (business_id, kind) references control.task_kind (business_id, kind);
alter table control.job_run drop constraint job_run_kind_check;
alter table control.job_run add constraint job_run_kind_registered
  foreign key (business_id, kind) references control.job_kind (business_id, kind);
alter table control.import_batch drop constraint import_batch_kind_check;
alter table control.import_batch add constraint import_batch_kind_registered
  foreign key (business_id, kind) references control.import_kind (business_id, kind);

-- ---------------------------------------------------------------- one open task per subject

alter table control.task add column subject_key text check (subject_key is null or length(subject_key) between 1 and 200);
create unique index task_open_once on control.task (business_id, kind, subject_key)
  where status = 'open' and subject_key is not null;

-- A task for a person, opened by a command of the current event: a new one, or the one of its kind and subject key
-- already open. Two at once can't both open one: the loser's unique violation becomes the open one's answer. Only
-- inside a command: the gate names the command (ledger.command) before its handler runs, and the task names the
-- command's event, which the command writes at its end. Elsewhere the event would never be written, and the task's
-- deferred foreign key would fail at commit in no words of ours.
create function control.open_task(kind text, subject jsonb, subject_key text, sentence text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  made uuid;
begin
  if coalesce(pg_catalog.current_setting('ledger.command', true), '') = '' then
    perform kernel.invalid('a task is opened by a command, inside its event');
  end if;
  if coalesce(pg_catalog.btrim(sentence), '') = '' then
    perform kernel.invalid('a task says what it is for in a sentence');
  end if;
  if not exists (select 1 from control.task_kind k where k.business_id = b and k.kind = open_task.kind) then
    perform kernel.invalid(pg_catalog.format('%s is not a kind of task here', kind));
  end if;
  if subject_key is not null then
    select t.id into made from control.task t
     where t.business_id = b and t.kind = open_task.kind and t.subject_key = open_task.subject_key
       and t.status = 'open';
    if found then
      return pg_catalog.jsonb_build_object('task', made, 'opened', false);
    end if;
  end if;
  begin
    insert into control.task (business_id, kind, subject, subject_key, sentence, created_event_id)
    values (b, kind, subject, subject_key, sentence, ev)
    returning id into made;
  exception when unique_violation then
    select t.id into made from control.task t
     where t.business_id = b and t.kind = open_task.kind and t.subject_key = open_task.subject_key
       and t.status = 'open';
    return pg_catalog.jsonb_build_object('task', made, 'opened', false);
  end;
  return pg_catalog.jsonb_build_object('task', made, 'opened', true);
end;
$$;
revoke all on function control.open_task(text, jsonb, text, text) from public;
grant execute on function control.open_task(text, jsonb, text, text) to ledger_app;

-- ---------------------------------------------------------------- the feed cursor

create table control.feed_cursor (
  business_id    uuid not null references foundation.business (id),
  -- a job kind: the consumer that keeps its place
  consumer       text not null,
  last_event_no  bigint not null default 0 check (last_event_no >= 0),
  moved_at       timestamptz not null default pg_catalog.clock_timestamp(),
  primary key (business_id, consumer),
  foreign key (business_id, consumer) references control.job_kind (business_id, kind)
);
alter table control.feed_cursor enable row level security;
create policy feed_cursor_of_business on control.feed_cursor for select to ledger_app
  using (foundation.session_business_is(business_id));

-- Where a consumer has read up to: 0 when it never moved.
create function control.feed_cursor_of(consumer text) returns bigint
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce((select c.last_event_no from control.feed_cursor c
                    where c.business_id = foundation.current_business() and c.consumer = feed_cursor_of.consumer), 0)
$$;
revoke all on function control.feed_cursor_of(text) from public;
grant execute on function control.feed_cursor_of(text) to ledger_app;

-- The cursor moves from where the consumer read it to where it has acted up to, and from nowhere else: a second
-- worker that read the same place finds it moved, and is refused, named where it is. A consumer is a kind of job of
-- the business, and its cursor never passes the newest event: past it, every event up to there would be skipped.
create function control.move_feed_cursor(consumer text, from_no bigint, to_no bigint) returns bigint
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  now_at bigint;
  newest bigint;
begin
  if not exists (select 1 from control.job_kind k where k.business_id = b and k.kind = consumer) then
    perform kernel.invalid(pg_catalog.format('%s is not a kind of job here: a feed consumer is a job', consumer));
  end if;
  if to_no < from_no then
    perform kernel.invalid(pg_catalog.format('the feed cursor of %s moves forward, not from %s back to %s',
                                             consumer, from_no, to_no));
  end if;
  select coalesce(max(e.seq), 0) into newest from kernel.event e where e.business_id = b;
  if to_no > newest then
    perform kernel.invalid(pg_catalog.format('the feed cursor of %s cannot move to %s: the newest event is %s',
                                             consumer, to_no, newest));
  end if;
  insert into control.feed_cursor (business_id, consumer, last_event_no) values (b, consumer, 0)
  on conflict do nothing;
  select c.last_event_no into now_at from control.feed_cursor c
   where c.business_id = b and c.consumer = move_feed_cursor.consumer for update;
  if now_at <> from_no then
    perform kernel.refuse('feed.cursor-moved',
      pg_catalog.jsonb_build_object('consumer', consumer, 'at', now_at, 'expected', from_no),
      pg_catalog.format('the feed cursor of %s is at %s, not %s: another worker moved it', consumer, now_at, from_no));
  end if;
  update control.feed_cursor c set last_event_no = to_no, moved_at = pg_catalog.clock_timestamp()
   where c.business_id = b and c.consumer = move_feed_cursor.consumer;
  return to_no;
end;
$$;
revoke all on function control.move_feed_cursor(text, bigint, bigint) from public;
grant execute on function control.move_feed_cursor(text, bigint, bigint) to ledger_app;

-- ---------------------------------------------------------------- a module's pack, held for a command

-- The state of a module's domain pack in the business, its row locked FOR SHARE in the caller's transaction (MOD-003):
-- a removal takes the row FOR UPDATE (control.retire_pack, 0039), so it waits for a module command under way, and a
-- module command waits for a removal under way. Null when the business never installed it. A definer's function,
-- as the service has no right to lock a control row itself.
create function control.module_pack_held(module text) returns text
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  select p.state from control.pack p
   where p.business_id = foundation.current_business() and p.code = module_pack_held.module
   for share
$$;
revoke all on function control.module_pack_held(text) from public;
grant execute on function control.module_pack_held(text) to ledger_app;

-- ---------------------------------------------------------------- the modules' migrations

create table public._ledger_module_migrations (
  module       text not null check (module ~ '^[a-z][a-z0-9]{0,30}$'),
  version      bigint not null check (version > 0),
  description  text not null,
  checksum     bytea not null,
  applied_at   timestamptz not null default pg_catalog.clock_timestamp(),
  -- the order they were applied in, across modules
  applied_no   bigint generated always as identity,
  primary key (module, version)
);
revoke all on public._ledger_module_migrations from public;
grant select on public._ledger_module_migrations to ledger_app;
