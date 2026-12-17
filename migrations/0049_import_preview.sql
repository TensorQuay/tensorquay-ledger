-- M7, task 6c: an import's preview (design m7-shared-services.md, "Task 6c in detail").
--
-- What a preview found is not kept: it is worked out again, from the batch and the record, whenever it is asked. The
-- batch keeps that it was previewed, with which mapping, and the event of its last preview.

alter table control.import_batch
  add column previewed_event_id uuid,
  add foreign key (business_id, previewed_event_id) references kernel.event (business_id, id) deferrable initially deferred;

-- The rows of a page, each with what the batch and the record say about it:
-- - first_row: the first row of the batch with the same key, when it is an earlier one (keys compared whatever their
--   case, as the business keeps its codes);
-- - record: the key as the business holds it (a party's code, a variant's SKU);
-- - item_held: the item's code as the business holds it (an items file);
-- - item_row, item_cells: the row that adds the item, when it is an earlier row: the first row of its code that has
--   a key, is the first of its key, and whose key the business does not hold;
-- - done: an event holds the row's key. The keys of the page are given, in order, by the gate, which makes them.
--
-- r: {batch, after, limit, key_column | key_fixed, item_column | item_fixed, keys}. A column is numbered from 1.
--
-- A definer function: whether a code is taken is true for the whole business, beyond the caller's reach, as the
-- command's own refusal is. It reads; it writes nothing.
create function control.import_page(r jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := r ->> 'batch';
  after integer := (r ->> 'after')::integer;
  lim integer := (r ->> 'limit')::integer;
  key_column integer := (r ->> 'key_column')::integer;
  key_fixed text := r ->> 'key_fixed';
  item_column integer := (r ->> 'item_column')::integer;
  item_fixed text := r ->> 'item_fixed';
  keys jsonb := coalesce(r -> 'keys', '[]'::jsonb);
  batch control.import_batch;
  page jsonb;
begin
  select i.* into batch from control.import_batch i where i.business_id = b and i.code = code;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no import batch %s', coalesce(code, '(none)')));
  end if;
  with every as (
    select x.row_no, x.cells,
           pg_catalog.upper(nullif(pg_catalog.btrim(coalesce(case when key_column is null then key_fixed
                                                                  else x.cells ->> (key_column - 1) end, '')), '')) as k,
           pg_catalog.upper(nullif(pg_catalog.btrim(coalesce(case when item_column is null then item_fixed
                                                                  else x.cells ->> (item_column - 1) end, '')), '')) as i
      from control.import_row x
     where x.business_id = b and x.batch_code = code
  ), firsts as (
    select e.*, pg_catalog.min(e.row_no) over (partition by e.k) as first_of_key from every e
  ), held as (
    -- the record is looked up for the page's rows, and for every row of an items file: the row that adds an item
    -- is the first of its code whose key the business does not hold
    select f.*,
           case when f.k is null or not (batch.kind = 'items' or (f.row_no > after and f.row_no <= after + lim))
                  then null
                when batch.kind = 'parties'
                  then (select p.code from kernel.party p where p.business_id = b and pg_catalog.upper(p.code) = f.k)
                when batch.kind = 'items'
                  then (select v.sku from kernel.item_variant v
                         where v.business_id = b and pg_catalog.upper(v.sku) = f.k)
           end as record
      from firsts f
  ), adders as (
    select h.i, pg_catalog.min(h.row_no) as item_row
      from held h
     where batch.kind = 'items' and h.i is not null and h.k is not null and h.first_of_key = h.row_no
       and h.record is null
     group by h.i
  )
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'row', h.row_no,
           'cells', h.cells,
           'done', exists (select 1 from kernel.event ev
                            where ev.business_id = b and ev.idempotency_key = keys ->> (h.row_no - after - 1)),
           'first_row', case when h.k is not null and h.first_of_key < h.row_no then h.first_of_key end,
           'record', h.record,
           'item_held', case when batch.kind = 'items' and h.i is not null
                             then (select it.code from kernel.item it
                                    where it.business_id = b and pg_catalog.upper(it.code) = h.i) end,
           'item_row', case when a.item_row < h.row_no then a.item_row end,
           'item_cells', case when a.item_row < h.row_no
                              then (select y.cells from control.import_row y
                                     where y.business_id = b and y.batch_code = code and y.row_no = a.item_row) end)
         order by h.row_no), '[]'::jsonb)
    into page
    from held h
    left join adders a on a.i = h.i
   where h.row_no > after and h.row_no <= after + lim;
  return page;
end;
$$;

-- import.preview: the batch is previewed, once the last row has been looked at with its mapping. A batch that is
-- mapped or previewed may be; one with no mapping yet, applied or cancelled may not. A page that does not reach the
-- last row marks nothing; a mapping that is not the one the rows were looked at with is a conflict.
create function control.preview_import(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'batch';
  after integer := coalesce((r ->> 'after')::integer, 0);
  lim integer := coalesce((r ->> 'limit')::integer, 1000);
  seen text := r ->> 'mapping_digest';
  batch control.import_batch;
begin
  select i.* into batch from control.import_batch i where i.business_id = b and i.code = code for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no import batch %s', coalesce(code, '(none)')));
  end if;
  if batch.state not in ('mapped', 'previewed') then
    perform kernel.invalid(pg_catalog.format('the batch %s is %s: %s', code, pg_catalog.replace(batch.state, '_', ' '),
      case when batch.state in ('uploading', 'uploaded') then 'it has no mapping yet: map it first'
           else 'it is not previewed' end));
  end if;
  -- a page's own form (after not below 0, limit from 1 to 1000) is checked by the command before this; whether it
  -- is within the batch is the batch's to say
  if after >= batch.total_rows then
    perform kernel.invalid(pg_catalog.format('after: %s: the batch %s has %s rows', after, code, batch.total_rows));
  end if;
  if after + lim < batch.total_rows then
    perform kernel.invalid(pg_catalog.format(
      'a preview marks its batch when it looks at the last row: this page ends at row %s of %s', after + lim,
      batch.total_rows));
  end if;
  if seen is not null and seen is distinct from batch.mapping_digest then
    perform kernel.conflict('import.mapping-changed', pg_catalog.jsonb_build_object('batch', code),
      pg_catalog.format('the mapping of %s changed while it was previewed: preview it again', code));
  end if;
  update control.import_batch i
     set state = 'previewed',
         previewed_event_id = ev
   where i.business_id = b and i.code = code
  returning * into batch;
  return pg_catalog.jsonb_build_object('batch', code, 'kind', batch.kind, 'state', batch.state,
                                       'mapping_digest', batch.mapping_digest, 'total_rows', batch.total_rows);
end;
$$;

grant execute on function control.import_page(jsonb) to ledger_app;
grant execute on function control.preview_import(jsonb) to ledger_app;
