-- What `tql status` says of the jobs (milestone M8). It took each job's last run out of the newest hundred of all kinds. Two kinds
-- of the core's and two of the stock pack's run every fifteen seconds and each run was kept, so a hundred were six minutes: whoever
-- looked in the morning did not see that the night's reconcile had failed, or that it had not run.
--
-- - control.last_night(at, now): the hour a nightly kind was last due, and until when that night lasts. One place says what "due"
--   means: control.nightly_due (0032's) asks it, and so does the status.
-- - control.last_job_runs(kinds): each kind the service names, with its last run.
-- - control.clear_job_runs(...): the runs of every tick that did nothing, a part at a time.

create function control.last_night(at_local time, now timestamptz, out due timestamptz, out until timestamptz)
language sql stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select n.due, n.due + interval '4 hours'
    from foundation.business f
    cross join lateral (select ((((now at time zone f.time_zone)::date) - ago + at_local) at time zone f.time_zone) as due
                          from pg_catalog.unnest(array[0, 1]) ago) n
   where f.id = foundation.current_business() and n.due <= now
   order by n.due desc limit 1
$$;

create or replace function control.nightly_due(kind text, at_local time, now timestamptz) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select now < n.until
     and not exists (select 1 from control.job_run r
                      where r.business_id = foundation.current_business() and r.kind = nightly_due.kind
                        and r.status = 'done' and r.finished_at >= n.due)
    from control.last_night(at_local, now) n
$$;

-- Each of `kinds` ([{"kind", "at"}], `at` the hour of a nightly one), in the order given:
--   never     it has not run yet
--   running   somebody runs it now: its lock is held (Gate::run_job takes the same)
--   cut off   it began and nobody runs it: the service or the machine stopped in the middle
--   missed    a nightly one that has not run since the hour of the last night that is over
--   or how it ended: done, failed, abandoned
-- Beside the first, the third and the fourth of these the last run that ended (`before`), so that nothing hides a failure.
create function control.last_job_runs(kinds jsonb) returns jsonb
language plpgsql volatile
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  one jsonb;
  r control.job_run;
  o control.job_run;
  night_due timestamptz;
  night_until timestamptz;
  word text;
  said jsonb := '[]'::jsonb;
begin
  for one in select * from pg_catalog.jsonb_array_elements(kinds) loop
    select * into r from control.job_run x
     where x.business_id = b and x.kind = one ->> 'kind' order by x.started_at desc limit 1;
    word := coalesce(r.status, 'never');
    if word = 'running' and not control.job_is_held(b, one ->> 'kind') then
      -- it may have ended between the two looks: its end is written before its lock is let go, so a second look sees it
      select * into r from control.job_run x where x.business_id = b and x.id = r.id;
      word := case when r.status = 'running' then 'cut off' else r.status end;
    end if;
    night_due := null;
    if one ->> 'at' is not null and word not in ('never', 'running', 'cut off') then
      select n.due, n.until into night_due, night_until from control.last_night((one ->> 'at')::time, pg_catalog.clock_timestamp()) n;
      -- tonight's may still come: then the night before it is the last that is over
      if night_until > pg_catalog.clock_timestamp() then
        select n.due into night_due from control.last_night((one ->> 'at')::time, night_due - interval '1 second') n;
      end if;
      if r.finished_at < night_due then
        word := 'missed';
      end if;
    end if;
    o := null;
    if word in ('running', 'cut off', 'missed') then
      select * into o from control.job_run x
       where x.business_id = b and x.kind = one ->> 'kind' and x.status <> 'running' order by x.started_at desc limit 1;
    end if;
    said := said || pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
      'kind', one ->> 'kind', 'status', word, 'nightly_at', one ->> 'at',
      'due', case when word = 'missed' then night_due end,
      'started_at', case when word <> 'missed' then r.started_at end,
      'finished_at', case when word <> 'missed' then r.finished_at end,
      'outcome', case when word <> 'missed' then r.outcome end,
      'before', case when o.id is not null then
        pg_catalog.jsonb_build_object('status', o.status, 'finished_at', o.finished_at, 'outcome', o.outcome) end));
  end loop;
  return said;
end;
$$;

-- Whether somebody holds a kind's lock, in this database: the one of `pg_try_advisory_lock(bigint)`, whose two halves pg_locks shows.
create function control.job_is_held(b uuid, kind text) returns boolean
language sql volatile
security definer
set search_path = pg_catalog, pg_temp
as $$
  select exists (select 1 from pg_catalog.pg_locks l
                  where l.locktype = 'advisory' and l.granted and l.objsubid = 1
                    and l.database = (select d.oid from pg_catalog.pg_database d where d.datname = pg_catalog.current_database())
                    and ((l.classid::bigint << 32) | l.objid::bigint)
                      = pg_catalog.hashtextextended('ledger-job:' || b || ':' || kind, 0))
$$;

-- The runs that did nothing go after `days`, those that failed after `failed_days`, at most `most` in one call: over twenty
-- thousand are written a day, and a shop that is upgraded late has years of them. Only of the kinds that run at every tick, which
-- the service names. What did something stays, every nightly run, and the last of each kind. A kind whose answer is no plain zero
-- did something.
create function control.clear_job_runs(days integer, failed_days integer, kinds text[], most integer) returns bigint
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  gone bigint;
begin
  delete from control.job_run x
   where x.business_id = b
     and x.id = any (array(
       select r.id
         from pg_catalog.unnest(kinds) k (kind)
         cross join lateral (select n.id, n.started_at from control.job_run n
                              where n.business_id = b and n.kind = k.kind order by n.started_at desc limit 1) last
         join control.job_run r on r.business_id = b and r.kind = k.kind and r.started_at < last.started_at
        where (r.status = 'done' and coalesce(r.outcome -> 'count', r.outcome -> 'acted') = '0'::jsonb
               and r.started_at < pg_catalog.clock_timestamp() - days * interval '1 day')
           or (r.status in ('failed', 'abandoned')
               and r.started_at < pg_catalog.clock_timestamp() - failed_days * interval '1 day')
        limit most));
  get diagnostics gone = row_count;
  return gone;
end;
$$;

revoke all on function control.last_night(time, timestamptz), control.last_job_runs(jsonb), control.job_is_held(uuid, text),
  control.clear_job_runs(integer, integer, text[], integer) from public;
grant execute on function control.last_job_runs(jsonb), control.clear_job_runs(integer, integer, text[], integer) to ledger_app;
