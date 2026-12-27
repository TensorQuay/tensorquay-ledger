-- What a GST return is made of, of one quarter, costs what that quarter's papers cost: 0095's bound for the tax lines' view too.

-- 0089's, with `at`.
create or replace view reporting.tax_line with (security_barrier) as
  with unit_codes as materialized (
    select o.business_id, o.id,
           array(select up.code from foundation.org_unit up
                  where up.business_id = o.business_id and o.path like up.path || '%'
                  order by length(up.path)) as codes
      from foundation.org_unit o)
  select d.business_id,
         d.id as document_id,
         l.line_no,
         (e.effective_at at time zone b.time_zone)::date as day,
         -- the day of the paper itself, also where the row undoes it
         (first.effective_at at time zone b.time_zone)::date as document_day,
         case when e.reverses_entry_id is null then 'no' else 'yes' end as undone,
         d.number as document,
         d.doc_type as doc_type,
         -- each kind of paper by its name: a new one has no side until somebody gives it one, and stands in no box by accident
         case when d.doc_type in ('sale', 'invoice', 'refund') then 'sale'
              when d.doc_type in ('payout', 'stock_receipt') then 'purchase' end as tax_side,
         l.tax_code,
         -- of what is bought: whether its tax is claimed
         case when d.doc_type in ('sale', 'invoice', 'refund') then null when t.claimable then 'yes' else 'no' end as claimable,
         p.code as party,
         v.sku as item,
         i.code as item_code,
         u.codes as units,
         l.dims,
         d.currency,
         turned.sign * (l.total_minor - coalesce(l.tax_minor, 0)) as value_minor,
         turned.sign * coalesce(l.tax_minor, 0) as tax_minor,
         turned.sign * l.total_minor as gross_minor,
         d.party_id,
         v.item_id,
         l.variant_id,
         e.effective_at as at
    from kernel.entry e
    join kernel.entry first on first.business_id = e.business_id and first.id = coalesce(e.reverses_entry_id, e.id)
    join kernel.document d on d.business_id = first.business_id and d.id = first.document_id
    join kernel.document_line l on l.business_id = d.business_id and l.document_id = d.id and l.tax_code is not null
    join foundation.business b on b.id = e.business_id
    join unit_codes u on u.business_id = e.business_id and u.id = e.org_unit_id
    cross join lateral (select case when d.doc_type = 'refund' then -1 else 1 end
                               * case when e.reverses_entry_id is null then 1 else -1 end as sign) turned
    left join kernel.tax_code t on t.business_id = l.business_id and t.code = l.tax_code
    left join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
    left join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
    left join kernel.party p on p.business_id = d.business_id and p.id = d.party_id
   where e.phase = 'posted' and e.kind = 'money'
     -- the scope of the entries' own policy, once for an entry, as in journal_line
     and e.business_id::text = (select coalesce(pg_catalog.current_setting('ledger.business_id', true), ''))
     and ((select coalesce(pg_catalog.current_setting('ledger.scope', true), '')) = 'all'
          or e.org_unit_id::text = any ((select pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.units', true), ''), ','))::text[])
          or ((select coalesce(pg_catalog.current_setting('ledger.own', true), '')) = 'yes'
              and foundation.sees_own_event(e.business_id, e.event_id)));
