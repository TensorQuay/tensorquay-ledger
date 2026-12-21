-- The sales module's payouts (milestone M8, task 5d; design `m8-shop-track.md`, section 24). The kernel writes the
-- PO- document, its line and its entry (core migration 0067: record_payout) and works out every figure; the module
-- keeps the platform's rows as given, matches their orders, and says which it did not find. A payout lands in the
-- root unit: it clears money of every shop.

-- The platform's rows of a payout, in their order: what each was, the order it names (as the platform names it), and
-- the sale or invoice found for it, if any.
create table mod_sales.payout_transaction (
  business_id        uuid not null references foundation.business (id),
  document_id        uuid not null,
  line_no            integer not null check (line_no >= 1),
  kind               text not null check (kind in ('charge', 'refund', 'adjustment')),
  order_ref          text,
  amount_minor       bigint not null,
  fee_minor          bigint not null,
  net_minor          bigint not null check (net_minor = amount_minor - fee_minor),
  order_document_id  uuid,
  primary key (business_id, document_id, line_no),
  foreign key (business_id, document_id) references kernel.document (business_id, id),
  foreign key (business_id, order_document_id) references kernel.document (business_id, id)
);

alter table mod_sales.payout_transaction enable row level security;
-- seen with their document
create policy payout_transaction_in_scope on mod_sales.payout_transaction for select to ledger_app
  using (foundation.session_business_is(business_id)
         and exists (select 1 from kernel.document d
                      where d.business_id = payout_transaction.business_id and d.id = payout_transaction.document_id));
grant select on mod_sales.payout_transaction to ledger_app;

-- A payout: paid_on never in the future; the kernel's part, then the rows, each order looked up (with a source, a sale
-- or invoice of that source by its outside reference, else by number; with none, by number only).
create function mod_sales.payout(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  today date;
  r jsonb;
  t jsonb;
  found_id uuid;
  unmatched text[] := '{}';
begin
  select (pg_catalog.now() at time zone x.time_zone)::date into today from foundation.business x where x.id = b;
  if m ->> 'paid_on' ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}$' and (m ->> 'paid_on')::date > today then
    perform kernel.invalid(pg_catalog.format('paid_on: %s is in the future (today is %s): record it when it is paid',
                                             m ->> 'paid_on', today));
  end if;
  r := kernel.record_payout(pg_catalog.jsonb_build_object(
    'reference', m ->> 'reference', 'paid_on', m ->> 'paid_on', 'transactions', m -> 'transactions',
    'net', m ->> 'net', 'source', m ->> 'source', 'currency', m ->> 'currency'));
  for t in select * from pg_catalog.jsonb_array_elements(r -> 'rows') loop
    found_id := null;
    if t ->> 'order' is not null then
      if m ->> 'source' is not null then
        select d.id into found_id from kernel.document d
         where d.business_id = b and d.doc_type in ('sale', 'invoice') and d.source = m ->> 'source'
           and d.outside_ref = t ->> 'order'
         order by d.number limit 1;
      end if;
      if found_id is null then
        select d.id into found_id from kernel.document d
         where d.business_id = b and d.doc_type in ('sale', 'invoice')
           and pg_catalog.upper(d.number) = pg_catalog.upper(t ->> 'order');
      end if;
      if found_id is null and not (t ->> 'order' = any (unmatched)) then
        unmatched := unmatched || (t ->> 'order');
      end if;
    end if;
    insert into mod_sales.payout_transaction (business_id, document_id, line_no, kind, order_ref, amount_minor,
                                              fee_minor, net_minor, order_document_id)
    values (b, (r ->> 'document_id')::uuid, (t ->> 'line')::integer, t ->> 'kind', t ->> 'order',
            (t ->> 'amount_minor')::bigint, (t ->> 'fee_minor')::bigint, (t ->> 'net_minor')::bigint, found_id);
  end loop;
  return (r - 'document_id' - 'rows' - 'source')
         || pg_catalog.jsonb_build_object('unmatched', pg_catalog.to_jsonb(unmatched));
end;
$$;

-- Where a command lands: as before (0004), and a payout in the root unit.
create or replace function mod_sales.lands(command text, m jsonb) returns text[]
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  named text := coalesce(m ->> 'invoice', m ->> 'payment', m ->> 'of', m ->> 'refund');
  units text[] := '{}';
begin
  if command = 'payout.record' then
    return array(select u.id::text from foundation.org_unit u where u.business_id = b and u.parent_id is null);
  end if;
  if m ->> 'location' is not null then
    units := coalesce(array(select a.org_unit_id::text from kernel.account a
                             where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(m ->> 'location')
                               and a.org_unit_id is not null), '{}');
    if command not in ('refund.record', 'exchange.record') then
      return units;
    end if;
  end if;
  if named is not null then
    return units || coalesce(array(
      select d.org_unit_id::text from kernel.document d
       where d.business_id = b and (pg_catalog.upper(d.number) = pg_catalog.upper(named)
              or (m ->> 'of' is not null and d.doc_type in ('sale', 'invoice')
                  and d.created_event_id = (select e.id from kernel.event e
                                             where e.business_id = b and e.idempotency_key = named)))
       order by d.number limit 1), '{}');
  end if;
  if command = 'quote.create' then
    return array(select u.id::text from foundation.org_unit u where u.business_id = b and u.parent_id is null);
  end if;
  return units;
end;
$$;

grant execute on function mod_sales.payout(jsonb) to ledger_app;
