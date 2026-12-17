-- M7, task 6d: an import's apply (design m7-shared-services.md, "Task 6d in detail").
--
-- Each row is applied by its own command, by the service, as the person; this migration keeps what came of it. A row
-- keeps its outcome and the event it became, so a fix to the mapping (another digest, other keys) leaves the rows
-- applied before as they are.

alter table control.import_row
  add column outcome   text check (outcome is null or outcome in ('applied', 'skipped', 'held', 'failed')),
  add column event_id  uuid,
  add check ((event_id is not null) = (outcome is not distinct from 'applied')),
  add foreign key (business_id, event_id) references kernel.event (business_id, id) deferrable initially deferred;

alter table control.import_batch
  add column applied_counts    jsonb check (applied_counts is null or pg_catalog.jsonb_typeof(applied_counts) = 'object'),
  add column applied_event_id  uuid,
  add foreign key (business_id, applied_event_id) references kernel.event (business_id, id)
    deferrable initially deferred;

-- The rows of a page, each with what the batch and the record say about it:
-- - first_row: the first row of the batch with the same key, when it is an earlier one (keys compared whatever their
--   case, as the business keeps its codes);
-- - record: the key as the business holds it (a party's code, a variant's SKU);
-- - item_held: the item's code as the business holds it (an items file);
-- - item_row, item_cells: the row that adds the item, when it is an earlier row: the first row of its code that has
--   a key, is the first of its key, and whose key the business does not hold;
-- - done, and the event that makes it so (task 6d): the row's own event, kept when it was applied; else an event under
--   the row's key that is not a request for approval; else, for a request under its key that was committed, the
--   event of the approval. The keys of the page are given, in order, by the gate, which makes them;
-- - held: the number of a request for approval under the row's key, while it is pending.
--
-- r: {batch, after, limit, key_column | key_fixed, item_column | item_fixed, keys}. A column is numbered from 1.
--
-- A definer function: whether a code is taken is true for the whole business, beyond the caller's reach, as the
-- command's own refusal is. It reads; it writes nothing.
create or replace function control.import_page(r jsonb) returns jsonb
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
    select x.row_no, x.cells, x.event_id,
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
           'done', coalesce(h.event_id, case when k.command <> 'approval.request' then k.id end,
                            case when p.status = 'committed' then p.decided_event_id end) is not null,
           'event', coalesce(h.event_id, case when k.command <> 'approval.request' then k.id end,
                             case when p.status = 'committed' then p.decided_event_id end),
           'held', case when p.status = 'pending' then p.number end,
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
    -- the event under the row's key, and the request for approval it is, if it is one
    left join lateral (select ev.id, ev.command from kernel.event ev
                        where ev.business_id = b and ev.idempotency_key = keys ->> (h.row_no - after - 1)) k on true
    left join lateral (select q.number, q.status, q.decided_event_id from control.pending_command q
                        where q.business_id = b and q.request_event_id = k.id and k.command = 'approval.request') p on true
   where h.row_no > after and h.row_no <= after + lim;
  return page;
end;
$$;

