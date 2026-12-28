-- Goods that came, or were lost, on an earlier day (milestone M8; core migration 0102 keeps the day): stock.receive and stock.adjust take
-- `effective_at`.
--
-- What was sold since that day keeps the cost it was sold at. A delivery of an earlier day says how many those are, and what they cost for
-- who may read it. And where some were sold before any delivery of them was entered, at the last cost or at none, the difference is settled
-- by this delivery and stands on its day, not on the day they were sold: a figure somebody may have looked at changes, so it is said.

create or replace function mod_stock.receive(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  done jsonb;
  came timestamptz;
  since jsonb;
  settled bigint;
  short numeric;
  day date;
  earlier boolean;
  said text;
begin
  done := kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'receipt', 'accounts', mod_stock.accounts(),
    'location', m ->> 'location', 'supplier', m ->> 'supplier', 'delivery_ref', m ->> 'delivery_ref', 'again', m ->> 'again',
    'effective_at', m ->> 'effective_at', 'lines', m -> 'lines')) - 'document_id';
  if m ->> 'effective_at' is null then
    return done;
  end if;
  came := (m ->> 'effective_at')::timestamptz;
  select (came at time zone x.time_zone)::date, (came at time zone x.time_zone)::date < (pg_catalog.now() at time zone x.time_zone)::date
    into day, earlier from foundation.business x where x.id = b;
  -- what the kernel wrote to the cost of goods beside the delivery itself, for units that went out below zero, and how many those are
  select pg_catalog.sum(l.amount_minor) into settled
    from kernel.entry e
    join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
   where e.business_id = b and e.event_id = kernel.current_event_id() and e.kind = 'money'
     and l.account_id in (select a.cost_account_id from kernel.account a where a.business_id = b and a.valued_by_variant);
  select pg_catalog.sum(least(x.units, greatest(-k.on_hand_before, 0))) into short
    from (select pg_catalog.upper(l ->> 'sku') as sku, pg_catalog.sum((l ->> 'quantity')::numeric) as units
            from pg_catalog.jsonb_array_elements(m -> 'lines') l group by 1) x
    join pg_temp.valuation_book k on pg_catalog.upper(k.sku) = x.sku;
  -- sold less what came back to the shelf, in the shops the reader sees; a paper that no longer stands sold nothing
  with ours as (
    select v.id, v.sku from kernel.item_variant v
     where v.business_id = b and pg_catalog.upper(v.sku) in (select pg_catalog.upper(l ->> 'sku') from pg_catalog.jsonb_array_elements(m -> 'lines') l)
  ), sold as (
    select o.sku,
           pg_catalog.sum(case when d.doc_type = 'refund' then -l.quantity else l.quantity end) as units,
           pg_catalog.sum(case when d.doc_type = 'refund' then -l.cost_minor else coalesce(l.cost_minor, 0) end) as cost
      from kernel.document d
      join kernel.document_line l on l.business_id = d.business_id and l.document_id = d.id
      join ours o on o.id = l.variant_id
     where d.business_id = b and d.effective_at > came and d.doc_type in ('sale', 'invoice', 'refund')
       and d.status not in ('voided', 'reversed') and foundation.sees_unit(d.org_unit_id)
       -- what was given back and not put back on the shelf has no cost here; and what was sold before that day was not sold since
       and (d.doc_type <> 'refund' or l.cost_minor is not null and exists (
             select 1 from kernel.document_link k join kernel.document o on o.business_id = k.business_id and o.id = k.to_document_id
              where k.business_id = b and k.from_document_id = d.id and k.kind = 'refund_of' and o.effective_at > came))
     group by o.sku
  )
  select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', s.sku, 'quantity', pg_catalog.trim_scale(s.units)::text,
                                                            'cost_minor', s.cost) order by s.sku collate "C"),
         pg_catalog.string_agg(pg_catalog.trim_scale(s.units)::text || ' of ' || s.sku, ', ' order by s.sku collate "C")
    into since, said from sold s where s.units > 0;
  if since is not null then
    done := done || pg_catalog.jsonb_build_object('sold_since', since,
      'note', pg_catalog.format('sold since then: %s. They keep the cost they were sold at%s', said,
        case when coalesce(settled, 0) <> 0 then ', but for those settled now' else '' end));
  end if;
  if earlier and coalesce(settled, 0) <> 0 then
    done := done || pg_catalog.jsonb_build_object('settled_minor', settled, 'settled',
      pg_catalog.format(case when short = 1 then '%s was sold before this delivery was entered, at the cost known then: the difference stands on %s, not on the day it was sold'
                             else '%s were sold before this delivery was entered, at the cost known then: the difference stands on %s, not on the day they were sold' end,
                        pg_catalog.trim_scale(short)::text, day));
  end if;
  return done;
