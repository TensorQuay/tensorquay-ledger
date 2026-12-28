-- What a delivery settles stands on the day the goods were sold, where that is later than its own (milestone M8; core migration 0103):
-- the answer names the day, or the days. 0012's, with that.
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
  settled_on text;
  short numeric;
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
  select (came at time zone x.time_zone)::date < (pg_catalog.now() at time zone x.time_zone)::date into earlier
    from foundation.business x where x.id = b;
  -- what the kernel wrote to the cost of goods beside the delivery itself, for units that went out below zero, on which days, and how many
  -- those are
  select pg_catalog.sum(l.amount_minor),
         case when pg_catalog.count(distinct (e.effective_at at time zone x.time_zone)::date) > 1
              then pg_catalog.format('%s days from %s to %s', pg_catalog.count(distinct (e.effective_at at time zone x.time_zone)::date),
                                     pg_catalog.min((e.effective_at at time zone x.time_zone)::date),
                                     pg_catalog.max((e.effective_at at time zone x.time_zone)::date))
              else pg_catalog.min((e.effective_at at time zone x.time_zone)::date)::text end
    into settled, settled_on
    from kernel.entry e
    join foundation.business x on x.id = e.business_id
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
      pg_catalog.format(case when short = 1 then '%s was sold before this delivery was entered, at the cost known then: the difference stands on %s'
                             else '%s were sold before this delivery was entered, at the cost known then: the difference stands on %s' end,
                        pg_catalog.trim_scale(short)::text, settled_on));
  end if;
  return done;
end;
$$;
