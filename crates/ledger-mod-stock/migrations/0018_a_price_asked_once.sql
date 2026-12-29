-- A price that moved is asked about once, also in a business of one (milestone M8).
--
-- What goods cost "until now" is what another person typed or approved. An owner whose business has no other was measured against
-- their very first receipt for ever: beans opened at 8.00 that cost 17.00 for good were asked about at every delivery. The yes of
-- an owner to their own agent counts now, where the gate wrote that nobody else may decide; elsewhere it refuses such a yes.

-- 0012's, with that yes.
create or replace function mod_stock.cost_until_now(sku text, person uuid) returns numeric
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with b as (select foundation.current_business() as id), came as materialized (
    select distinct e.event_id as id
      from b
      join kernel.item_variant v on v.business_id = b.id and pg_catalog.upper(v.sku) = pg_catalog.upper($1)
      join kernel.entry_line l on l.business_id = b.id and l.values_variant_id = v.id and l.values_quantity > 0
      -- each looked up by its key, whatever the planner has heard of the tables: offset 0 keeps them apart
      cross join lateral (
        select x.event_id from kernel.entry x
         where x.business_id = b.id and x.id = l.entry_id and x.reverses_entry_id is null
           and not exists (select 1 from kernel.entry r where r.business_id = b.id and r.reverses_entry_id = x.id)
        offset 0
      ) e
  ), receipts as (
    select w.seq, c.cost,
           coalesce(w.on_behalf_of, w.actor_id) <> $2 or coalesce((w.approved_by <> $2 or w.nobody_else) and w.about_cost, false) as another
      from came
      cross join b
      cross join lateral (
        select x.seq, x.on_behalf_of, x.actor_id, x.approved_by, x.inputs,
               -- who asked and who said yes are one person, as nobody else in the business may: the gate writes it, never who asks
               x.result -> 'nobody_else' = 'true'::jsonb as nobody_else,
               -- a yes to the day, or to what an agent may only propose, is no yes to the cost
               exists (select 1 from control.pending_command p
                         join control.rule r on r.business_id = p.business_id and r.code = any (p.rules)
                        where p.business_id = b.id and p.number = x.result ->> 'request'
                          and r.condition::text ~ '(cost_moved|first_cost)') as about_cost
          from kernel.event x
         where x.business_id = b.id and x.id = came.id and x.command in ('stock.receive', 'stock.open')
        offset 0
      ) w
      -- as it was typed: a value is rounded to the cent, and half a gram at 0.02 is worth 0.01
      cross join lateral (
        select pg_catalog.sum((l ->> 'quantity')::numeric * (l ->> 'unit_cost')::numeric)
               / pg_catalog.sum((l ->> 'quantity')::numeric) as cost
          from pg_catalog.jsonb_array_elements(w.inputs -> 'lines') l
         where pg_catalog.upper(l ->> 'sku') = pg_catalog.upper($1)
      ) c
     where c.cost > 0
  )
  select r.cost from receipts r
   order by r.another desc, case when r.another then -r.seq else r.seq end
   limit 1
$$;
