-- A shop with many articles (milestone M8): what the feeds and the receive guard ask, found without reading every article or every line of
-- the shop. The answers are as before.

-- 0009's: whether goods moved before is asked by account and article
create or replace function mod_stock.moved_before(sku text) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select exists (
    select 1
      from kernel.item_variant v
      -- each step begins at what the one before found, whatever the planner has heard of the tables: offset 0 keeps them apart
     cross join lateral (select a.id from kernel.account a where a.business_id = v.business_id and a.kind <> 'money' offset 0) a
     cross join lateral (select l.entry_id from kernel.entry_line l
                          where l.business_id = v.business_id and l.account_id = a.id and l.variant_id = v.id offset 0) l
     cross join lateral (select 1 from kernel.entry e
                          where e.business_id = v.business_id and e.id = l.entry_id and e.phase = 'posted' and e.reverses_entry_id is null
                            and not exists (select 1 from kernel.entry r where r.business_id = e.business_id and r.reverses_entry_id = e.id)
                            -- the rule asks when the command has run and its event isn't written yet: what it posted itself is not before it
                            and exists (select 1 from kernel.event w where w.business_id = e.business_id and w.id = e.event_id)
                          offset 0) e
     where v.business_id = foundation.current_business() and pg_catalog.upper(v.sku) = pg_catalog.upper($1))
$$;

-- 0005's
create or replace function mod_stock.uncosted(b uuid) returns table (variant_id uuid, sku text, on_hand numeric)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  -- what is there and what it is worth, laid together by one grouping: joined, the planner took the articles without a cost for one row
  -- and read all that is there again for each of them (6,000 of 20,000 articles: nine seconds, after every sale)
  select v.id, v.sku, t.q
    from (select x.variant_id, pg_catalog.sum(x.q) as q, pg_catalog.bool_or(x.valued) as valued, pg_catalog.bool_or(x.costed) as costed
            from (select k.variant_id, k.quantity_posted as q, false as valued, false as costed
                    from kernel.balance k join kernel.account a on a.business_id = k.business_id and a.id = k.account_id
                   where k.business_id = b and a.kind = 'quantity' and k.variant_id is not null
                  union all
                  select w.variant_id, 0, true, w.amount_minor <> 0 or w.last_receipt_cost_minor is not null
                    from kernel.valuation w where w.business_id = b) x
           group by x.variant_id
          having not pg_catalog.bool_or(x.costed) and (pg_catalog.sum(x.q) <> 0 or pg_catalog.bool_or(x.valued))) t
    join kernel.item_variant v on v.business_id = b and v.id = t.variant_id
    join kernel.item i on i.business_id = b and i.id = v.item_id
   where (i.kind = 'good' or t.valued)
     and exists (select 1 from kernel.account a where a.business_id = b and a.valued_by_variant)
$$;

-- After a sale only its own articles are in question. Each is looked at by itself, by the rule of the list above, which isn't made then. Whoever
-- changes one of the two rules changes the other: a test compares them
create or replace function mod_stock.uncosted_of(b uuid, variant uuid) returns table (variant_id uuid, sku text, on_hand numeric)
language sql
stable
security definer
rows 1
set search_path = pg_catalog, pg_temp
as $$
  select v.id, v.sku, t.q
    from kernel.item_variant v
    join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
    left join kernel.valuation w on w.business_id = v.business_id and w.variant_id = v.id
   cross join lateral (select coalesce(pg_catalog.sum(k.quantity_posted), 0) as q
                         from kernel.account a join kernel.balance k on k.business_id = a.business_id and k.account_id = a.id and k.variant_id = v.id
                        where a.business_id = v.business_id and a.kind = 'quantity') t
   where v.business_id = b and v.id = variant
     and coalesce(w.amount_minor, 0) = 0 and w.last_receipt_cost_minor is null
     and (t.q <> 0 or w.variant_id is not null) and (i.kind = 'good' or w.variant_id is not null)
     and exists (select 1 from kernel.account a where a.business_id = b and a.valued_by_variant)
$$;
revoke all on function mod_stock.uncosted_of(uuid, uuid) from public;

create or replace function mod_stock.uncosted_seen(event_seq bigint) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with b as (select foundation.current_business() as id), found as (
    select u.variant_id, u.sku from b cross join lateral mod_stock.uncosted(b.id) u where event_seq is null
    union all
    select u.variant_id, u.sku
      from (select distinct b.id, l.values_variant_id as variant_id
              from b join kernel.event e on e.business_id = b.id and e.seq = event_seq
              join kernel.entry n on n.business_id = e.business_id and n.event_id = e.id
              join kernel.entry_line l on l.business_id = n.business_id and l.entry_id = n.id
             where l.values_variant_id is not null) x
     cross join lateral mod_stock.uncosted_of(x.id, x.variant_id) u
  ), seen as (
    select u.variant_id, u.sku, kernel.sold_at_no_cost(u.variant_id, false) as sold,
           coalesce((select pg_catalog.sum(k.quantity_posted) from kernel.balance k
                       join kernel.account a on a.business_id = k.business_id and a.id = k.account_id and a.kind = 'quantity'
                      where k.business_id = b.id and k.variant_id = u.variant_id
                        and mod_stock.sees_location(b.id, k.account_id)), 0) as on_hand
      from b cross join found u)
  select pg_catalog.jsonb_build_object(
    'rows', coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', s.sku, 'on_hand', s.on_hand::text,
                        'sold_at_no_cost', s.sold::text,
                        'task', (select t.id from control.task t, b where t.business_id = b.id and t.kind = 'no-cost'
                                    and t.status = 'open' and t.subject_key = s.variant_id::text)) order by s.sku)
                        from seen s where s.on_hand <> 0 or s.sold > 0), '[]'),
    'listed', exists (select 1 from control.task t, b where t.business_id = b.id and t.kind = 'no-cost' and t.status = 'open'
                         and t.subject_key = 'all'))
$$;

-- a receipt asks what it settled by its own event: once, before, so that its entries are found by it (as core migration 0113 does for the kernel's)
do $$
declare
  said text := pg_catalog.pg_get_functiondef('mod_stock.receive(jsonb)'::regprocedure);
  was text := 'e.event_id = kernel.current_event_id()';
begin
  if pg_catalog.length(said) - pg_catalog.length(pg_catalog.replace(said, was, '')) <> pg_catalog.length(was) then
    raise exception 'mod_stock.receive does not say once: %', was;
  end if;
  execute pg_catalog.replace(said, was, 'e.event_id = (select kernel.current_event_id())');
end;
$$;
