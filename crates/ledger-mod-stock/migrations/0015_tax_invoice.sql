-- The supplier's tax invoice of a receipt (milestone M8, task 7a; core migration 0111 keeps it): said with the goods, or later by `stock.invoice`.

-- What `stock.receive` calls: mod_stock.receive, which stays as it is, and then the invoice where it is named.
create function mod_stock.receive_invoiced(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  done jsonb;
begin
  if (m ->> 'invoice' is null) <> (m ->> 'invoiced_on' is null) then
    perform kernel.invalid('invoice and invoiced_on go together: the number and the day of the supplier''s tax invoice');
  end if;
  done := mod_stock.receive(m);
  if m ->> 'invoice' is null then
    return done;
  end if;
  return done || kernel.invoice_of_receipt((kernel.stock_document('stock_receipt', done ->> 'document')).id, m ->> 'invoice',
                                           (m ->> 'invoiced_on')::date);
end;
$$;

create function mod_stock.invoice(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  d kernel.document := mod_stock.document_named('stock_receipt', m ->> 'receipt');
begin
  return pg_catalog.jsonb_build_object('document', d.number)
         || kernel.invoice_of_receipt(d.id, m ->> 'invoice', (m ->> 'invoiced_on')::date);
end;
$$;

-- Where `stock.invoice` lands: where the goods came. A receipt out of reach lands nowhere, and the command itself says that there is none.
create function mod_stock.receipt_lands(m jsonb) returns text[]
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  return array[(mod_stock.document_named('stock_receipt', m ->> 'receipt')).org_unit_id::text];
exception when others then
  return '{}';
end;
$$;

grant execute on function mod_stock.receive_invoiced(jsonb), mod_stock.invoice(jsonb), mod_stock.receipt_lands(jsonb) to ledger_app;