-- import.map: the batch takes a mapping and is mapped. A batch that is uploaded, mapped, previewed or partly applied
-- takes one (task 6d: a fix to the mapping after some rows failed); one still uploading, applied or cancelled does not.
-- The rows applied before keep their events. The digest is the SHA-512 of the mapping as it is written here,
-- keys in order (decision 0009): the same mapping said another way has the same digest.
create or replace function control.map_import(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := r ->> 'batch';
  mapping jsonb := r -> 'mapping';
  batch control.import_batch;
begin
  select i.* into batch from control.import_batch i where i.business_id = b and i.code = code for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no import batch %s', coalesce(code, '(none)')));
  end if;
  if batch.state not in ('uploaded', 'mapped', 'previewed', 'partly_applied') then
    perform kernel.invalid(pg_catalog.format('the batch %s is %s: it takes no mapping', code,
      pg_catalog.replace(batch.state, '_', ' ')));
  end if;
  if mapping is null or pg_catalog.jsonb_typeof(mapping) <> 'object'
     or pg_catalog.jsonb_typeof(mapping -> 'columns') is distinct from 'object' then
    perform kernel.invalid('a mapping names the columns it maps');
  end if;
  update control.import_batch i
     set mapping = mapping,
         mapping_digest = pg_catalog.encode(pg_catalog.sha512(pg_catalog.convert_to(mapping::text, 'UTF8')), 'hex'),
         mapping_alg = 'sha512',
         state = 'mapped',
         mapped_event_id = ev
   where i.business_id = b and i.code = code
  returning * into batch;
  return pg_catalog.jsonb_build_object('batch', code, 'kind', batch.kind, 'state', batch.state,
                                       'mapping', batch.mapping, 'mapping_digest', batch.mapping_digest);
end;
$$;

-- import.apply: the outcome of each row of a page, as the gate planned it in this transaction, after the service ran
-- the rows' commands. A row recorded as applied keeps the event that makes it done; every other row keeps none: the
-- table's own check refuses an applied row without an event, and its key an event that is not there.
-- The last page decides the batch: applied when every row is applied or skipped, else partly applied. A batch that is
-- previewed or partly applied may be; one with no mapping, mapped but not previewed, applied or cancelled may not.
-- r: {batch, after, limit, mapping_digest?, rows: [{row, outcome, event?}]}.
create function control.apply_import(r jsonb) returns jsonb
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
  one jsonb;
  outcome text;
  page jsonb := '{"applied": 0, "skipped": 0, "held": 0, "failed": 0}';
  whole jsonb;
  last boolean;
begin
  select i.* into batch from control.import_batch i where i.business_id = b and i.code = code for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no import batch %s', coalesce(code, '(none)')));
  end if;
  if batch.state not in ('previewed', 'partly_applied') then
    perform kernel.invalid(pg_catalog.format('the batch %s is %s: %s', code, pg_catalog.replace(batch.state, '_', ' '),
      case when batch.state in ('uploading', 'uploaded') then 'it has no mapping yet: map it first'
           when batch.state = 'mapped' then 'it is not previewed: preview it first'
           else 'it is not applied again' end));
  end if;
  if after >= batch.total_rows then
    perform kernel.invalid(pg_catalog.format('after: %s: the batch %s has %s rows', after, code, batch.total_rows));
  end if;
  if seen is not null and seen is distinct from batch.mapping_digest then
    perform kernel.conflict('import.mapping-changed', pg_catalog.jsonb_build_object('batch', code),
      pg_catalog.format('the mapping of %s changed since it was previewed: preview it again', code));
  end if;
  for one in select * from pg_catalog.jsonb_array_elements(coalesce(r -> 'rows', '[]'::jsonb)) loop
    outcome := one ->> 'outcome';
    update control.import_row x
       set outcome = outcome,
           event_id = case when outcome = 'applied' then (one ->> 'event')::uuid end
     where x.business_id = b and x.batch_code = code and x.row_no = (one ->> 'row')::integer;
    page := pg_catalog.jsonb_set(page, array[outcome], pg_catalog.to_jsonb((page ->> outcome)::integer + 1));
  end loop;
  last := after + lim >= batch.total_rows;
  if last then
    select pg_catalog.jsonb_build_object(
             'applied', pg_catalog.count(*) filter (where x.outcome = 'applied'),
             'skipped', pg_catalog.count(*) filter (where x.outcome = 'skipped'),
             'held', pg_catalog.count(*) filter (where x.outcome = 'held'),
             'failed', pg_catalog.count(*) filter (where x.outcome = 'failed'))
      into whole
      from control.import_row x where x.business_id = b and x.batch_code = code;
    update control.import_batch i
       set state = case when not exists (select 1 from control.import_row x
                                          where x.business_id = b and x.batch_code = code
                                            and x.outcome is distinct from 'applied'
                                            and x.outcome is distinct from 'skipped')
                        then 'applied' else 'partly_applied' end,
           applied_counts = whole,
           applied_event_id = ev
     where i.business_id = b and i.code = code
    returning * into batch;
  end if;
  return pg_catalog.jsonb_build_object('batch', code, 'kind', batch.kind, 'state', batch.state,
                                       'mapping_digest', batch.mapping_digest, 'total_rows', batch.total_rows,
                                       'from', after + 1, 'through', least(after + lim, batch.total_rows),
                                       'counts', page);
end;
$$;

grant execute on function control.apply_import(jsonb) to ledger_app;
