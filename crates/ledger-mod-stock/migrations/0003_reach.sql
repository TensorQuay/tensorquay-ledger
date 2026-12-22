-- A document out of the session's reach is not found (milestone M8, a fix after task 8b-4; core migration 0070): a
-- transfer or a count named by its number or by the key of the command that made it is found only when the session
-- may see it (`kernel.in_reach`), and otherwise answers as one that does not exist, so a refusal never tells of
-- another shop's transfer or count. A transfer is also in reach where it goes: its arrival is the receiving shop's
-- (it lands there), though the transfer is the sending shop's document.

-- Whether a document is a transfer to a location the session sees: the unit it goes to, not the transit location's.
create function mod_stock.goes_to_sight(d kernel.document) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select exists (select 1 from mod_stock.transfer t
                   join kernel.account a on a.business_id = t.business_id and a.id = t.to_account_id
                  where t.business_id = d.business_id and t.document_id = d.id
                    and foundation.sees_unit(a.org_unit_id))
$$;

-- The lookup (0002's), in reach.
create or replace function mod_stock.document_named(doc_type text, name text) returns kernel.document
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  d kernel.document;
begin
  select * into d from kernel.document x where x.business_id = b and x.doc_type = doc_type and x.number = name;
  if not found then
    select x.* into d from kernel.document x
      join kernel.event e on e.business_id = x.business_id and e.id = x.created_event_id
     where x.business_id = b and x.doc_type = doc_type and e.idempotency_key = name
     order by x.number limit 1;
  end if;
  if d.id is not null and (kernel.in_reach(d) or mod_stock.goes_to_sight(d)) then
    return d;
  end if;
  perform kernel.invalid(pg_catalog.format('there is no %s %s: name it by its number or by the key of the command that made it',
    pg_catalog.replace(doc_type, '_', ' '), coalesce(name, '(none)')));
  return d;
end;
$$;
