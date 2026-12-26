-- `stock.receive` (milestone M8, task 9a): 0002's, with again: a delivery note whose receipt was reversed is received once more by
-- who says so.
create or replace function mod_stock.receive(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  return kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'receipt', 'accounts', mod_stock.accounts(),
    'location', m ->> 'location', 'supplier', m ->> 'supplier', 'delivery_ref', m ->> 'delivery_ref', 'again', m ->> 'again',
    'lines', m -> 'lines')) - 'document_id';
end;
$$;
