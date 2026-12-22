-- `stock.open` (milestone M8; 27.2, point 6): the kernel's open_stock with the module's accounts; and where it lands, which
-- is every location its lines name.

create function mod_stock.open(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  done jsonb := kernel.open_stock(m || pg_catalog.jsonb_build_object('accounts', mod_stock.accounts()));
  t record;
begin
  -- the tasks that asked for it: each variant's, and the list's once nothing is left on it
  for t in
    select x.id from control.task x
     where x.business_id = b and x.kind = 'no-cost' and x.status = 'open'
       and (x.subject ->> 'sku' in (select l ->> 'sku' from pg_catalog.jsonb_array_elements(done -> 'lines') l)
            or (x.subject_key = 'all' and not exists (select 1 from mod_stock.uncosted(b) u where u.on_hand > 0)))
     order by x.id
  loop
    perform control.close_task(pg_catalog.jsonb_build_object('task', t.id, 'note', 'given its cost by ' || (done ->> 'document')));
  end loop;
  return done;
end;
$$;
revoke all on function mod_stock.open(jsonb) from public;
grant execute on function mod_stock.open(jsonb) to ledger_app;

create function mod_stock.lines_land(m jsonb) returns text[]
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.array_agg(distinct a.org_unit_id::text), '{}')
    from pg_catalog.jsonb_array_elements(coalesce(m -> 'lines', '[]'::jsonb)) l
    join kernel.account a on a.business_id = foundation.current_business()
                         and pg_catalog.upper(a.code) = pg_catalog.upper(l ->> 'location')
   where a.org_unit_id is not null
$$;
revoke all on function mod_stock.lines_land(jsonb) from public;
grant execute on function mod_stock.lines_land(jsonb) to ledger_app;

-- Goods that stand, or were sold, without a cost: every variant that never had one, with what is on hand at the locations and
-- what was sold at nothing. A quantity account with no location row is a shop, as in 0002; leave days and the like are no goods.
create function mod_stock.uncosted(b uuid) returns table (variant_id uuid, sku text, on_hand numeric)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select v.id, v.sku, coalesce(h.q, 0)
    from kernel.item_variant v
    left join kernel.valuation x on x.business_id = v.business_id and x.variant_id = v.id
    left join (select k.variant_id, pg_catalog.sum(k.quantity_posted) as q
                 from kernel.balance k join kernel.account a on a.business_id = k.business_id and a.id = k.account_id
                where k.business_id = b and a.kind = 'quantity' group by k.variant_id) h on h.variant_id = v.id
    join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
   where v.business_id = b and coalesce(x.amount_minor, 0) = 0 and x.last_receipt_cost_minor is null
     -- goods, or whatever else was sold as goods are
     and (i.kind = 'good' or x.variant_id is not null)
     and exists (select 1 from kernel.account a where a.business_id = b and a.valued_by_variant)
     and (coalesce(h.q, 0) <> 0 or x.variant_id is not null)
$$;
revoke all on function mod_stock.uncosted(uuid) from public;

-- The read stock.uncosted: what the reader sees of them; `event_seq` narrows it to what one event sold (the job's).
create function mod_stock.uncosted_seen(event_seq bigint) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with b as (select foundation.current_business() as id), seen as (
    select u.variant_id, u.sku, kernel.sold_at_no_cost(u.variant_id, false) as sold,
           coalesce((select pg_catalog.sum(k.quantity_posted) from kernel.balance k
                       join kernel.account a on a.business_id = k.business_id and a.id = k.account_id and a.kind = 'quantity'
                      where k.business_id = b.id and k.variant_id = u.variant_id
                        and mod_stock.sees_location(b.id, k.account_id)), 0) as on_hand
      from b cross join lateral mod_stock.uncosted(b.id) u
     where event_seq is null or exists (
             select 1 from kernel.event e join kernel.entry n on n.business_id = e.business_id and n.event_id = e.id
               join kernel.entry_line l on l.business_id = n.business_id and l.entry_id = n.id
              where e.business_id = b.id and e.seq = event_seq and l.values_variant_id = u.variant_id))
  select pg_catalog.jsonb_build_object(
    'rows', coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', s.sku, 'on_hand', s.on_hand::text,
                        'sold_at_no_cost', s.sold::text,
                        'task', (select t.id from control.task t, b where t.business_id = b.id and t.kind = 'no-cost'
                                    and t.status = 'open' and t.subject_key = s.variant_id::text)) order by s.sku)
                        from seen s where s.on_hand <> 0 or s.sold > 0), '[]'),
    'listed', exists (select 1 from control.task t, b where t.business_id = b.id and t.kind = 'no-cost' and t.status = 'open'
                         and t.subject_key = 'all'))
