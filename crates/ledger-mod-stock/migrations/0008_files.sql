-- The platform's inventory and product files (milestone M8, task 9b; design m8-shop-track.md, section 30).

insert into control.import_kind (business_id, kind, owner)
  select b.id, k, 'stock' from foundation.business b, pg_catalog.unnest(array['stock_levels', 'stock_costs']) k;
create or replace function mod_stock.ship_kinds() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into control.task_kind (business_id, kind, owner) values (new.id, 'no-cost', 'stock'), (new.id, 'reorder', 'stock') on conflict do nothing;
  insert into control.import_kind (business_id, kind, owner) values (new.id, 'stock_levels', 'stock'), (new.id, 'stock_costs', 'stock')
    on conflict do nothing;
  return new;
end;
$$;

-- 0005's: goods that come in without a cost answer no question about one.
create or replace function mod_stock.open(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  way text;
  done jsonb;
  t record;
begin
  -- nothing is opened on its way: no transfer stands behind it, so nothing would ever take it in
  select a.code into way from pg_catalog.jsonb_array_elements(m -> 'lines') l
    join kernel.account a on a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(l ->> 'location')
   where mod_stock.kind_of(b, a.id) = 'in-transit' limit 1;
  if way is not null then
    perform kernel.refuse('stock.open-on-the-way', pg_catalog.jsonb_build_object('location', way),
      pg_catalog.format('%s holds what is on its way from one place to another: open the goods at the place they go to', way));
  end if;
  done := kernel.open_stock(m || pg_catalog.jsonb_build_object('accounts', mod_stock.accounts()));
  -- the tasks that asked for it: each variant's, and the list's once nothing is left on it
  for t in
    select x.id from control.task x
     where x.business_id = b and x.kind = 'no-cost' and x.status = 'open' and not coalesce((m ->> 'cost_later')::boolean, false)
       and (x.subject ->> 'sku' in (select l ->> 'sku' from pg_catalog.jsonb_array_elements(done -> 'lines') l)
            or (x.subject_key = 'all' and not exists (select 1 from mod_stock.uncosted(b) u where u.on_hand > 0)))
     order by x.id
  loop
    perform control.close_task(pg_catalog.jsonb_build_object('task', t.id, 'note', 'given its cost by ' || (done ->> 'document')));
  end loop;
  return done;
end;
$$;

-- The business's places by the words a file may call them: each code and each name, as a header is compared. Two places of one
-- name are none: the file must say the code. And whether the reader sees every one of them: a cost is one for the whole business.
create function mod_stock.places() returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with here as (
    select a.code, a.name, mod_stock.sees_location(a.business_id, a.id) as seen
      from kernel.account a
     where a.business_id = foundation.current_business() and a.kind = 'quantity'
       and not exists (select 1 from foundation.org_unit u where u.business_id = a.business_id and u.id = a.org_unit_id and u.status = 'closed')
       and mod_stock.kind_of(a.business_id, a.id) <> 'in-transit'
  )
  select pg_catalog.jsonb_build_object(
    'codes', coalesce((select pg_catalog.jsonb_object_agg(pg_catalog.upper(h.code), h.code) from here h where h.seen), '{}'::jsonb),
    'names', coalesce((select pg_catalog.jsonb_object_agg(n.word, n.code)
                         from (select pg_catalog.upper(pg_catalog.btrim(h.name)) as word, pg_catalog.min(h.code) as code from here h where h.seen
                                group by 1 having pg_catalog.count(*) = 1) n), '{}'::jsonb),
    'all_seen', coalesce((select pg_catalog.bool_and(h.seen) from here h), true))
$$;
revoke all on function mod_stock.places() from public;
grant execute on function mod_stock.places() to ledger_app;

-- Whether each SKU exists and has a cost, and at which of the places a reader sees it has come in already: stock is opened once at each. What came in and was
-- reversed did not come in. m: {skus: [..]}, answered in order.
create function mod_stock.levels_known(m jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('exists', v.id is not null,
           'has_cost', x.last_receipt_cost_minor is not null or coalesce(x.amount_minor, 0) <> 0, 'at', (select coalesce(pg_catalog.jsonb_agg(a.code order by a.code), '[]'::jsonb)
                    from kernel.balance k join kernel.account a on a.business_id = k.business_id and a.id = k.account_id and a.kind = 'quantity'
                   where k.business_id = v.business_id and k.variant_id = v.id and mod_stock.sees_location(a.business_id, a.id)
                     and exists (select 1 from kernel.entry_line l join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
                                  where l.business_id = k.business_id and l.account_id = k.account_id and l.variant_id = v.id and e.phase = 'posted'
                                    and e.reverses_entry_id is null
                                    and not exists (select 1 from kernel.entry u where u.business_id = e.business_id
                                                                                   and u.reverses_entry_id = e.id)))) order by s.n), '[]'::jsonb)
    from pg_catalog.jsonb_array_elements_text(m -> 'skus') with ordinality s(sku, n)
    left join kernel.item_variant v on v.business_id = foundation.current_business() and pg_catalog.upper(v.sku) = pg_catalog.upper(s.sku)
    left join kernel.valuation x on x.business_id = v.business_id and x.variant_id = v.id
$$;
revoke all on function mod_stock.levels_known(jsonb) from public;
grant execute on function mod_stock.levels_known(jsonb) to ledger_app;

-- What stands of each SKU without a cost, place by place; and whether it exists and has one. m: {skus: [..]}, answered in order.
create function mod_stock.costs_known(m jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'exists', v.id is not null, 'has_cost', x.last_receipt_cost_minor is not null or coalesce(x.amount_minor, 0) <> 0,
           'there', (select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('location', a.code, 'quantity', pg_catalog.trim_scale(k.quantity_posted)::text)
                                       order by a.code), '[]'::jsonb)
                       from kernel.balance k join kernel.account a on a.business_id = k.business_id and a.id = k.account_id and a.kind = 'quantity'
                      where k.business_id = v.business_id and k.variant_id = v.id and k.quantity_posted <> 0
                        and mod_stock.sees_location(a.business_id, a.id))) order by s.n), '[]'::jsonb)
    from pg_catalog.jsonb_array_elements_text(m -> 'skus') with ordinality s(sku, n)
    left join kernel.item_variant v on v.business_id = foundation.current_business() and pg_catalog.upper(v.sku) = pg_catalog.upper(s.sku)
    left join kernel.valuation x on x.business_id = v.business_id and x.variant_id = v.id
$$;
revoke all on function mod_stock.costs_known(jsonb) from public;
grant execute on function mod_stock.costs_known(jsonb) to ledger_app;
