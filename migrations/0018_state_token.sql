-- 0018: the state token (milestone M4, task 3; docs/design/m4-gate-tql.md, section 6.1; decision 0007).
--
-- A command's handler names what its outcome depends on: balances, records, documents. This reads their versions in
-- the command's own transaction, under the locks the kernel's writers take, in the kernel's own order (balances by
-- account, then variant, currency and party, as kernel.write_entry locks them; then records, then documents), so that
-- nothing can change between the check of a token and the write. A balance or a record that does not exist yet has
-- version 0. The service role may call it; it writes nothing.
--
-- reads: {"balances": [{"key", "account", "sku"?, "currency"?, "party"?}], "records": [{"key", "kind", "code"}],
--         "documents": [{"key", "number"}]}
-- returns {key: version}

create function kernel.lock_versions(reads jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  out jsonb := '{}'::jsonb;
  r record;
  v bigint;
begin
  if b is null then
    perform kernel.refuse('session.no-business', '{}'::jsonb, 'no business is set for this transaction');
  end if;
  for r in
    select e.value ->> 'key' as key, a.id as account_id, x.id as variant_id,
           upper(e.value ->> 'currency') as currency, p.id as party_id
      from pg_catalog.jsonb_array_elements(coalesce(reads -> 'balances', '[]'::jsonb)) e
      left join kernel.account a on a.business_id = b and upper(a.code) = upper(e.value ->> 'account')
      left join kernel.item_variant x on x.business_id = b and x.sku = e.value ->> 'sku'
      left join kernel.party p on p.business_id = b and upper(p.code) = upper(e.value ->> 'party')
     order by a.id, x.id nulls first, upper(e.value ->> 'currency') nulls first, p.id nulls first
  loop
    v := null;
    if r.account_id is not null then
      select k.version into v from kernel.balance k
       where k.business_id = b and k.account_id = r.account_id and k.variant_id is not distinct from r.variant_id
         and k.currency is not distinct from r.currency and k.party_id is not distinct from r.party_id
         for update;
    end if;
    out := out || pg_catalog.jsonb_build_object(r.key, coalesce(v, 0));
  end loop;
  for r in
    select e.value ->> 'key' as key, e.value ->> 'kind' as kind, e.value ->> 'code' as code
      from pg_catalog.jsonb_array_elements(coalesce(reads -> 'records', '[]'::jsonb)) e
     order by e.value ->> 'kind', upper(e.value ->> 'code')
  loop
    v := null;
    if r.kind = 'party' then
      perform 1 from kernel.party p where p.business_id = b and upper(p.code) = upper(r.code) for update;
      select pg_catalog.max(pv.version) into v from kernel.party_version pv
        join kernel.party p on p.business_id = pv.business_id and p.id = pv.party_id
       where p.business_id = b and upper(p.code) = upper(r.code);
    elsif r.kind = 'item' then
      perform 1 from kernel.item i where i.business_id = b and upper(i.code) = upper(r.code) for update;
      select pg_catalog.max(iv.version) into v from kernel.item_version iv
        join kernel.item i on i.business_id = iv.business_id and i.id = iv.item_id
       where i.business_id = b and upper(i.code) = upper(r.code);
    end if;
    out := out || pg_catalog.jsonb_build_object(r.key, coalesce(v, 0));
  end loop;
  for r in
    select e.value ->> 'key' as key, e.value ->> 'number' as number
      from pg_catalog.jsonb_array_elements(coalesce(reads -> 'documents', '[]'::jsonb)) e
     order by e.value ->> 'number'
  loop
    perform 1 from kernel.document d where d.business_id = b and d.number = r.number for update;
    select pg_catalog.count(*) into v from kernel.document_status s
      join kernel.document d on d.business_id = s.business_id and d.id = s.document_id
     where d.business_id = b and d.number = r.number;
    out := out || pg_catalog.jsonb_build_object(r.key, coalesce(v, 0));
  end loop;
  return out;
end
$$;
revoke all on function kernel.lock_versions(jsonb) from public;
grant execute on function kernel.lock_versions(jsonb) to ledger_app;
