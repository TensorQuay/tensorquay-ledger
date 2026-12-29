-- The supplier's tax invoice of a receipt (milestone M8, task 7a; design m8-shop-track.md, 26.10): its number and its day. Input tax belongs to
-- the period of the invoice's day, not of the day the goods came: goods of 31 March with an invoice of 2 April are claimed from April on.
-- It is said with the receipt or later, as the invoice often comes after the goods. No money moves by it.
--
-- reporting.tax_line stands a receipt whose invoice is known on the invoice's day. 0108's view, with that and two columns more.

create table kernel.purchase_invoice (
  business_id  uuid not null references foundation.business (id),
  document_id  uuid not null,
  -- said again, the last one holds; what was said before stays
  nth          integer not null check (nth > 0),
  number       text not null check (pg_catalog.length(number) between 1 and 100),
  day          date not null,
  event_id     uuid not null,
  primary key (business_id, document_id, nth),
  foreign key (business_id, document_id) references kernel.document (business_id, id),
  foreign key (business_id, event_id) references kernel.event (business_id, id) deferrable initially deferred
);
create index purchase_invoice_number on kernel.purchase_invoice (business_id, pg_catalog.upper(number));
create index purchase_invoice_event_key on kernel.purchase_invoice (business_id, event_id);
create trigger purchase_invoice_unchangeable before update or delete or truncate on kernel.purchase_invoice
  for each statement execute function kernel.refuse_change();
alter table kernel.purchase_invoice enable row level security;
create policy purchase_invoice_in_scope on kernel.purchase_invoice for select to ledger_app
  using (foundation.session_business_is(business_id)
         and exists (select 1 from kernel.document d where d.business_id = purchase_invoice.business_id
                                                       and d.id = purchase_invoice.document_id));

-- ---------------------------------------------------------------- under the audit chain

-- It decides in which return a tax stands, so whoever moves a day in the table is found, as with a line of the books: 0082's digest of what an
-- event wrote, and its look for rows of no event, with this table in both.
create or replace function kernel.wrote(b uuid, ev uuid) returns text
language plpgsql stable
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  return pg_catalog.encode(pg_catalog.sha512(pg_catalog.convert_to(
    kernel.part('entry', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'id', e.id, 'kind', e.kind, 'phase', e.phase, 'effective_at', kernel.moment(e.effective_at),
             'resolves_entry_id', e.resolves_entry_id, 'expires_at', kernel.moment(e.expires_at),
             'reverses_entry_id', e.reverses_entry_id, 'document_id', e.document_id, 'org_unit_id', e.org_unit_id)::text, E'\n' order by e.id)
        from kernel.entry e
       where e.business_id = b and e.event_id = ev))
    || kernel.part('entry_line', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'entry_id', l.entry_id, 'line_no', l.line_no, 'account_id', l.account_id, 'variant_id', l.variant_id,
             'quantity', l.quantity, 'amount_minor', l.amount_minor, 'currency', l.currency, 'party_id', l.party_id,
             'org_unit_id', l.org_unit_id, 'dims', l.dims, 'values_variant_id', l.values_variant_id,
             'values_quantity', l.values_quantity)::text, E'\n' order by l.entry_id, l.line_no)
        from kernel.entry e join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
       where e.business_id = b and e.event_id = ev))
    || kernel.part('line_custom', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'entry_id', c.entry_id, 'line_no', c.line_no, 'custom', c.custom)::text, E'\n' order by c.entry_id, c.line_no)
        from kernel.line_custom c
       where c.business_id = b and c.created_event_id = ev))
    || kernel.part('document', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'id', d.id, 'doc_type', d.doc_type, 'number', d.number, 'effective_at', kernel.moment(d.effective_at),
             'org_unit_id', d.org_unit_id, 'party_id', d.party_id, 'currency', d.currency,
             'total_minor', d.total_minor, 'tax_minor', d.tax_minor, 'source', d.source,
             'outside_ref', d.outside_ref)::text, E'\n' order by d.id)
        from kernel.document d
       where d.business_id = b and d.created_event_id = ev))
    || kernel.part('document_line', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'document_id', l.document_id, 'line_no', l.line_no, 'variant_id', l.variant_id,
             'description', l.description, 'quantity', l.quantity, 'unit_price_minor', l.unit_price_minor,
             'total_minor', l.total_minor, 'dims', l.dims, 'tax_code', l.tax_code, 'tax_rate', l.tax_rate,
             'tax_minor', l.tax_minor, 'discount_minor', l.discount_minor,
             'order_discount_minor', l.order_discount_minor, 'cost_minor', l.cost_minor, 'of_line_no', l.of_line_no)::text, E'\n' order by l.document_id, l.line_no)
        from kernel.document d join kernel.document_line l on l.business_id = d.business_id and l.document_id = d.id
       where d.business_id = b and d.created_event_id = ev))
    || kernel.part('document_link', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'from_document_id', k.from_document_id, 'to_document_id', k.to_document_id, 'kind', k.kind,
             'at', kernel.moment(k.at))::text, E'\n' order by k.from_document_id, k.to_document_id, k.kind)
        from kernel.document_link k
       where k.business_id = b and k.event_id = ev))
    || kernel.part('document_status', (
      select pg_catalog.string_agg(pg_catalog.json_build_object(
             'document_id', s.document_id, 'seq', s.seq, 'status', s.status, 'at', kernel.moment(s.at))::text, E'\n' order by s.document_id, s.seq)
        from kernel.document_status s
       where s.business_id = b and s.event_id = ev))
    -- only where there is one: an event of before this table keeps the digest it has, and one put in under it is found
    || coalesce((
      select kernel.part('purchase_invoice', pg_catalog.string_agg(pg_catalog.json_build_object(
             'document_id', i.document_id, 'nth', i.nth, 'number', i.number, 'day', i.day)::text, E'\n' order by i.document_id, i.nth))
        from kernel.purchase_invoice i
       where i.business_id = b and i.event_id = ev having pg_catalog.count(*) > 0), ''), 'UTF8')), 'hex');
