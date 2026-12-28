-- Who may approve a request that lands in no unit (milestone M8; found with task 11). The permission was asked for in each unit it lands in:
-- where there is none, a new customer or a setting, nothing was asked, and every active person was named. A command of the owner's waited
-- for a shop assistant who may approve nothing.

-- 0021's, and the permission asked for once where no unit asks for it. `units` is a list, or left out.
create or replace function control.approvers(a jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(distinct who.code order by who.code), '[]'::jsonb)
    from foundation.actor who
   where who.business_id = foundation.current_business() and who.kind = 'person' and who.status = 'active'
     and who.code not in (coalesce(a ->> 'proposer', ''), coalesce(a ->> 'person', ''))
     -- what lands in no unit, a customer or a setting, asks for the permission all the same, wherever it holds
     and (pg_catalog.jsonb_array_length(coalesce(a -> 'units', '[]'::jsonb)) > 0 or exists (
       select 1 from control.role_grant g
         join control.permission p on p.business_id = g.business_id and p.role_code = g.role_code
        where g.business_id = who.business_id and g.actor_id = who.id and g.revoked_at is null
          and coalesce(g.valid_from <= pg_catalog.clock_timestamp(), true) and coalesce(g.valid_to > pg_catalog.clock_timestamp(), true)
          and p.resource in ('group:*', 'group:approval', 'command:approval.approve') and not coalesce(p.propose, false)))
     and not exists (
       select 1 from pg_catalog.jsonb_array_elements_text(coalesce(a -> 'units', '[]'::jsonb)) unit
        where not exists (
          select 1 from control.role_grant g
            join control.permission p on p.business_id = g.business_id and p.role_code = g.role_code
           where g.business_id = who.business_id and g.actor_id = who.id and g.revoked_at is null
             and (g.valid_from is null or g.valid_from <= pg_catalog.clock_timestamp())
             and (g.valid_to is null or g.valid_to > pg_catalog.clock_timestamp())
             and p.resource in ('group:*', 'group:approval', 'command:approval.approve')
             and not p.propose
             and (p.scope_kind in ('all', 'own') or exists (
                   select 1 from control.role_grant_unit gu
                     join foundation.org_unit gun on gun.business_id = gu.business_id and gun.id = gu.org_unit_id
                     join foundation.org_unit u on u.business_id = gun.business_id and u.id::text = unit
                    where gu.business_id = g.business_id and gu.grant_id = g.id and starts_with(u.path, gun.path)))))
$$;
