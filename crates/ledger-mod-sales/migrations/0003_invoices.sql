-- The sales module's invoices, payments and quotes (milestone M8, task 5b; design `m8-shop-track.md`, section 22).
-- The kernel writes the documents, their lines and entries (core migration 0065: record_invoice, record_payment,
-- record_quote, reverse_payment, void_invoice) and works out every figure; the module keeps what is its own: an
-- invoice's due day and a quote's last day, and whether their prices include tax. The service calls these functions
-- only, in the command's own transaction, so each command is one event.

-- An invoice's own terms: its due day (none when neither given nor set by terms) and its prices' kind.
create table mod_sales.invoice (
  business_id         uuid not null references foundation.business (id),
  document_id         uuid not null,
  due_on              date,
  prices_include_tax  boolean not null,
  primary key (business_id, document_id),
  foreign key (business_id, document_id) references kernel.document (business_id, id)
);

-- A quote's own terms: the last day it may be accepted, and its prices' kind (acceptance works the tax out again on
-- its prices). No job expires a quote: a read past its last day shows it expired, and acceptance refuses it.
create table mod_sales.quote (
  business_id         uuid not null references foundation.business (id),
  document_id         uuid not null,
  valid_until         date not null,
  prices_include_tax  boolean not null,
  primary key (business_id, document_id),
  foreign key (business_id, document_id) references kernel.document (business_id, id)
);

alter table mod_sales.invoice enable row level security;
alter table mod_sales.quote enable row level security;
-- seen with their document
create policy invoice_in_scope on mod_sales.invoice for select to ledger_app
  using (foundation.session_business_is(business_id)
         and exists (select 1 from kernel.document d where d.business_id = invoice.business_id and d.id = invoice.document_id));
create policy quote_in_scope on mod_sales.quote for select to ledger_app
  using (foundation.session_business_is(business_id)
         and exists (select 1 from kernel.document d where d.business_id = quote.business_id and d.id = quote.document_id));
grant select on mod_sales.invoice, mod_sales.quote to ledger_app;

-- Today in the business's zone.
create function mod_sales.today() returns date
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select (pg_catalog.now() at time zone x.time_zone)::date from foundation.business x
   where x.id = foundation.current_business()
$$;

-- A date as a command's input writes it, or invalid input naming the field.
create function mod_sales.date_of(given text, field text) returns date
language plpgsql
stable
set search_path = pg_catalog, pg_temp
as $$
begin
  if given is null then
    return null;
  end if;
  begin
    return given::date;
  exception when others then
    perform kernel.invalid(pg_catalog.format('%s: %s is not a date', field, given));
  end;
end;
$$;

-- An invoice's due day (22.2.1): the one given, on or after the invoice's day; else the day plus the setting
-- sales.invoice_terms_days; else none.
create function mod_sales.due_on(given text) returns date
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  today date := mod_sales.today();
  due date := mod_sales.date_of(given, 'due_on');
  terms text;
begin
  if due is not null then
    if due < today then
      perform kernel.invalid(pg_catalog.format('due_on: %s is before the invoice''s day, %s', due, today));
    end if;
    return due;
  end if;
  terms := kernel.sale_setting('sales.invoice_terms_days', today);
  if terms is null then
    return null;
  end if;
  if terms !~ '^[0-9]{1,4}$' then
    perform kernel.invalid(pg_catalog.format('the setting sales.invoice_terms_days is a whole number of days, not %s', terms));
  end if;
  return today + terms::integer;
end;
$$;

