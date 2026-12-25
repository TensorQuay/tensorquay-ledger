-- Who holds a key, and a key that guesses (milestone M8, after 0083). An owner could not see which keys work, whose they
-- are or when they were last used; a person could not take back their own agent's; and nobody was told when a key tried
-- address after address that is not there.

-- When a key was last used, by the hour and no finer: enough to see that a lost one is still in use, too little to
-- follow a person's day. Not part of the history: it is no change of the business's records.
alter table foundation.credential add column last_used_hour timestamptz;
grant select (last_used_hour) on foundation.credential to ledger_app;

create function foundation.credential_used(credential uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  update foundation.credential c set last_used_hour = pg_catalog.date_trunc('hour', pg_catalog.clock_timestamp())
   where c.business_id = foundation.current_business() and c.id = $1
     and c.last_used_hour is distinct from pg_catalog.date_trunc('hour', pg_catalog.clock_timestamp())
$$;
revoke all on function foundation.credential_used(uuid) from public;
grant execute on function foundation.credential_used(uuid) to ledger_app;

-- The keys, the newest first: of everyone, or of one person (their own and their agents'). Never a digest. Who does not
-- see everything finds their own and their agents' here, whatever they ask for: a role that manages access at one shop
-- is no sight of everybody's keys and hours.
create function control.credentials(of_person text) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'credential', pg_catalog.replace(c.id::text, '-', ''), 'actor', a.code, 'kind', a.kind, 'for', p.code,
           'label', c.label, 'made', c.created_at, 'ends', c.expires_at, 'last_used_hour', c.last_used_hour,
           'revoked', c.revoked_at,
           -- as foundation.verify_credential takes it
           'works', c.revoked_at is null and (c.expires_at is null or c.expires_at > pg_catalog.clock_timestamp())
                    and a.status = 'active' and coalesce(p.status, 'active') = 'active')
           order by c.created_at desc, c.id desc), '[]'::jsonb)
    from foundation.credential c
    join foundation.actor a on a.business_id = c.business_id and a.id = c.actor_id
    left join foundation.actor p on p.business_id = a.business_id and p.id = a.principal_id
   where c.business_id = foundation.current_business()
     and ($1 is null or pg_catalog.lower($1) in (a.code, p.code))
     and (coalesce(pg_catalog.current_setting('ledger.scope', true), '') = 'all'
          or pg_catalog.current_setting('ledger.actor_id', true) in (a.id::text, a.principal_id::text))
$$;
revoke all on function control.credentials(text) from public;
grant execute on function control.credentials(text) to ledger_app;

-- control.sign_ins (0053's): the same rule. It gave everybody's enrolment to who manages access at one shop.
create or replace function control.sign_ins() returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'actor', a.code, 'hash_alg', s.hash_alg, 'digits', s.digits, 'period', s.period,
           'enrolled_at', s.confirmed_at,
           'locked_until', case when s.locked_until > pg_catalog.clock_timestamp() then s.locked_until end)
           order by a.code), '[]'::jsonb)
    from foundation.sign_in_code s
    join foundation.actor a on a.business_id = s.business_id and a.id = s.actor_id
   where s.business_id = foundation.current_business()
     and (coalesce(pg_catalog.current_setting('ledger.scope', true), '') = 'all'
          or pg_catalog.current_setting('ledger.actor_id', true) = a.id::text)
$$;

-- A page session stands on the enrolment it was opened with. When that ends (signin.revoke), or another replaces it (a
-- new phone), the person's open sessions end in the same transaction: they lived on for up to ten minutes, and could
-- approve. A sign-in under way holds the enrolment's row until its session is there, so none slips in between.
create function foundation.end_page_sessions() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  update foundation.page_session p set expires_at = pg_catalog.clock_timestamp()
   where p.business_id = old.business_id and p.actor_id = old.actor_id and p.expires_at > pg_catalog.clock_timestamp();
  return null;
end;
$$;
revoke all on function foundation.end_page_sessions() from public;
create trigger an_ended_enrolment_ends_its_sessions after delete on foundation.sign_in_code
  for each row execute function foundation.end_page_sessions();
create trigger a_new_enrolment_ends_the_old_sessions after update of link_id on foundation.sign_in_code
  for each row execute function foundation.end_page_sessions();

