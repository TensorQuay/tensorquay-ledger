-- What a paper is never drawn without, and what the tax is called on it (milestone M8, task 7b; after 0061). A country's template names
-- the fields of its header that its title promises: a tax invoice without the customer's address would look finished and not be one.

alter table control.template
  add column requires jsonb not null default '[]',
  add column tax_name text check (pg_catalog.length(tax_name) between 1 and 40);

-- 0061's, with the two.
create or replace function control.define_template(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := d ->> 'code';
  doc_types text[];
  missing text;
begin
  select pg_catalog.array_agg(t) into doc_types from pg_catalog.jsonb_array_elements_text(d -> 'doc_types') t;
  select pg_catalog.string_agg(t, ', ') into missing from pg_catalog.unnest(doc_types) t
   where not exists (select 1 from kernel.numbering x where x.business_id = b and x.doc_type = t);
  if missing is not null then
    perform kernel.invalid(pg_catalog.format('template %s: %s is not a document type of the business', code, missing));
  end if;
  insert into control.template (business_id, code, doc_types, condition, ord, title, header, columns, totals, lines_text,
                                requires, tax_name)
  values (b, code, doc_types, coalesce(d ->> 'condition', 'true'), coalesce((d ->> 'order')::integer, 1), d ->> 'title',
          coalesce(d -> 'header', '[]'), coalesce(d -> 'columns', '[]'), coalesce(d -> 'totals', '[]'),
          coalesce(d -> 'text', '[]'), coalesce(d -> 'requires', '[]'), d ->> 'tax_name')
  on conflict on constraint template_pkey do update
    set doc_types = excluded.doc_types, condition = excluded.condition, ord = excluded.ord, title = excluded.title,
        header = excluded.header, columns = excluded.columns, totals = excluded.totals, lines_text = excluded.lines_text,
        requires = excluded.requires, tax_name = excluded.tax_name;
  return pg_catalog.jsonb_build_object('code', code);
end;
$$;