end;
$$;

-- 0009's. An approval moves the point a cost is measured against only where a rule about the cost was among those that held it: until now
-- a receipt was approved for its cost or not at all, and an earlier day is another question.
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
           coalesce(w.on_behalf_of, w.actor_id) <> $2 or coalesce(w.approved_by <> $2 and w.about_cost, false) as another
      from came
      cross join b
      cross join lateral (
        select x.seq, x.on_behalf_of, x.actor_id, x.approved_by, x.inputs,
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

-- 0002's, with the day.
create or replace function mod_stock.adjust(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  reason text := m ->> 'reason';
begin
  if coalesce(reason, '') not in ('damaged', 'lost', 'found') then
    perform kernel.invalid('an adjustment''s reason is damaged, lost or found');
  end if;
  if m ->> 'of' is not null then
    if reason <> 'lost' then
      perform kernel.invalid('a transfer''s units are lost in transit: reason lost');
    end if;
    return mod_stock.transfer_loss(m);
  end if;
  return kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'adjustment', 'reason', reason,
    'location', m ->> 'location', 'accounts', mod_stock.accounts(), 'effective_at', m ->> 'effective_at',
    'lines', (select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', l ->> 'sku',
                'quantity', (case when reason = 'found' then 1 else -1 end * (l ->> 'quantity')::numeric)::text))
                from pg_catalog.jsonb_array_elements(m -> 'lines') l))) - 'document_id';
end;
$$;

-- 0002's, with the day: not before the transfer was sent, which the kernel asks.
create or replace function mod_stock.transfer_loss(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  d kernel.document;
  t mod_stock.transfer;
  lines jsonb;
  done jsonb;
  transit kernel.account;
begin
  d := mod_stock.document_named('stock_move', m ->> 'of');
  -- step 0: the transfer's row, before any kernel lock
  select * into t from mod_stock.transfer x where x.business_id = b and x.document_id = d.id for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('%s is a move, not a transfer through transit', d.number));
  end if;
  transit := mod_stock.transit();
  if m ->> 'location' is not null and pg_catalog.upper(m ->> 'location') <> pg_catalog.upper(transit.code) then
    perform kernel.invalid(pg_catalog.format('a loss of transfer %s is at the transit location, %s', d.number, transit.code));
  end if;
  perform kernel.stock_status_is((select x from kernel.document x where x.business_id = b and x.id = d.id), 'in_transit');
  lines := mod_stock.transfer_take(d.id, m -> 'lines', 'be lost');
  done := kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'adjustment', 'reason', 'lost', 'location', transit.code,
    'accounts', mod_stock.accounts(), 'effective_at', m ->> 'effective_at', 'of', d.number, 'close_of', mod_stock.transfer_done(d.id, lines),
    'lines', (select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', l ->> 'sku',
                                                                        'quantity', (-(l ->> 'quantity')::numeric)::text))
                from pg_catalog.jsonb_array_elements(lines) l)));
  update mod_stock.transfer_line x set lost = x.lost + l.q
    from (select v.id, pg_catalog.sum((j ->> 'quantity')::numeric) as q from pg_catalog.jsonb_array_elements(lines) j
            join kernel.item_variant v on v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(j ->> 'sku')
           group by v.id) l
   where x.business_id = b and x.document_id = d.id and x.variant_id = l.id;
  return (done - 'document_id') || pg_catalog.jsonb_build_object('transfer', d.number);
end;
$$;
