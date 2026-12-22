-- Locations in a profile and beside a set-up (milestone M8). A quantity account is a location of the kind shop until it
-- says otherwise, as 0002 has it; a stockroom could not say so once its account was there.

create function mod_stock.locations(codes text[]) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
           'code', a.code, 'name', a.name, 'kind', coalesce(l.kind, 'shop'), 'unit', u.code,
           'back_orders', case when a.allow_negative then true end, 'said', case when l.kind is not null then true end))
           order by a.id), '[]'::jsonb)
    from kernel.account a
    left join mod_stock.location l on l.business_id = a.business_id and l.account_id = a.id
    left join foundation.org_unit u on u.business_id = a.business_id and u.id = a.org_unit_id
   where a.business_id = foundation.current_business() and a.kind = 'quantity'
     and (codes is null and l.kind is not null or a.code = any (codes))
$$;
revoke all on function mod_stock.locations(text[]) from public;
grant execute on function mod_stock.locations(text[]) to ledger_app;

-- 0002's, with the kind: a shop or a stockroom, never to or from the in-transit location, whose stock is on its way.
create or replace function mod_stock.set_location(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  a kernel.account;
  kind text;
  done jsonb;
begin
  if m ->> 'back_orders' is null and m ->> 'kind' is null then
    perform kernel.invalid('location.set takes back_orders, true or false, or kind, shop or stockroom');
  end if;
  select * into a from kernel.account x
   where x.business_id = b and pg_catalog.upper(x.code) = pg_catalog.upper(m ->> 'location') and x.kind = 'quantity' for update;
  if not found then
    perform kernel.stock_location(m ->> 'location');
  end if;
  -- step 0: its location row, made the first time (a quantity account made before the module is a shop)
  insert into mod_stock.location (business_id, account_id, kind, created_event_id)
  values (b, a.id, 'shop', kernel.current_event_id()) on conflict do nothing;
  select l.kind into kind from mod_stock.location l where l.business_id = b and l.account_id = a.id for update;
  if m ->> 'kind' is not null and m ->> 'kind' <> kind then
    if 'in-transit' in (m ->> 'kind', kind) then
      perform kernel.refuse('location.in-transit', pg_catalog.jsonb_build_object('location', a.code, 'kind', kind),
        pg_catalog.format('%s is of the kind %s: a location does not become the in-transit one, nor the in-transit one another',
                          a.code, kind));
    end if;
    update mod_stock.location l set kind = m ->> 'kind' where l.business_id = b and l.account_id = a.id;
    kind := m ->> 'kind';
  end if;
  done := case when m ->> 'back_orders' is null
               then pg_catalog.jsonb_build_object('location', a.code, 'back_orders', a.allow_negative)
               else kernel.set_location_negative(a.code, (m ->> 'back_orders')::boolean) end;
  return done || pg_catalog.jsonb_build_object('kind', kind);
end;
$$;
