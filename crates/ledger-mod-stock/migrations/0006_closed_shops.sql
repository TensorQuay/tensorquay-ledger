-- What only this module knows of a unit that closes (milestone M8; core migration 0088): a count open at one of its locations,
-- and goods on their way to one. A transfer to a closed unit could never arrive, so none is sent there either.

create function mod_stock.unit_closes() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  counted record;
  coming record;
begin
  select d.number, a.code as location into counted
    from mod_stock.count c
    join kernel.document d on d.business_id = c.business_id and d.id = c.document_id and d.status = 'open'
    join kernel.account a on a.business_id = c.business_id and a.id = c.location_account_id and a.org_unit_id = new.id
   where c.business_id = new.business_id
   order by d.number limit 1;
  if found then
    perform kernel.refuse('unit.open-count', pg_catalog.jsonb_build_object('unit', new.code, 'count', counted.number),
      pg_catalog.format('%s is being counted (%s at %s): post the count or cancel it first', new.code, counted.number,
                        counted.location));
  end if;
  select d.number, a.code as location into coming
    from mod_stock.transfer t
    join kernel.document d on d.business_id = t.business_id and d.id = t.document_id and d.status = 'in_transit'
    join kernel.account a on a.business_id = t.business_id and a.id = t.to_account_id and a.org_unit_id = new.id
   where t.business_id = new.business_id
   order by d.number limit 1;
  if found then
    perform kernel.refuse('unit.goods-coming', pg_catalog.jsonb_build_object('unit', new.code, 'transfer', coming.number),
      pg_catalog.format('%s is on its way to %s: let it arrive, or write off what was lost, first', coming.number,
                        coming.location));
  end if;
  return new;
end;
$$;
revoke all on function mod_stock.unit_closes() from public;
create trigger stock_unit_closes before update of status on foundation.org_unit
  for each row when (new.status = 'closed' and old.status <> 'closed') execute function mod_stock.unit_closes();

create function mod_stock.sent_to_an_open_unit() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  goes_to record;
begin
  select u.code, u.status, a.code as location into goes_to
    from kernel.account a join foundation.org_unit u on u.business_id = a.business_id and u.id = a.org_unit_id
   where a.business_id = new.business_id and a.id = new.to_account_id;
  if goes_to.status = 'closed' then
    perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', goes_to.code, 'account', goes_to.location),
      pg_catalog.format('the unit %s is closed: nothing is sent to its location %s', goes_to.code, goes_to.location));
  end if;
  return new;
end;
$$;
revoke all on function mod_stock.sent_to_an_open_unit() from public;
create trigger transfer_to_an_open_unit before insert on mod_stock.transfer
  for each row execute function mod_stock.sent_to_an_open_unit();

-- 0002's reorder points: a place of a closed unit runs short of nothing. `closed` says so where every point is asked for, and the
-- nightly check closes the task that stood open. The point stays, for a unit that is opened again.
create or replace function mod_stock.low(location text, every boolean, event_seq bigint) returns jsonb
language sql
stable
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'sku', r.sku, 'location', r.code, 'on_hand', r.on_hand::text, 'min_qty', r.min_qty::text,
           'target_qty', r.target_qty::text, 'in_transit', r.in_transit::text,
           'below', r.on_hand < r.min_qty and not r.closed, 'task', r.task)
           || case when r.closed then '{"closed": true}'::jsonb else '{}'::jsonb end order by r.code, r.sku), '[]'::jsonb)
    from (select v.sku, a.code, p.min_qty, p.target_qty,
                 exists (select 1 from foundation.org_unit u where u.business_id = a.business_id and u.id = a.org_unit_id
                            and u.status = 'closed') as closed,
                 mod_stock.on_hand_at(p.business_id, p.location_account_id, p.variant_id) as on_hand,
                 mod_stock.in_transit_to(p.business_id, p.location_account_id, p.variant_id) as in_transit,
                 (select t.id from control.task t where t.business_id = p.business_id and t.kind = 'reorder'
                     and t.status = 'open' and t.subject_key = p.variant_id || '/' || p.location_account_id) as task
            from mod_stock.reorder_point p
            join kernel.account a on a.business_id = p.business_id and a.id = p.location_account_id
            join kernel.item_variant v on v.business_id = p.business_id and v.id = p.variant_id
           where foundation.session_business_is(p.business_id)
             and (location is null or pg_catalog.upper(a.code) = pg_catalog.upper(location))
             and (event_seq is null or exists (
                   select 1 from kernel.event e
                     join kernel.entry n on n.business_id = e.business_id and n.event_id = e.id
                     join kernel.entry_line l on l.business_id = n.business_id and l.entry_id = n.id
                    where e.business_id = p.business_id and e.seq = event_seq
                      and l.account_id = p.location_account_id and l.variant_id = p.variant_id))) r
   where every or (r.on_hand < r.min_qty and not r.closed)
$$;