end;
$$;

create or replace function kernel.verify_rows(b uuid) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  found record;
  first_covered bigint;
  before bigint;
begin
  select * into found from (
    (select 'entry' as at, e.id::text as row, 'an entry belongs to no event' as what from kernel.entry e
      where e.business_id = b and not exists (select 1 from kernel.event v where v.business_id = b and v.id = e.event_id) limit 1)
    union all
    (select 'entry_line', l.entry_id || ' line ' || l.line_no, 'a line belongs to no entry' from kernel.entry_line l
      where l.business_id = b and not exists (select 1 from kernel.entry e where e.business_id = b and e.id = l.entry_id) limit 1)
    union all
    (select 'line_custom', c.entry_id || ' line ' || c.line_no, 'the own fields of a line belong to no event, or to no line'
       from kernel.line_custom c
      where c.business_id = b
        and (not exists (select 1 from kernel.event v where v.business_id = b and v.id = c.created_event_id)
             or not exists (select 1 from kernel.entry_line l
                             where l.business_id = b and l.entry_id = c.entry_id and l.line_no = c.line_no)) limit 1)
    union all
    (select 'document', d.number, 'a document belongs to no event' from kernel.document d
      where d.business_id = b and not exists (select 1 from kernel.event v where v.business_id = b and v.id = d.created_event_id) limit 1)
    union all
    (select 'document_line', l.document_id || ' line ' || l.line_no, 'a line belongs to no document' from kernel.document_line l
      where l.business_id = b and not exists (select 1 from kernel.document d where d.business_id = b and d.id = l.document_id) limit 1)
    union all
    (select 'document_link', k.from_document_id || ' to ' || k.to_document_id, 'a link belongs to no event, or to no document'
       from kernel.document_link k
      where k.business_id = b
        and (not exists (select 1 from kernel.event v where v.business_id = b and v.id = k.event_id)
             or not exists (select 1 from kernel.document d where d.business_id = b and d.id = k.from_document_id)
             or not exists (select 1 from kernel.document d where d.business_id = b and d.id = k.to_document_id)) limit 1)
    union all
    (select 'document_status', s.document_id || ' status ' || s.seq, 'a status belongs to no event, or to no document'
       from kernel.document_status s
      where s.business_id = b
        and (not exists (select 1 from kernel.event v where v.business_id = b and v.id = s.event_id)
             or not exists (select 1 from kernel.document d where d.business_id = b and d.id = s.document_id)) limit 1)
    union all
    (select 'purchase_invoice', i.document_id || ' invoice ' || i.nth, 'a tax invoice belongs to no event, or to no document'
       from kernel.purchase_invoice i
      where i.business_id = b
        and (not exists (select 1 from kernel.event v where v.business_id = b and v.id = i.event_id)
             or not exists (select 1 from kernel.document d where d.business_id = b and d.id = i.document_id)) limit 1)
    union all
    -- the one column of a document no event covers: it is the last of its statuses, which are covered
    (select 'document', d.number, 'the status of a document is not the last it was given' from kernel.document d
      where d.business_id = b
        and d.status is distinct from (select s.status from kernel.document_status s
                                        where s.business_id = b and s.document_id = d.id order by s.seq desc limit 1) limit 1)
  ) x limit 1;
  if found.at is not null then
    return pg_catalog.jsonb_build_object('ok', false, 'table', found.at, 'row', found.row,
      'problem', pg_catalog.format('%s: %s in %s', found.what, found.row, found.at));
  end if;
  select pg_catalog.min(e.seq) into first_covered from kernel.event e where e.business_id = b and e.form = 3;
  before := coalesce(first_covered - 1, (select pg_catalog.max(e.seq) from kernel.event e where e.business_id = b), 0);
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('ok', true, 'covered_from', first_covered,
    'note', case when before > 0 then pg_catalog.format('events 1 to %s are from an earlier version: a change to what they wrote '
                                                        'in the books, something added to it, or a change to their reason, source '
                                                        'or time is not found',
                                                        pg_catalog.to_char(before, 'FM999,999,999,999')) end));