-- `credential.takeback`: a person ends a key of their own, or of an agent that works for them. Any other is answered as
-- one that does not exist.
create function kernel.take_back_credential(c jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  mine text;
begin
  select a.code into mine
    from foundation.credential x
    join foundation.actor a on a.business_id = x.business_id and a.id = x.actor_id
   where x.business_id = foundation.current_business() and pg_catalog.replace(x.id::text, '-', '') = pg_catalog.replace(c ->> 'credential', '-', '')
     and pg_catalog.current_setting('ledger.actor_id', true) in (a.id::text, a.principal_id::text);
  if mine is null then
    perform kernel.invalid(pg_catalog.format('you have no key %s', c ->> 'credential'));
  end if;
  return kernel.revoke_credential(c) || pg_catalog.jsonb_build_object('actor', mine);
end;
$$;
revoke all on function kernel.take_back_credential(jsonb) from public;
grant execute on function kernel.take_back_credential(jsonb) to ledger_app;

-- `key.report`, the service's own, by the job: a key tried many addresses or calls that are not there or not its actor's.
-- One open task a key. The sentence holds nothing the key sent: an agent may read the tasks, and what a stranger wrote
-- must not reach it as words to follow.
create function control.report_guessing(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  k record;
begin
  select a.code, p.code as person into k
    from foundation.credential c
    join foundation.actor a on a.business_id = c.business_id and a.id = c.actor_id
    left join foundation.actor p on p.business_id = a.business_id and p.id = a.principal_id
   where c.business_id = foundation.current_business() and pg_catalog.replace(c.id::text, '-', '') = pg_catalog.replace(d ->> 'credential', '-', '');
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no credential %s', d ->> 'credential'));
  end if;
  perform control.log_access('guessing', pg_catalog.format('credential %s', d ->> 'credential'));
  return control.open_task('flag',
    pg_catalog.jsonb_build_object('credential', d ->> 'credential', 'actor', k.code, 'for', k.person, 'tries', d -> 'tries'),
    'guessing.' || pg_catalog.replace(d ->> 'credential', '-', ''),
    pg_catalog.format('%s%s tried %s different addresses or commands that are not there, or that it may not use, within five minutes. '
      || 'Its key was slowed for a quarter of an hour. If you did not expect this, stop it: tql credential revoke --credential %s.',
      k.code, coalesce(' (for ' || k.person || ')', ''), d ->> 'tries', d ->> 'credential'));
end;
$$;
revoke all on function control.report_guessing(jsonb) from public;
grant execute on function control.report_guessing(jsonb) to ledger_app;

alter table control.access_log drop constraint access_log_what_check;
alter table control.access_log add constraint access_log_what_check
  check (what in ('sign-in-failed', 'read-personal', 'sign-in-code-failed', 'sign-in-locked', 'guessing'));

-- the job may report it, in every business, now and when one is made (0027's, with the second right)
create or replace function control.ship_job_rights(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.permission (business_id, role_code, resource, scope_kind)
  select b, 'job', right_of.resource, 'all'
    from (values ('command:followup.close'), ('command:key.report')) right_of(resource)
   where exists (select 1 from control.role r where r.business_id = b and r.code = 'job')
$$;
insert into control.permission (business_id, role_code, resource, scope_kind)
select r.business_id, 'job', 'command:key.report', 'all' from control.role r where r.code = 'job';

-- control.task_in_reach (0072's): a task about a key is for who sees everything, not for a shop's staff, nor for the agent
-- it speaks of.
create or replace function control.task_in_reach(t control.task) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select (t.subject ->> 'credential' is null
          or coalesce(pg_catalog.current_setting('ledger.scope', true), '') = 'all')
     and not exists (
           select 1 from kernel.account a
            where a.business_id = t.business_id and a.org_unit_id is not null
              and pg_catalog.upper(a.code) in (
                    pg_catalog.upper(t.subject ->> 'location'), pg_catalog.upper(t.subject ->> 'account'),
                    pg_catalog.upper(t.subject -> 'inputs' ->> 'location'),
                    pg_catalog.upper(t.subject -> 'inputs' ->> 'from'), pg_catalog.upper(t.subject -> 'inputs' ->> 'to'))
              and not coalesce(foundation.sees_unit(a.org_unit_id), false))
     and (t.subject ->> 'cause_event' is null
          or coalesce(kernel.event_in_reach((t.subject ->> 'cause_event')::uuid), false))
     and not exists (select 1 from kernel.document d
                      where d.business_id = t.business_id and d.number = t.subject ->> 'document' and not kernel.in_reach(d))
     and not exists (select 1 from control.derivation x
                      where x.business_id = t.business_id and x.id::text = t.subject ->> 'derivation'
                        and not coalesce(kernel.event_in_reach(x.created_event_id), false))
$$;
