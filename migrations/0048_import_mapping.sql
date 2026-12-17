-- M7, task 6b: an import's mapping (design m7-shared-services.md, "Task 6b in detail").
--
-- A mapping says which field each column fills, the values every row takes, and what apply does with a code the
-- business already holds. The gate checks it against the fields
-- of the record and the columns' values before it calls control.map_import. The mapping kept is the whole of it, the
-- proposal resolved: what apply will use, whatever the dictionary proposes later.

alter table control.import_batch
  add column mapping          jsonb check (mapping is null or pg_catalog.jsonb_typeof(mapping) = 'object'),
  add column mapping_digest   text,
  add column mapping_alg      text check (mapping_alg is null or mapping_alg in ('sha512')),
  add column mapped_event_id  uuid,
  add check ((mapping is null) = (mapping_digest is null) and (mapping is null) = (mapping_alg is null)),
  add check (mapping_digest is null or mapping_digest ~ '^[0-9a-f]{128}$'),
  add foreign key (business_id, mapped_event_id) references kernel.event (business_id, id) deferrable initially deferred;

-- import.map: the batch takes a mapping and is mapped. A batch that is uploaded, mapped or previewed takes one; one
-- still uploading, applied or cancelled does not. The digest is the SHA-512 of the mapping as it is written here,
-- keys in order (decision 0009): the same mapping said another way has the same digest.
create function control.map_import(r jsonb) returns jsonb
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
  if batch.state not in ('uploaded', 'mapped', 'previewed') then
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

grant execute on function control.map_import(jsonb) to ledger_app;
