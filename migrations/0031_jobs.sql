-- M6, task 1: the jobs (design m6-foundation-exit.md, sections 5 and 6, "Task 1 in detail"; decision 0010). A run of a
-- job is the service's bookkeeping, kept here and outside the chain. What a job changes in the business goes through
-- the gate as commands of the actor `job`, with keys. One worker at a time per kind holds a session advisory lock;
-- this table only records the runs.

create table control.job_run (
  business_id  uuid not null references foundation.business (id),
  id           uuid not null default uuidv7(),
  kind         text not null check (kind in ('expire', 'follow-up')),
  worker       text not null check (worker <> ''),
  started_at   timestamptz not null default clock_timestamp(),
  finished_at  timestamptz,
  status       text not null default 'running' check (status in ('running', 'done', 'failed', 'abandoned')),
  outcome      jsonb not null default '{}'::jsonb check (jsonb_typeof(outcome) = 'object'),
  primary key (business_id, id),
  check ((status = 'running') = (finished_at is null))
);

create index job_run_by_kind on control.job_run (business_id, kind, started_at desc);

-- A run begins. The caller holds the kind's advisory lock, so any run of the kind still `running` is a dead worker's:
-- it is abandoned now. Returns the new run's id.
create function control.job_begin(kind text, worker text) returns uuid
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  run uuid;
begin
  update control.job_run r
     set status = 'abandoned', finished_at = clock_timestamp(),
         outcome = r.outcome || pg_catalog.jsonb_build_object('abandoned_by', job_begin.worker)
   where r.business_id = b and r.kind = job_begin.kind and r.status = 'running';
  insert into control.job_run (business_id, kind, worker) values (b, job_begin.kind, job_begin.worker)
  returning id into run;
  return run;
end
$$;

-- A run ends, done or failed, with what it did.
create function control.job_end(run uuid, status text, outcome jsonb) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  if job_end.status not in ('done', 'failed') then
    perform kernel.invalid('a run ends done or failed');
  end if;
  update control.job_run r
     set status = job_end.status, finished_at = clock_timestamp(), outcome = r.outcome || job_end.outcome
   where r.business_id = foundation.current_business() and r.id = job_end.run and r.status = 'running';
end
$$;

-- The last runs, newest first.
create function control.job_runs(most integer) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(x.j order by x.started_at desc), '[]'::jsonb)
    from (select r.started_at,
                 pg_catalog.jsonb_build_object('id', r.id, 'kind', r.kind, 'worker', r.worker, 'status', r.status,
                   'started_at', r.started_at, 'finished_at', r.finished_at, 'outcome', r.outcome) as j
            from control.job_run r
           where r.business_id = foundation.current_business()
           order by r.started_at desc
           limit greatest(1, least(most, 100))) x
$$;

grant execute on function control.job_begin(text, text) to ledger_app;
grant execute on function control.job_end(uuid, text, jsonb) to ledger_app;
grant execute on function control.job_runs(integer) to ledger_app;
