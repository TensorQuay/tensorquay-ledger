-- What a business decided itself on a permission outlives a pack's upgrade (milestone M8, after 0039, 0060 and 0084). Who decided
-- last is in the history: the last permission.set on that role and resource. An upgrade asks it once, for all its permissions.

create index event_permissions on kernel.event (business_id, seq) where command = 'permission.set';

-- A task about a permission says what a role may do: as one about a key, only who sees the whole business finds it.
create or replace function control.task_in_reach(t control.task) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select ((t.subject ->> 'credential' is null and t.subject ->> 'permission' is null)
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

-- pack.finish: as 0039's, with `wider`: the permissions that are wider than somebody here or the pack would have them. Each is one task,
-- until it is answered; the same question, once a person closed it, is not asked again by a later version. An upgrade names under
-- `still` those that are as they were and wider still: the question about any other permission of the pack is closed.
create or replace function control.finish_pack(r jsonb) returns jsonb
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'code';
  held control.pack;
  ends text;
  one jsonb;
  asked jsonb;
  open_now text[] := '{}';
begin
  select * into held from control.pack p where p.business_id = b and p.code = code for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no pack %s', coalesce(code, '(none)')));
  end if;
  if held.state not in ('installing', 'upgrading', 'removing') then
    perform kernel.invalid(pg_catalog.format('pack %s is %s: only an install under way is finished', code, held.state));
  end if;
  ends := case when held.state = 'removing' then 'removed' else 'installed' end;
  update control.pack p set state = ends, finished_event_id = ev where p.business_id = b and p.code = code;
  for one in select w.value from pg_catalog.jsonb_array_elements(coalesce(r -> 'wider', '[]'::jsonb)) w loop
    asked := pg_catalog.jsonb_build_object('permission', (one ->> 'role') || '/' || (one ->> 'resource'), 'pack', code,
                                           'stands', one ->> 'stands', 'gives', one ->> 'gives');
    open_now := open_now || (asked ->> 'permission');
    -- an older question on the same permission says what is no longer so
    update control.task t set status = 'closed', closed_event_id = ev, note = 'asked anew: the pack or the permission has changed'
     where t.business_id = b and t.status = 'open' and t.subject ->> 'pack' = code
       and t.subject ->> 'permission' = asked ->> 'permission' and t.subject <> asked;
    -- answered: closed by a person, not by a later version
    continue when exists (select 1 from control.task t
                            join kernel.event e on e.business_id = t.business_id and e.id = t.closed_event_id
                            join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id
                           where t.business_id = b and t.subject = asked and a.kind <> 'installer');
    perform control.open_task('flag', asked,
      pg_catalog.left('pack.wider:' || code || ':' || (asked ->> 'permission'), 200), one ->> 'sentence');
  end loop;
  update control.task t set status = 'closed', closed_event_id = ev, note = 'no longer wider than the pack''s'
   where t.business_id = b and t.status = 'open' and t.kind = 'flag' and t.subject ->> 'pack' = code and t.subject ? 'permission'
     and not t.subject ->> 'permission' = any (open_now)
     and not coalesce(r -> 'still', '[]'::jsonb) ? (t.subject ->> 'permission');
  return pg_catalog.jsonb_build_object('kind', 'pack', 'code', code, 'version', held.version, 'state', ends);
end;
$$;
