-- What the sales module prints of its own documents (milestone M8, task 7b; design `m8-shop-track.md`, section 28.4): when
-- an invoice is due, and how a sale was paid, as it was recorded. A template names them `sales.due_on` and `sales.paid`. Of a
-- document the module keeps nothing of, null. An exchange's sale was paid with goods too: it says nothing of it.
create function mod_sales.printed(number text) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.jsonb_build_object(
    'sales.due_on', (
      select pg_catalog.to_char(i.due_on, 'YYYY-MM-DD')
        from kernel.document d
        join mod_sales.invoice i on i.business_id = d.business_id and i.document_id = d.id
       where d.business_id = foundation.current_business() and d.number = $1),
    'sales.paid', (
      select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('label', p.pay ->> 'method',
               'amount_minor', pg_catalog.round((p.pay ->> 'amount')::numeric * 100)::bigint) order by p.n)
        from kernel.document d
        join kernel.document_status s on s.business_id = d.business_id and s.document_id = d.id and s.seq = 1
        join kernel.event e on e.business_id = s.business_id and e.id = s.event_id and e.command = 'sale.record'
       cross join lateral pg_catalog.jsonb_array_elements(e.inputs -> 'payments') with ordinality p (pay, n)
       where d.business_id = foundation.current_business() and d.number = $1))
$$;
revoke all on function mod_sales.printed(text) from public;
grant execute on function mod_sales.printed(text) to ledger_app;