end;
$$;

-- ---------------------------------------------------------------- what it says

-- Whom the goods of a receipt were bought from: the party of its first entry, or whom it was merged into since.
create function kernel.supplier_of(paper uuid) returns uuid
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(p.merged_into_id, p.id) from kernel.document d
    join kernel.entry e on e.business_id = d.business_id and e.event_id = d.created_event_id and e.document_id = d.id
    join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id and l.party_id is not null
    join kernel.party p on p.business_id = l.business_id and p.id = l.party_id
   where d.business_id = foundation.current_business() and d.id = $1
   order by e.id, l.line_no limit 1
$$;
revoke all on function kernel.supplier_of(uuid) from public;

-- Writes a receipt's tax invoice, for a module, which has looked whether the caller reaches the receipt. Answers with what was written and what
-- there is to look at.
create function kernel.invoice_of_receipt(paper uuid, number text, day date) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  zone text;
  said text := pg_catalog.btrim(coalesce(number, ''));
  d kernel.document;
  came date;
  counted date;
  last integer;
  others text;
  taxed boolean;
  told jsonb := '[]';
begin
  select x.time_zone into zone from foundation.business x where x.id = b;
  -- one after the other: two who say it at once would write the same place
  select * into d from kernel.document x where x.business_id = b and x.id = paper and x.doc_type = 'stock_receipt' for update;
  if not found then
    perform kernel.invalid('there is no such receipt');
  end if;
  perform kernel.stock_status_is(d, 'posted');
  if said = '' or pg_catalog.length(said) > 100 then
    perform kernel.invalid('invoice: the number on the supplier''s tax invoice, at most 100 characters');
  end if;
  if day is null then
    perform kernel.invalid('invoiced_on: the day on the supplier''s tax invoice');
  end if;
  if day > (pg_catalog.now() at time zone zone)::date then
    perform kernel.invalid(pg_catalog.format('invoiced_on: %s is still to come', day));
  end if;
  came := (d.effective_at at time zone zone)::date;
  select i.nth, i.day into last, counted from kernel.purchase_invoice i
   where i.business_id = b and i.document_id = paper order by i.nth desc limit 1;
  insert into kernel.purchase_invoice (business_id, document_id, nth, number, day, event_id)
  values (b, paper, coalesce(last, 0) + 1, said, day, kernel.current_event_id());

  -- the same number of the same supplier, where the caller sees it: one invoice of two deliveries, or a tax claimed twice
  select pg_catalog.string_agg(o.number, ', ' order by o.number) into others
    from kernel.purchase_invoice i
    join kernel.document o on o.business_id = i.business_id and o.id = i.document_id
   where i.business_id = b and pg_catalog.upper(i.number) = pg_catalog.upper(said) and i.document_id <> paper and o.status = 'posted'
     and not exists (select 1 from kernel.purchase_invoice z where z.business_id = b and z.document_id = i.document_id and z.nth > i.nth)
     and foundation.sees_unit(o.org_unit_id) and kernel.supplier_of(i.document_id) = kernel.supplier_of(paper);
  if others is not null then
    told := told || pg_catalog.jsonb_build_object('warning', 'stock.invoice-again', 'document', d.number, 'message',
      pg_catalog.format('invoice %s of this supplier stands on %s too: right if it covers both deliveries; if not, its tax is claimed twice', said, others));
  end if;

  -- whether its tax is in a return at all: a line with a code, of who was registered that day
  taxed := exists (select 1 from kernel.document_line l where l.business_id = b and l.document_id = paper and l.tax_code is not null)
           and control.setting_on('tax.registered', came) ->> 'value' = 'true';
  if taxed and control.setting_on('tax.registered', day) ->> 'value' is distinct from 'true' then
    told := told || pg_catalog.jsonb_build_object('warning', 'stock.invoice-not-registered', 'document', d.number, 'message',
      pg_catalog.format('the business wasn''t registered for tax on %s: no return has the tax of this invoice. Ask an accountant', day));
  elsif taxed and d.created_event_id <> kernel.current_event_id()
        and pg_catalog.to_char(coalesce(counted, came), 'YYYY-MM') <> pg_catalog.to_char(day, 'YYYY-MM') then
    told := told || pg_catalog.jsonb_build_object('warning', 'stock.invoice-moves-tax', 'document', d.number, 'message',
      pg_catalog.format('its tax counted on %s until now, and counts on %s from now: if you filed a return with it, it would be claimed twice. '
                        'Compare the copy of what you filed', coalesce(counted, came), day));
  end if;
  return pg_catalog.jsonb_build_object('invoice', said, 'invoiced_on', day, 'told', told);