$$;
revoke all on function mod_stock.uncosted_seen(bigint) from public;
grant execute on function mod_stock.uncosted_seen(bigint) to ledger_app;

-- The job's command: the task of a variant sold at no cost, or, with no SKU, the one task that lists what stands without.
create function mod_stock.flag_uncosted(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  u record;
  many bigint;
  named text;
begin
  if m ->> 'sku' is not null then
    select x.* into u from mod_stock.uncosted(b) x where pg_catalog.upper(x.sku) = pg_catalog.upper(m ->> 'sku');
    if not found then
      perform kernel.invalid(pg_catalog.format('%s is not without a cost', m ->> 'sku'));
    end if;
    return control.open_task('no-cost', pg_catalog.jsonb_build_object('sku', u.sku), u.variant_id::text,
      pg_catalog.format('%s was sold at no cost, %s so far: the profit says too much. Give it its cost: tql stock open', u.sku,
                        pg_catalog.trim_scale(kernel.sold_at_no_cost(u.variant_id, true))));
  end if;
  select pg_catalog.count(*), pg_catalog.string_agg(x.sku, ', ' order by x.sku) filter (where x.n <= 10) into many, named
    from (select y.sku, pg_catalog.row_number() over (order by y.sku) as n from mod_stock.uncosted(b) y where y.on_hand > 0) x;
  if many = 0 then
    perform kernel.invalid('nothing is on hand without a cost');
  end if;
  return control.open_task('no-cost', pg_catalog.jsonb_build_object('variants', many), 'all',
    pg_catalog.format('On hand without a cost: %s%s. Give them theirs before you sell them, tql stock open: a sale books none', named,
                      case when many > 10 then pg_catalog.format(' and %s more (tql stock uncosted)', many - 10) else '' end));
end;
$$;
revoke all on function mod_stock.flag_uncosted(jsonb) from public;
grant execute on function mod_stock.flag_uncosted(jsonb) to ledger_app;

-- The new kind of task, for the businesses there are and, by 0001's trigger, those to come.
insert into control.task_kind (business_id, kind, owner) select b.id, 'no-cost', 'stock' from foundation.business b;
create or replace function mod_stock.ship_kinds() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into control.task_kind (business_id, kind, owner) values (new.id, 'no-cost', 'stock'), (new.id, 'reorder', 'stock') on conflict do nothing;
  return new;
end;
$$;

-- 0002's, with the new job and what it may do; and for the businesses that are there
create or replace function mod_stock.ship_jobs(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.job_kind (business_id, kind, owner)
  values (b, 'stock.low', 'stock'), (b, 'stock.no-cost', 'stock'), (b, 'stock.reorder-night', 'stock') on conflict do nothing;
$$;
create or replace function mod_stock.grant_job(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.permission (business_id, role_code, resource, scope_kind)
  values (b, 'job', 'command:reorder.flag', 'all'), (b, 'job', 'command:uncosted.flag', 'all'),
         (b, 'job', 'command:task.close', 'all'), (b, 'job', 'read:event.list', 'all'), (b, 'job', 'read:stock.low', 'all'),
         (b, 'job', 'read:stock.uncosted', 'all')
  on conflict do nothing;
$$;
select mod_stock.grant_job(r.business_id) from control.role r where r.code = 'job';
select mod_stock.ship_jobs(f.id) from foundation.business f;