-- An invoice: its due day worked out first, the kernel's invoice, then the module's terms.
create function mod_sales.issue(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  due date := mod_sales.due_on(m ->> 'due_on');
  done jsonb;
begin
  done := kernel.record_invoice(pg_catalog.jsonb_build_object(
    'location', m ->> 'location', 'lines', m -> 'lines', 'order_discount', m ->> 'order_discount',
    'prices_include_tax', m ->> 'prices_include_tax', 'party', m ->> 'party'));
  insert into mod_sales.invoice (business_id, document_id, due_on, prices_include_tax)
  values (foundation.current_business(), (done ->> 'document_id')::uuid, due,
          kernel.sale_inclusive(m ->> 'prices_include_tax'));
  return pg_catalog.jsonb_strip_nulls(done - 'document_id' || pg_catalog.jsonb_build_object(
    'due_on', due, 'prices_include_tax', kernel.sale_inclusive(m ->> 'prices_include_tax')));
end;
$$;

create function mod_sales.pay(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  return kernel.record_payment(pg_catalog.jsonb_build_object(
    'invoice', m ->> 'invoice', 'method', m ->> 'method', 'amount', m ->> 'amount')) - 'document_id';
end;
$$;

create function mod_sales.unpay(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  return kernel.reverse_payment(pg_catalog.jsonb_build_object('payment', m ->> 'payment'));
end;
$$;

create function mod_sales.void(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  return kernel.void_invoice(pg_catalog.jsonb_build_object('invoice', m ->> 'invoice'));
end;
$$;

-- A quote: its last day today or later, the kernel's quote, then the module's terms.
create function mod_sales.quote(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  today date := mod_sales.today();
  last_day date := mod_sales.date_of(m ->> 'valid_until', 'valid_until');
  done jsonb;
begin
  if last_day is null then
    perform kernel.invalid('a quote holds until a day: give valid_until');
  end if;
  if last_day < today then
    perform kernel.invalid(pg_catalog.format('valid_until: %s is before today, %s', last_day, today));
  end if;
  done := kernel.record_quote(pg_catalog.jsonb_build_object(
    'location', m ->> 'location', 'lines', m -> 'lines', 'order_discount', m ->> 'order_discount',
    'prices_include_tax', m ->> 'prices_include_tax', 'party', m ->> 'party'));
  insert into mod_sales.quote (business_id, document_id, valid_until, prices_include_tax)
  values (foundation.current_business(), (done ->> 'document_id')::uuid, last_day,
          kernel.sale_inclusive(m ->> 'prices_include_tax'));
  return done - 'document_id' || pg_catalog.jsonb_build_object('valid_until', last_day);
end;
$$;

-- A quote accepted, as a sale or an invoice (22.2.1): the quote's row locked first (step 0); open and not past its
-- last day; the sale or invoice made with the quote's lines, prices and discounts, its tax worked out today; linked
-- from_quote; the quote moved to accepted. One event.
create function mod_sales.accept(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  q kernel.document;
  terms mod_sales.quote;
  made text;
  lines jsonb;
  order_discount bigint;
  party text;
  done jsonb;
  due date;
begin
  if m ->> 'as' is null or m ->> 'as' not in ('sale', 'invoice') then
    perform kernel.invalid(pg_catalog.format('a quote is accepted as a sale or an invoice, not %s', coalesce(m ->> 'as', '(none)')));
  end if;
  q := kernel.sale_document_named('quote', m ->> 'quote');
  select * into terms from mod_sales.quote x where x.business_id = b and x.document_id = q.id for update;
  if q.status <> 'open' then
    select f.number into made from kernel.document_link l
      join kernel.document f on f.business_id = l.business_id and f.id = l.from_document_id
     where l.business_id = b and l.to_document_id = q.id and l.kind = 'from_quote' limit 1;
    perform kernel.refuse('quote.not-open', pg_catalog.jsonb_build_object('quote', q.number, 'status', q.status,
                                                                          'document', made),
      pg_catalog.format('%s is %s%s', q.number, q.status, coalesce(', as ' || made, '')));
  end if;
  if terms.valid_until < mod_sales.today() then
    perform kernel.refuse('quote.expired', pg_catalog.jsonb_build_object('quote', q.number, 'valid_until', terms.valid_until),
      pg_catalog.format('%s held until %s: it has expired', q.number, terms.valid_until));
  end if;
  -- the quote's prices and discounts hold
  select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', v.sku, 'quantity', l.quantity::text,
           'unit_price', kernel.sale_money(l.unit_price_minor), 'tax_code', l.tax_code,
           'discount', kernel.sale_money(l.discount_minor)) order by l.line_no),
         pg_catalog.sum(l.order_discount_minor)
    into lines, order_discount
    from kernel.document_line l join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
   where l.business_id = b and l.document_id = q.id;
  if m ->> 'as' = 'sale' then
    done := kernel.record_sale(pg_catalog.jsonb_build_object(
      'location', m ->> 'location', 'lines', lines, 'order_discount', kernel.sale_money(order_discount),
      'prices_include_tax', terms.prices_include_tax::text, 'payments', m -> 'payments',
      'party', (select p.code from kernel.party p where p.business_id = b and p.id = q.party_id)));
  else
    party := coalesce((select p.code from kernel.party p where p.business_id = b and p.id = q.party_id), m ->> 'party');
    due := mod_sales.due_on(m ->> 'due_on');
    done := kernel.record_invoice(pg_catalog.jsonb_build_object(
      'location', m ->> 'location', 'lines', lines, 'order_discount', kernel.sale_money(order_discount),
      'prices_include_tax', terms.prices_include_tax::text, 'party', party));
    insert into mod_sales.invoice (business_id, document_id, due_on, prices_include_tax)
    values (b, (done ->> 'document_id')::uuid, due, terms.prices_include_tax);
  end if;
  perform kernel.link_documents((done ->> 'document_id')::uuid, q.id, 'from_quote');
  perform kernel.move_document(q.id, 'accepted', true);
  return pg_catalog.jsonb_strip_nulls(done - 'document_id' || pg_catalog.jsonb_build_object('quote', q.number, 'due_on', due));
end;
$$;

-- The unit a command of invoices, payments or quotes lands in, which the actor's grants must reach: its location's
-- when it names one; else the unit of the document it acts on (a payment's is its invoice's); else the root's (a quote
-- offered by no shop).
create function mod_sales.lands(command text, m jsonb) returns text[]
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  named text := coalesce(m ->> 'invoice', m ->> 'payment');
begin
  if m ->> 'location' is not null then
    return coalesce(array(select a.org_unit_id::text from kernel.account a
                           where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(m ->> 'location')
                             and a.org_unit_id is not null), '{}');
  end if;
  if named is not null then
    return coalesce(array(select d.org_unit_id::text from kernel.document d
                           where d.business_id = b and pg_catalog.upper(d.number) = pg_catalog.upper(named)), '{}');
  end if;
  if command = 'quote.create' then
    return array(select u.id::text from foundation.org_unit u where u.business_id = b and u.parent_id is null);
  end if;
  return '{}';
end;
$$;

grant execute on function mod_sales.issue(jsonb), mod_sales.pay(jsonb), mod_sales.unpay(jsonb), mod_sales.void(jsonb),
  mod_sales.quote(jsonb), mod_sales.accept(jsonb), mod_sales.lands(text, jsonb) to ledger_app;
