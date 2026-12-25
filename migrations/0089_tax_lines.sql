-- What a tax return is made of (milestone M8, task 7a): the core's second subject, `tax_line`. The journal says how much tax was
-- booked, not on what: a line of it has no tax code. One row here is one line of a document that names a tax code, with its value
-- before tax and its tax: a sale's, an invoice's, a refund's (below zero), a payout's fee; goods received, once a receipt takes tax.
--
-- What is undone stays, and stands again with its signs turned on the day it was undone. A return that was handed in does not change
-- afterwards: an invoice of March that is voided in April is in March's boxes, and taken from April's. It is what the books do
-- (kernel.reverse_entries), so for any days the tax here is what the tax accounts moved, journals by hand apart.
--
-- Read from the money entries, not from the documents: what posted nothing (a quote, a draft) is in no return, and a reversal has
-- its own day there. A document's own entry names the document; its reversal names the entry it undoes.
--
-- A tax code that a paper carries keeps its side and whether its tax is claimed: else a past month would move from box to box.
create view reporting.tax_line with (security_barrier) as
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
         l.variant_id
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

-- The subject, its measures and its groupings, for one business.
create function control.ship_tax_lines(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.report_subject (business_id, code, view_name, day_column, unit_column, dims_column, read_group, origin,
                                      party_column, item_column, line_fields_column, variant_column)
  values (b, 'tax_line', 'tax_line', 'day', 'units', 'dims', 'journal-read', 'core', 'party_id', 'item_id', null, 'variant_id')
  on conflict do nothing;
  insert into control.report_measure (business_id, subject_code, code, kind, aggregate, column_name, sign, value_kind, origin)
  values (b, 'tax_line', 'tax_value', 'base', 'sum', 'value_minor', 'any', 'money', 'core'),
         (b, 'tax_line', 'tax_amount', 'base', 'sum', 'tax_minor', 'any', 'money', 'core'),
         (b, 'tax_line', 'tax_gross', 'base', 'sum', 'gross_minor', 'any', 'money', 'core'),
         (b, 'tax_line', 'tax_line_count', 'base', 'count', null, 'any', 'number', 'core')
  on conflict do nothing;
  insert into control.report_grouping (business_id, subject_code, code, kind, column_name, origin)
  values (b, 'tax_line', 'tax_code', 'column', 'tax_code', 'core'),
         (b, 'tax_line', 'tax_side', 'column', 'tax_side', 'core'),
         (b, 'tax_line', 'claimable', 'column', 'claimable', 'core'),
         (b, 'tax_line', 'undone', 'column', 'undone', 'core'),
         (b, 'tax_line', 'document', 'column', 'document', 'core'),
         (b, 'tax_line', 'document_type', 'column', 'doc_type', 'core'),
         (b, 'tax_line', 'document_day', 'day', 'document_day', 'core'),
         (b, 'tax_line', 'party', 'column', 'party', 'core'),
         (b, 'tax_line', 'item', 'column', 'item', 'core'),
         (b, 'tax_line', 'item_code', 'column', 'item_code', 'core'),
         (b, 'tax_line', 'currency', 'column', 'currency', 'core'),
         (b, 'tax_line', 'unit', 'unit', 'units', 'core'),
         (b, 'tax_line', 'day', 'day', 'day', 'core'),
         (b, 'tax_line', 'month', 'month', 'day', 'core'),
         (b, 'tax_line', 'year', 'year', 'day', 'core')
  on conflict do nothing;
$$;
revoke all on function control.ship_tax_lines(uuid) from public;

-- a business made from now on has both subjects, and every business that exists gets the second
create or replace function control.business_gets_report_model() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  perform control.ship_report_model(new.id);
  perform control.ship_tax_lines(new.id);
  return null;
end;
$$;

select control.ship_tax_lines(b.id) from foundation.business b;

-- 0061's, with what a paper carries kept.
create or replace function kernel.define_tax_code(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := d ->> 'code';
  rate_table text := d ->> 'rate_table';
  held kernel.tax_code;
begin
  if coalesce(code, '') !~ '^[A-Z][A-Z0-9_-]{0,15}$' then
    perform kernel.invalid('a tax code is up to sixteen capitals, digits, dashes and underscores, such as SR');
  end if;
  if coalesce(d ->> 'applies_to', 'sale') not in ('sale', 'purchase', 'both') then
    perform kernel.invalid(pg_catalog.format('tax code %s applies to sale, purchase or both', code));
  end if;
  if rate_table is not null
     and not exists (select 1 from control.rate_table t where t.business_id = b and t.code = rate_table) then
    perform kernel.invalid(pg_catalog.format('tax code %s: there is no rate table %s', code, rate_table));
  end if;
  -- what a paper carries keeps its meaning: which side of a return it is on, and whether its tax is claimed (0089)
  select * into held from kernel.tax_code x where x.business_id = b and x.code = code for update;
  if found and (held.claimable <> coalesce((d ->> 'claimable')::boolean, true) or held.applies_to <> coalesce(d ->> 'applies_to', 'sale'))
     and exists (select 1 from kernel.document_line l where l.business_id = b and l.tax_code = code) then
    perform kernel.refuse('taxcode.in-use', pg_catalog.jsonb_build_object('code', code),
      pg_catalog.format('the tax code %s is on papers: whether it is claimed, and whether it is for sales or purchases, stays. Give a new treatment a new code',
                        code));
  end if;
  insert into kernel.tax_code (business_id, code, name, applies_to, rate_table, rate_keys, rate_value, claimable)
  values (b, code, coalesce(d ->> 'name', code), coalesce(d ->> 'applies_to', 'sale'), rate_table,
          coalesce(d -> 'rate_keys', '{}'::jsonb), coalesce(d ->> 'rate_value', 'rate'),
          coalesce((d ->> 'claimable')::boolean, true))
  on conflict on constraint tax_code_pkey do update
    set name = excluded.name, applies_to = excluded.applies_to, rate_table = excluded.rate_table,
        rate_keys = excluded.rate_keys, rate_value = excluded.rate_value, claimable = excluded.claimable;
  return pg_catalog.jsonb_build_object('code', code);
end;
$$;
