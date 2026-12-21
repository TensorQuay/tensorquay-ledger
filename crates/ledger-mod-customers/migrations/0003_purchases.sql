-- The customers module's purchase history (milestone M8, task 6b; design `m8-shop-track.md`, section 19.2.6). The
-- view of the report subject `purchase`: one row per line of a document a customer bought or gave back by, as the
-- documents were written (a line's figures after its share of an order discount). The subject's row is a pack object
-- of the customers pack (its `subjects` section, core migration 0068); the view is the module's.
--
-- - Counted: a posted sale; an invoice issued, part paid, paid or credited (a voided one never happened, for the
--   customer); a posted refund (a credit note too); the S- of an exchange (a sale linked exchange_of) as `exchange`.
--   A reversed document is not counted.
-- - Signed by the row: a refund's quantity and figures below zero. bought_qty is the units taken away (sales,
--   invoices, exchanges), returned_qty the units given back (refunds), net_minor the total less its tax, signed, so
--   bought_net is net of returns and before tax.
-- - visit: 1 on the first line of a sale or an invoice (an exchange is no visit of its own), so visits counts
--   documents.
-- - The party is the survivor of the document's party when read: a document written before a merge names the
--   duplicate (0062 keeps every duplicate pointing at the last survivor, so one step is the end of the chain).
-- - Read as the caller may see the documents' units, as the journal's view is.
create view reporting.purchase with (security_barrier) as
  with unit_codes as materialized (
    select o.business_id, o.id,
           array(select up.code from foundation.org_unit up
                  where up.business_id = o.business_id and o.path like up.path || '%'
                  order by length(up.path)) as codes
      from foundation.org_unit o),
  counted as (
    select d.*,
           case when d.doc_type = 'sale'
                     and exists (select 1 from kernel.document_link k
                                  where k.business_id = d.business_id and k.from_document_id = d.id
                                    and k.kind = 'exchange_of')
                then 'exchange' else d.doc_type end as kind,
           case when d.doc_type = 'refund' then -1 else 1 end as sign
      from kernel.document d
     where (d.doc_type in ('sale', 'refund') and d.status = 'posted')
        or (d.doc_type = 'invoice' and d.status in ('issued', 'part_paid', 'paid', 'credited')))
  select d.business_id,
         d.id as document_id,
         l.line_no,
         (d.effective_at at time zone b.time_zone)::date as day,
         u.codes as units,
         s.id as party_id,
         s.code as party,
         v.item_id,
         i.code as item,
         v.sku,
         d.kind as doc_type,
         d.number as document,
         d.currency,
         (d.sign * l.quantity)::numeric(28, 4) as quantity,
         case when d.sign > 0 then l.quantity else 0 end::numeric(28, 4) as bought_qty,
         case when d.sign < 0 then l.quantity else 0 end::numeric(28, 4) as returned_qty,
         d.sign * l.total_minor as total_minor,
         d.sign * coalesce(l.tax_minor, 0) as tax_minor,
         d.sign * (l.total_minor - coalesce(l.tax_minor, 0)) as net_minor,
         d.sign * l.total_minor as bought_gross,
         case when d.kind in ('sale', 'invoice')
                   and l.line_no = (select pg_catalog.min(x.line_no) from kernel.document_line x
                                     where x.business_id = l.business_id and x.document_id = l.document_id)
              then 1 else 0 end as visit
    from counted d
    join kernel.document_line l on l.business_id = d.business_id and l.document_id = d.id
    join foundation.business b on b.id = d.business_id
    join unit_codes u on u.business_id = d.business_id and u.id = d.org_unit_id
    left join kernel.party p on p.business_id = d.business_id and p.id = d.party_id
    left join kernel.party s on s.business_id = p.business_id and s.id = coalesce(p.merged_into_id, p.id)
    left join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
    left join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
   where d.business_id::text = (select coalesce(pg_catalog.current_setting('ledger.business_id', true), ''))
     and ((select coalesce(pg_catalog.current_setting('ledger.scope', true), '')) = 'all'
          or d.org_unit_id::text = any ((select pg_catalog.string_to_array(
               coalesce(pg_catalog.current_setting('ledger.units', true), ''), ','))::text[])
          or ((select coalesce(pg_catalog.current_setting('ledger.own', true), '')) = 'yes'
              and foundation.sees_own_event(d.business_id, d.created_event_id)));

grant select on reporting.purchase to ledger_app;
