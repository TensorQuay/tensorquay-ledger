-- The sales module's functions (milestone M8, task 5a; design `m8-shop-track.md`, section 21). No table of its own in
-- 5a: a sale is the kernel's document, lines and entries, written by kernel.record_sale (core migration 0064), which
-- works out every figure and reads the accounts from the settings. The service calls these functions only, in the
-- command's own transaction, so a sale is one event.

-- A sale paid at once: what was asked, passed to the kernel as it came.
create function mod_sales.record(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  return kernel.record_sale(pg_catalog.jsonb_build_object(
    'location', m ->> 'location', 'lines', m -> 'lines', 'order_discount', m ->> 'order_discount',
    'payments', m -> 'payments', 'party', m ->> 'party', 'source', m ->> 'source',
    'outside_ref', m ->> 'outside_ref')) - 'document_id';
end;
$$;

-- The unit a sale lands in, which the actor's grants must reach: its location's, never the actor's own.
create function mod_sales.landing(m jsonb) returns text[]
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(array(select a.org_unit_id::text from kernel.account a
                         where a.business_id = foundation.current_business()
                           and pg_catalog.upper(a.code) = pg_catalog.upper(m ->> 'location')
                           and a.org_unit_id is not null), '{}')
$$;

grant execute on function mod_sales.record(jsonb), mod_sales.landing(jsonb) to ledger_app;
