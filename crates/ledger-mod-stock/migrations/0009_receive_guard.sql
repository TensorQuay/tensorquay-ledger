-- How far a receipt's costs are from what the goods cost until now, for the rules (milestone M8, the receive guard; stock pack 1.3).
-- Asked by the gate after the command has run and before anything of it is recorded, so the receipt itself is not among those read.
--
-- "Until now" stands still for who receives: it is the cost typed on the last receipt that another person made, or that another
-- person approved. Not the average after it, which holds the asker's own cheap goods too. An agent's receipts are its person's.
-- Where nobody else ever received the goods, it is the cost on the asker's own first receipt. A receipt undone was none.

create function mod_stock.cost_until_now(sku text, person uuid) returns numeric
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
           coalesce(w.on_behalf_of, w.actor_id) <> $2 or coalesce(w.approved_by <> $2, false) as another
      from came
      cross join b
      cross join lateral (
        select x.seq, x.on_behalf_of, x.actor_id, x.approved_by, x.inputs from kernel.event x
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
revoke all on function mod_stock.cost_until_now(text, uuid) from public;

-- Whether goods moved before this command: anything posted of them that was not undone, a count and a sale at no cost too.
create function mod_stock.moved_before(sku text) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select exists (
    select 1
      from kernel.item_variant v
      join kernel.entry_line l on l.business_id = v.business_id and l.variant_id = v.id
      join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id and e.phase = 'posted' and e.reverses_entry_id is null
      join kernel.event w on w.business_id = e.business_id and w.id = e.event_id
     where v.business_id = foundation.current_business() and pg_catalog.upper(v.sku) = pg_catalog.upper($1)
       and not exists (select 1 from kernel.entry r where r.business_id = e.business_id and r.reverses_entry_id = e.id))
$$;
revoke all on function mod_stock.moved_before(text) from public;

-- `first_cost`: how many of its goods moved before and never had a cost; goods new to the ledger are none.
-- `cost_moved`: how many times over or under it the farthest line came in, 1 at the least; 0 where no line's goods had a cost.
-- Rounded up, so that what is beyond a bound stays beyond it.
create function mod_stock.known(inputs jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  person uuid;
  moved numeric;
  first bigint;
begin
  select coalesce(a.principal_id, a.id) into person from foundation.actor a
   where a.business_id = foundation.current_business()
     and a.id::text = pg_catalog.current_setting('ledger.actor_id', true);
  if person is null then
    perform kernel.invalid('who receives can''t be told, so neither can what the goods cost until now');
  end if;
  select pg_catalog.max(greatest(x.cost / x.until_now, x.until_now / x.cost)),
         pg_catalog.count(distinct x.sku) filter (where x.until_now is null and mod_stock.moved_before(x.sku))
    into moved, first
    from (select pg_catalog.upper(l ->> 'sku') as sku, (l ->> 'unit_cost')::numeric as cost,
                 mod_stock.cost_until_now(l ->> 'sku', person) as until_now
            from pg_catalog.jsonb_array_elements(inputs -> 'lines') l) x;
  return pg_catalog.jsonb_build_object(
    'cost_moved', pg_catalog.trim_scale(pg_catalog.ceil(coalesce(moved, 0) * 10000) / 10000)::text,
    'first_cost', first::text);
end;
$$;
revoke all on function mod_stock.known(jsonb) from public;
grant execute on function mod_stock.known(jsonb) to ledger_app;
