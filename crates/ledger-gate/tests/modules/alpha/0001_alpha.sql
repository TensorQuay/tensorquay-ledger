-- The test module alpha (M8, task 2c, crates/ledger-gate/tests/modules.rs): its schema; its kinds of task and job; and
-- its job's rights (its one job-only command, and event.list for its feed consumer), for every business and for one
-- made later. The rights are given when the role `job` is made, by a trigger on control.role, not on the business: they
-- need the role, and so do not depend on the order in which the business's own triggers fire.
create schema mod_alpha;

create function mod_alpha.ship(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.task_kind (business_id, kind, owner) values (b, 'alpha.check', 'alpha') on conflict do nothing;
  insert into control.job_kind (business_id, kind, owner)
    values (b, 'alpha.feed', 'alpha'), (b, 'alpha.tidy', 'alpha') on conflict do nothing;
$$;

create function mod_alpha.grant_job(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.permission (business_id, role_code, resource, scope_kind)
  values (b, 'job', 'command:alpha.note', 'all'), (b, 'job', 'read:event.list', 'all'),
         -- to follow an event to its party, personal fields included: read, and logged, as the job's
         (b, 'job', 'read:record.get', 'all'), (b, 'job', 'class:personal', 'all');
$$;

create function mod_alpha.role_gets_alpha() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  perform mod_alpha.grant_job(new.business_id);
  return null;
end;
$$;

create trigger job_role_gets_alpha after insert on control.role
  for each row when (new.code = 'job') execute function mod_alpha.role_gets_alpha();
select mod_alpha.grant_job(r.business_id) from control.role r where r.code = 'job';

create function mod_alpha.business_gets_alpha() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  perform mod_alpha.ship(new.id);
  return null;
end;
$$;

create trigger business_ships_module_alpha after insert on foundation.business
  for each row execute function mod_alpha.business_gets_alpha();
select mod_alpha.ship(f.id) from foundation.business f;