end;
$$;
revoke all on function kernel.invoice_of_receipt(uuid, text, date) from public;

-- 0108's. The day a line counts on is the invoice's; what undoes it counts on its own day, or on the invoice's where that is later, so that both
-- never stand in the wrong order. `document_day` stays the day the goods came: the rate and the registration are of that day.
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
         (e.at at time zone b.time_zone)::date as day,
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
         case when d.doc_type in ('sale', 'invoice', 'refund') then null when t.claimable
                    -- as record_payout books it: who wasn't registered that day claims nothing back
                    and control.setting_on('tax.registered', (first.effective_at at time zone b.time_zone)::date) ->> 'value'
                        is distinct from 'false' then 'yes' else 'no' end as claimable,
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
         e.at as at,
         -- whether the business was registered for tax on the paper's own day: 'unsaid' where nobody has said it of that day
         case control.setting_on('tax.registered', (first.effective_at at time zone b.time_zone)::date) ->> 'value'
              when 'true' then 'yes' when 'false' then 'no' else 'unsaid' end as registered,
         -- the row's place in the business's events: what was recorded after a return was filed has a later one
         ev.seq as event_seq,
         -- the supplier's tax invoice of a receipt, where somebody has said it
         e.invoice,
         e.invoiced_on
    -- each entry with the moment it counts at. The two halves are apart so that the days asked still find the first by its index: only the few with
    -- an invoice are worked out
    from (select x.business_id, x.id, x.reverses_entry_id, x.event_id, x.org_unit_id, x.phase, x.kind, x.effective_at as at,
                 null::text as invoice, null::date as invoiced_on
            from kernel.entry x
          union all
          select x.business_id, x.id, x.reverses_entry_id, x.event_id, x.org_unit_id, x.phase, x.kind,
                 case when x.reverses_entry_id is null then i.day::timestamp at time zone z.time_zone
                      else greatest(x.effective_at, i.day::timestamp at time zone z.time_zone) end as at,
                 i.number, i.day
            from kernel.purchase_invoice i
            join foundation.business z on z.id = i.business_id
            join kernel.document r on r.business_id = i.business_id and r.id = i.document_id
            join kernel.entry f on f.business_id = r.business_id and f.event_id = r.created_event_id and f.document_id = r.id
            join kernel.entry x on x.business_id = f.business_id and (x.id = f.id or x.reverses_entry_id = f.id)
           where not exists (select 1 from kernel.purchase_invoice o
                              where o.business_id = i.business_id and o.document_id = i.document_id and o.nth > i.nth)) e
    join kernel.entry first on first.business_id = e.business_id and first.id = coalesce(e.reverses_entry_id, e.id)
    join kernel.document d on d.business_id = first.business_id and d.id = first.document_id
    join kernel.document_line l on l.business_id = d.business_id and l.document_id = d.id and l.tax_code is not null
    join foundation.business b on b.id = e.business_id
    join unit_codes u on u.business_id = e.business_id and u.id = e.org_unit_id
    cross join lateral (select case when d.doc_type = 'refund' then -1 else 1 end
                               * case when e.reverses_entry_id is null then 1 else -1 end as sign) turned
    left join kernel.event ev on ev.business_id = e.business_id and ev.id = e.event_id
    left join kernel.tax_code t on t.business_id = l.business_id and t.code = l.tax_code
    left join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
    left join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
    left join kernel.party p on p.business_id = d.business_id and p.id = d.party_id
   where e.phase = 'posted' and e.kind = 'money'
     -- one whose invoice is known stands in the second half only
     and (e.invoice is not null or not exists (select 1 from kernel.purchase_invoice i where i.business_id = d.business_id and i.document_id = d.id))
     -- the scope of the entries' own policy, once for an entry, as in journal_line
     and e.business_id::text = (select coalesce(pg_catalog.current_setting('ledger.business_id', true), ''))
     and ((select coalesce(pg_catalog.current_setting('ledger.scope', true), '')) = 'all'
          or e.org_unit_id::text = any ((select pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.units', true), ''), ','))::text[])
          or ((select coalesce(pg_catalog.current_setting('ledger.own', true), '')) = 'yes'
              and foundation.sees_own_event(e.business_id, e.event_id)));
