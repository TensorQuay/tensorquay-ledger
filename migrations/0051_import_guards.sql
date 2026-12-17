-- M7, task 6e: what guards an import (design m7-shared-services.md, "Task 6e in detail").

-- import.cancel: a batch none of whose rows is applied yet is cancelled, and every step after refuses it. A batch
-- applied or partly applied holds rows that are events now: it is refused, saying so; each row is reversed as any
-- event is.
create function control.cancel_import(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := r ->> 'batch';
  batch control.import_batch;
  was text;
begin
  select i.* into batch from control.import_batch i where i.business_id = b and i.code = code for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no import batch %s', coalesce(code, '(none)')));
  end if;
  if batch.state not in ('uploading', 'uploaded', 'mapped', 'previewed') then
    perform kernel.invalid(pg_catalog.format('the batch %s is %s: %s', code, pg_catalog.replace(batch.state, '_', ' '),
      case when batch.state = 'cancelled' then 'it is cancelled already'
           else 'its rows are events now: reverse them, each as any event' end));
  end if;
  was := batch.state;
  update control.import_batch i set state = 'cancelled' where i.business_id = b and i.code = code
  returning * into batch;
  return pg_catalog.jsonb_build_object('batch', code, 'kind', batch.kind, 'state', batch.state, 'was', was);
end;
$$;

grant execute on function control.cancel_import(jsonb) to ledger_app;

-- import.apply: the outcome of each row of a page, as the gate planned it in this transaction, after the service ran
-- the rows' commands. A row recorded as applied keeps the event that makes it done; every other row keeps none: the
-- table's own check refuses an applied row without an event, and its key an event that is not there.
-- The last page decides the batch: applied when every row is applied or skipped, else partly applied. A batch that is
-- previewed, partly applied or applied may be (task 6e: applied again, every row is done and nothing is run); one
-- with no mapping, mapped but not previewed, or cancelled may not.
-- r: {batch, after, limit, mapping_digest?, rows: [{row, outcome, event?}]}.
create or replace function control.apply_import(r jsonb) returns jsonb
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
  if batch.state not in ('previewed', 'partly_applied', 'applied') then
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
