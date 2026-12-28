-- What lies on the shelf (milestone M8): the read stock.list, for whoever works in a shop and for their agent. A clerk could read no
-- more than what runs short (stock.low), so "have you a 38?" had no answer.
--
-- - On hand; promised, what a hold keeps; free, the one less the other; coming, what is on its way there. No cost and no value.
-- - An article that is named (its item, one of its variants, or what is printed as its barcode) answers at every place in reach, where
--   there is none too. Without a name: what lies at the places, page by page.
-- - `elsewhere`: the other shops, in words alone, for a person who names an article and no place, where the setting
--   stock.other_shops says so. It is all that is ever told of a place out of reach: never a number, never its code.
-- - `silent`: that setting is off, there are other places, and none of what was asked for is free here. The read makes a hint of it for
--   who may set it, and tells nobody else.
-- Security definer, so each place is asked for its reach here (foundation.sees_unit).

create function mod_stock.shelf(asked jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  wanted uuid[];
  place kernel.account;
  most integer := (asked ->> 'limit')::integer;
  after_place text := asked ->> 'after_place';
  after_sku text := asked ->> 'after_sku';
  shelf jsonb;
  answer jsonb;
  told boolean := coalesce(mod_stock.setting('stock.other_shops'), 'false') = 'true';
begin
  if asked ->> 'item' is not null and asked ->> 'sku' is not null then
    perform kernel.invalid('an item has all its variants, a sku is one: give one of them');
  end if;
  if asked ->> 'item' is not null then
    select pg_catalog.array_agg(v.id) into wanted from kernel.item i
      join kernel.item_variant v on v.business_id = i.business_id and v.item_id = i.id
     where i.business_id = b and pg_catalog.upper(i.code) = pg_catalog.upper(asked ->> 'item');
    if wanted is null then
      perform kernel.invalid(pg_catalog.format('the item %s does not exist', asked ->> 'item'));
    end if;
  elsif asked ->> 'sku' is not null then
    -- the number first: a barcode may read like another article's
    select array[v.id] into wanted from kernel.item_variant v
     where v.business_id = b and (pg_catalog.upper(v.sku) = pg_catalog.upper(asked ->> 'sku') or v.barcode = asked ->> 'sku')
     order by pg_catalog.upper(v.sku) = pg_catalog.upper(asked ->> 'sku') desc limit 1;
    if wanted is null then
      perform kernel.invalid(pg_catalog.format('the sku %s does not exist', asked ->> 'sku'));
    end if;
  end if;
  -- a service lies on no shelf, here or elsewhere: goods, or whatever was sold or received as goods are
  if wanted is not null then
    select pg_catalog.array_agg(v.id) into wanted from kernel.item_variant v
      join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
     where v.business_id = b and v.id = any (wanted)
       and (i.kind = 'good' or exists (select 1 from kernel.valuation w where w.business_id = b and w.variant_id = v.id));
    if wanted is null then
      return '{"rows": []}'::jsonb;
    end if;
  end if;
  if asked ->> 'location' is not null then
    select a.* into place from kernel.account a
     where a.business_id = b and a.kind = 'quantity' and pg_catalog.upper(a.code) = pg_catalog.upper(asked ->> 'location')
       and foundation.sees_unit(a.org_unit_id);
    if not found then
      perform kernel.invalid(pg_catalog.format('the location %s does not exist', asked ->> 'location'));
    end if;
    if mod_stock.kind_of(b, place.id) = 'in-transit' then
      perform kernel.invalid(pg_catalog.format('%s holds what is on its way: ask for the place it goes to', place.code));
    end if;
  end if;

  with places as (
    select a.id, a.code, a.name from kernel.account a
      join foundation.org_unit u on u.business_id = a.business_id and u.id = a.org_unit_id and u.status = 'open'
     where a.business_id = b and a.kind = 'quantity' and foundation.sees_unit(a.org_unit_id)
       and mod_stock.kind_of(b, a.id) <> 'in-transit' and (place.id is null or a.id = place.id)
  ), held as (
    select k.account_id, k.variant_id, pg_catalog.sum(k.quantity_posted) as on_hand, pg_catalog.sum(k.quantity_pending_out) as promised
      from kernel.balance k
     where k.business_id = b and k.variant_id is not null and k.account_id in (select p.id from places p)
       and (wanted is null or k.variant_id = any (wanted))
     group by k.account_id, k.variant_id
  ), coming as (
    select t.to_account_id as account_id, l.variant_id, pg_catalog.sum(l.sent - l.arrived - l.lost) as units
      from mod_stock.transfer t
      join kernel.document d on d.business_id = t.business_id and d.id = t.document_id and d.status = 'in_transit'
      join mod_stock.transfer_line l on l.business_id = t.business_id and l.document_id = t.document_id
     where t.business_id = b and t.to_account_id in (select p.id from places p) and (wanted is null or l.variant_id = any (wanted))
     group by t.to_account_id, l.variant_id
  ), pairs as (
    select h.account_id, h.variant_id from held h where h.on_hand <> 0 or h.promised <> 0
    union
    select c.account_id, c.variant_id from coming c where c.units <> 0
    union
    -- named, an open one answers with none as well
    select p.id, v.id from places p join kernel.item_variant v on v.business_id = b and v.id = any (wanted) and v.status = 'open'
  ), rows as (
    select p.code as place, p.name as place_name, v.sku, i.code as item, n.name, v.attributes,
           coalesce(h.on_hand, 0)::numeric(28, 4) as on_hand, coalesce(h.promised, 0)::numeric(28, 4) as promised,
           coalesce(c.units, 0)::numeric(28, 4) as coming
      from pairs x
      join places p on p.id = x.account_id
      join kernel.item_variant v on v.business_id = b and v.id = x.variant_id
      -- goods, as above: leave days stand on quantity accounts too
      join kernel.item i on i.business_id = b and i.id = v.item_id
                        and (i.kind = 'good' or exists (select 1 from kernel.valuation w where w.business_id = b and w.variant_id = v.id))
      left join kernel.item_version n on n.business_id = b and n.item_id = i.id and n.superseded_by_event_id is null
      left join held h on h.account_id = x.account_id and h.variant_id = x.variant_id
      left join coming c on c.account_id = x.account_id and c.variant_id = x.variant_id
     where after_place is null or (p.code collate "C", v.sku collate "C") > (after_place, after_sku)
     order by p.code collate "C", v.sku collate "C"
     limit most + 1
  )
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
           'location', r.place, 'location_name', r.place_name, 'sku', r.sku, 'item', r.item, 'name', r.name,
           'attributes', nullif(r.attributes, '{}'::jsonb), 'on_hand', r.on_hand::text, 'promised', r.promised::text,
           'free', (r.on_hand - r.promised)::text, 'coming', r.coming::text))
           order by r.place collate "C", r.sku collate "C"), '[]'::jsonb) into shelf
    from rows r;
  answer := pg_catalog.jsonb_build_object('rows', shelf);

  if wanted is null then
    return answer;
  end if;
  if told and place.id is null
     and exists (select 1 from foundation.actor x where x.business_id = b and x.kind = 'person'
                    and x.id::text = coalesce(pg_catalog.current_setting('ledger.actor_id', true), '')) then
    select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('shop', o.name, 'sku', o.sku,
             'has', case when o.free <= 0 then 'none' when o.free = 1 then 'last one' else 'has it' end)
             order by o.name, o.code, o.sku collate "C") into shelf
      -- one line for a shop, its stockroom with it
      from (select u.code, u.name, v.sku,
                   coalesce(pg_catalog.sum((select pg_catalog.sum(k.quantity_posted - k.quantity_pending_out) from kernel.balance k
                                             where k.business_id = b and k.account_id = a.id and k.variant_id = v.id)), 0) as free
              from kernel.account a
              join foundation.org_unit u on u.business_id = a.business_id and u.id = a.org_unit_id and u.status = 'open'
              join kernel.item_variant v on v.business_id = b and v.id = any (wanted) and v.status = 'open'
             where a.business_id = b and a.kind = 'quantity' and not foundation.sees_unit(a.org_unit_id)
               and mod_stock.kind_of(b, a.id) <> 'in-transit'
             group by u.id, u.code, u.name, v.sku) o;
    if shelf is not null then
      answer := answer || pg_catalog.jsonb_build_object('elsewhere', shelf);
    end if;
  elsif not told
        -- of the whole answer, not of one page of it
        and after_place is null and pg_catalog.jsonb_array_length(answer -> 'rows') <= most
        and not exists (select 1 from pg_catalog.jsonb_array_elements(answer -> 'rows') r where (r ->> 'free')::numeric > 0)
        and exists (select 1 from control.setting_def s where s.business_id = b and s.code = 'stock.other_shops' and s.retired_on is null)
        and (select pg_catalog.count(distinct a.org_unit_id) from kernel.account a
               join foundation.org_unit u on u.business_id = a.business_id and u.id = a.org_unit_id and u.status = 'open'
              where a.business_id = b and a.kind = 'quantity' and mod_stock.kind_of(b, a.id) <> 'in-transit') > 1 then
    answer := answer || '{"silent": true}'::jsonb;
  end if;
  return answer;
end;
$$;
revoke all on function mod_stock.shelf(jsonb) from public;
grant execute on function mod_stock.shelf(jsonb) to ledger_app;
