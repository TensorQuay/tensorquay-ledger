-- What is there already (milestone M8, after 0074). The guided set-up and a shop's packs name the same accounts, and either
-- refused the other's: a plan now looks at what the business has before its first step.

-- The objects of these kinds and codes that the business has: what must agree for one to be taken as it is (`must`), and
-- what stays the business's own and is only said (`own`). Asked with a list of {kind, code}.
create function control.there(asked jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with wanted as (
    select w.value ->> 'kind' as kind, w.value ->> 'code' as code from pg_catalog.jsonb_array_elements(asked) w
  ),
  found as (
    select w.kind, a.code,
           pg_catalog.jsonb_build_object('kind', a.kind, 'currency', a.currency, 'values_stock', a.valued_by_variant,
                                         'cost_account', c.code) as must,
           pg_catalog.jsonb_build_object('name', a.name, 'allow_negative', a.allow_negative, 'unit', u.code) as own
      from wanted w
      join kernel.account a on a.business_id = foundation.current_business()
                           and pg_catalog.upper(a.code) = pg_catalog.upper(w.code)
      left join kernel.account c on c.business_id = a.business_id and c.id = a.cost_account_id
      left join foundation.org_unit u on u.business_id = a.business_id and u.id = a.org_unit_id
     where w.kind = 'account'
    union all
    select w.kind, u.code, pg_catalog.jsonb_build_object('under', p.code), pg_catalog.jsonb_build_object('name', u.name)
      from wanted w
      join foundation.org_unit u on u.business_id = foundation.current_business()
                                and pg_catalog.upper(u.code) = pg_catalog.upper(w.code) and u.status = 'open'
      left join foundation.org_unit p on p.business_id = u.business_id and p.id = u.parent_id
     where w.kind = 'unit'
    union all
    select w.kind, r.code, pg_catalog.jsonb_build_object('for_kind', r.for_kind), pg_catalog.jsonb_build_object('name', r.name)
      from wanted w
      join control.role r on r.business_id = foundation.current_business() and r.code = w.code
     where w.kind = 'role'
    union all
    select w.kind, w.code, '{}'::jsonb,
           pg_catalog.jsonb_build_object('scope', p.scope_kind, 'propose', p.propose, 'limits', p.limits,
                                         'allowed_inputs', p.allowed_inputs)
      from wanted w
      join control.permission p on p.business_id = foundation.current_business()
                               and p.role_code || '/' || p.resource = w.code
     where w.kind = 'permission'
    union all
    -- a setting somebody has set; one that only has its default is not
    select w.kind, w.code, '{}'::jsonb, pg_catalog.jsonb_build_object('value', v.value)
      from wanted w
      join lateral (select x.value from control.setting_value x
                     where x.business_id = foundation.current_business() and x.code = w.code
                     order by x.seq desc limit 1) v on true
     where w.kind = 'setting_value'
  )
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('kind', kind, 'code', code, 'must', must, 'own', own)),
                  '[]'::jsonb) from found
$$;
revoke all on function control.there(jsonb) from public;
grant execute on function control.there(jsonb) to ledger_app;
