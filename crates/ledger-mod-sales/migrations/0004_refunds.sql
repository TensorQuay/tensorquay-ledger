-- The sales module's refunds and exchanges (milestone M8, task 5c; design `m8-shop-track.md`, section 23). The kernel
-- writes the documents, their lines and entries (core migration 0066: record_refund, record_exchange, reverse_refund)
-- and works out every figure; the module passes what was asked. A sale, a refund and an exchange may be dated: never
-- in the future (a back-dated sale by staff waits for approval, the sales pack's rule `sale-back-dated`).

-- A moment as a command's input writes it: not in the future, or invalid input naming the field.
create function mod_sales.not_future(given text) returns text
language plpgsql
stable
set search_path = pg_catalog, pg_temp
as $$
declare
  at timestamptz;
begin
  if given is null then
    return null;
  end if;
  begin
    at := given::timestamptz;
  exception when others then
    perform kernel.invalid(pg_catalog.format('effective_at: %s is not a time', given));
  end;
  if at > pg_catalog.clock_timestamp() then
    perform kernel.invalid(pg_catalog.format('effective_at: %s is in the future: record it when it happens', given));
  end if;
  return given;
end;
$$;

-- A sale paid at once, now or on its own day.
create or replace function mod_sales.record(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  return kernel.record_sale(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'location', m ->> 'location', 'lines', m -> 'lines', 'order_discount', m ->> 'order_discount',
    'payments', m -> 'payments', 'party', m ->> 'party', 'source', m ->> 'source',
    'outside_ref', m ->> 'outside_ref', 'effective_at', mod_sales.not_future(m ->> 'effective_at')))) - 'document_id';
end;
$$;

create function mod_sales.refund(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  return kernel.record_refund(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'of', m ->> 'of', 'lines', m -> 'lines', 'restock', m ->> 'restock', 'location', m ->> 'location',
    'payments', coalesce(m -> 'payments', '[]'::jsonb),
    'effective_at', mod_sales.not_future(m ->> 'effective_at')))) - 'document_id';
end;
$$;

create function mod_sales.exchange(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  return kernel.record_exchange(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'of', m ->> 'of', 'returns', m -> 'returns', 'lines', m -> 'lines', 'location', m ->> 'location',
    'payments', m -> 'payments', 'effective_at', mod_sales.not_future(m ->> 'effective_at'))));
end;
$$;

create function mod_sales.unrefund(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  return kernel.reverse_refund(pg_catalog.jsonb_build_object('refund', m ->> 'refund'));
end;
$$;

-- The unit a command of invoices, payments, quotes, refunds or exchanges lands in, which the actor's grants must reach:
-- its location's when it names one, and the unit of the document it acts on (a refund's: its sale's or invoice's,
-- named by number or by key; a payment's: its invoice's); else the root's (a quote offered by no shop).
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

grant execute on function mod_sales.refund(jsonb), mod_sales.exchange(jsonb), mod_sales.unrefund(jsonb)
  to ledger_app;
