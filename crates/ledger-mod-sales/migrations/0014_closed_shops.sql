-- Where a command on a closed unit's paper lands (milestone M8; core migration 0112): 0005's, with that alone changed.

create or replace function mod_sales.lands(command text, m jsonb) returns text[]
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  named text := coalesce(m ->> 'invoice', m ->> 'payment', m ->> 'of', m ->> 'refund');
  units text[] := '{}';
  paper record;
begin
  if command = 'payout.record' then
    return array(select u.id::text from foundation.org_unit u where u.business_id = b and u.parent_id is null);
  end if;
  if m ->> 'location' is not null then
    units := coalesce(array(select a.org_unit_id::text from kernel.account a
                             where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(m ->> 'location')
                               and a.org_unit_id is not null), '{}');
    if command not in ('refund.record', 'exchange.record') then
      return units;
    end if;
  end if;
  if named is not null then
    select d.org_unit_id as unit, kernel.unit_closed(d.org_unit_id) is not null as closed into paper from kernel.document d
       where d.business_id = b and (pg_catalog.upper(d.number) = pg_catalog.upper(named)
              or (m ->> 'of' is not null and d.doc_type in ('sale', 'invoice')
                  and d.created_event_id = (select e.id from kernel.event e
                                             where e.business_id = b and e.idempotency_key = named)))
       order by d.number limit 1;
    if not found then
      return units;
    end if;
    -- a closed unit's paper: a refund or an exchange lands in the unit that takes the goods, or at the root; the rest in the open unit above
    if paper.closed and command in ('refund.record', 'exchange.record') then
      return case when pg_catalog.cardinality(units) > 0 then units
                  else array(select u.id::text from foundation.org_unit u where u.business_id = b and u.parent_id is null) end;
    end if;
    return units || kernel.open_above(paper.unit)::text;
  end if;
  if command = 'quote.create' then
    return array(select u.id::text from foundation.org_unit u where u.business_id = b and u.parent_id is null);
  end if;
  return units;
end;
$$;
