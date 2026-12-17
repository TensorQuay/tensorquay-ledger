-- M7, task 5f: saved reports (design m7-shared-services.md, "Task 5f in detail").
--
-- A saved report is a question kept under a code: the inputs of report.query as they were given, and nothing else. The
-- gate checks the question against the model before it calls control.save_report. It runs as its asker.

create table control.saved_report (
  business_id       uuid not null references foundation.business (id),
  code              text not null check (code ~ '^[a-z][a-z0-9_-]{0,62}$'),
  version           integer not null default 1 check (version >= 1),
  name              text check (name is null or pg_catalog.length(pg_catalog.btrim(name)) > 0),
  -- the inputs of report.query, as given
  question          jsonb not null check (pg_catalog.jsonb_typeof(question) = 'object'),
  origin            text not null check (origin in ('pack', 'business')),
  created_event_id  uuid not null,
  retired_event_id  uuid,
  primary key (business_id, code, version),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id) deferrable initially deferred,
  foreign key (business_id, retired_event_id) references kernel.event (business_id, id) deferrable initially deferred
);
create unique index saved_report_one_live on control.saved_report (business_id, code) where retired_event_id is null;

-- report.save: version 1 of a code, or its next version; the live version before is retired by the same event. Saved
-- by the installer, it is a pack's.
create function control.save_report(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  question jsonb := r -> 'question';
  by_installer boolean;
  next_version integer;
begin
  if coalesce(code, '') !~ '^[a-z][a-z0-9_-]{0,62}$' then
    perform kernel.invalid('a report needs a code: lower-case letters, digits, hyphens and underscores');
  end if;
  if question is null or pg_catalog.jsonb_typeof(question) <> 'object' or not (question ? 'measures') then
    perform kernel.invalid(pg_catalog.format('report %s: it keeps a question, with its measures', code));
  end if;
  -- who runs the command: the session's actor, as the gate set it (the event itself is written at the command's end)
  select a.kind = 'installer' into by_installer
    from foundation.actor a
   where a.business_id = b and a.id::text = coalesce(pg_catalog.current_setting('ledger.actor_id', true), '');
  update control.saved_report s set retired_event_id = ev
   where s.business_id = b and s.code = code and s.retired_event_id is null;
  select coalesce(pg_catalog.max(s.version), 0) + 1 into next_version
    from control.saved_report s where s.business_id = b and s.code = code;
  insert into control.saved_report (business_id, code, version, name, question, origin, created_event_id)
  values (b, code, next_version, nullif(pg_catalog.btrim(coalesce(r ->> 'name', '')), ''), question,
          case when coalesce(by_installer, false) then 'pack' else 'business' end, ev);
  return pg_catalog.jsonb_build_object('kind', 'report', 'code', code, 'version', next_version);
end;
$$;

-- report.retire: the live version is retired.
create function control.retire_report(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  held control.saved_report;
begin
  select s.* into held from control.saved_report s
   where s.business_id = b and s.code = code and s.retired_event_id is null for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no report %s to retire', coalesce(code, '(none)')));
  end if;
  update control.saved_report s set retired_event_id = ev
   where s.business_id = b and s.code = code and s.version = held.version;
  return pg_catalog.jsonb_build_object('kind', 'report', 'code', code, 'version', held.version, 'retired', true);
end;
$$;

grant execute on function control.save_report(jsonb) to ledger_app;
grant execute on function control.retire_report(jsonb) to ledger_app;
