-- The first day's shelf of a shop that gives its goods no SKU (milestone M8, after section 31; design m8-shop-track.md, section 32).
--
-- The articles of a file whose rows are named by handle and values (kernel.article_key): ours by that name, which the product file left; for
-- a shop that had its articles before, by the SKU, when it stands on this one article of the file alone. A code Ledger made is no SKU of
-- the platform's. m: {source, batch, named_by: [columns], sku: column, names: [..]}, answered in order, null for what nobody knows.
create function mod_stock.skus_of(m jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with said as materialized (
    -- a row whose cells are gone keeps its article's name and its SKU
    select distinct pg_catalog.upper(case when r.cells is null then r.key else kernel.article_key(r.cells, m -> 'named_by') end) as name,
           pg_catalog.upper(nullif(pg_catalog.btrim(case when r.cells is null then r.item else r.cells ->> ((m ->> 'sku')::int - 1) end), '')) as sku
      from control.import_row r
     where r.business_id = foundation.current_business() and r.batch_code = m ->> 'batch'
  ), alone as (
    select pg_catalog.min(s.name) as name, s.sku from said s
     where s.sku is not null and s.name is not null group by s.sku having pg_catalog.count(*) = 1
  )
  select coalesce(pg_catalog.jsonb_agg(coalesce(
           (select v.sku from kernel.external_id x join kernel.item_variant v on v.business_id = x.business_id and v.id = x.record_id
             where x.business_id = foundation.current_business() and x.source = (m ->> 'source') || '.variant'
               and pg_catalog.upper(x.external_id) = pg_catalog.upper(n.name) and x.record_type = 'variant'
             order by (x.external_id = n.name) desc limit 1),
           (select pg_catalog.min(v.sku) from alone a join kernel.item_variant v on v.business_id = foundation.current_business()
                                                                             and pg_catalog.upper(v.sku) = a.sku
             where a.name = pg_catalog.upper(n.name)
               and not exists (select 1 from kernel.external_id k where k.business_id = v.business_id and k.record_id = v.id
                                  and k.record_type = 'variant' and k.source like '%.made')))
           order by n.place), '[]'::jsonb)
    from pg_catalog.jsonb_array_elements_text(m -> 'names') with ordinality n(name, place)
$$;
revoke all on function mod_stock.skus_of(jsonb) from public;
grant execute on function mod_stock.skus_of(jsonb) to ledger_app;
