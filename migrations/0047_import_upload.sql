-- M7, task 6a: an import's upload (design m7-shared-services.md, "Task 6 in detail").
--
-- The service never sees a file: tql reads it on the person's machine and sends its rows, in parts. A batch keeps the
-- file's name and SHA-512 (decision 0009), its header row and each row as the texts it was. Never the file.

create table control.import_batch (
  business_id       uuid not null references foundation.business (id),
  code              text not null check (code ~ '^IMP-[0-9]{6,}$'),
  kind              text not null check (kind in ('parties', 'items', 'opening_balances')),
  -- the file's own name, without its folders
  file_name         text not null check (pg_catalog.length(pg_catalog.btrim(file_name)) between 1 and 255
                                         and file_name !~ '[/\\]'),
  file_digest       text not null,
  hash_alg          text not null default 'sha512' check (hash_alg in ('sha512')),
  headers           jsonb not null check (pg_catalog.jsonb_typeof(headers) = 'array'
                                          and pg_catalog.jsonb_array_length(headers) between 1 and 200),
  total_rows        integer not null check (total_rows between 1 and 100000),
  state             text not null default 'uploading'
                    check (state in ('uploading', 'uploaded', 'mapped', 'previewed', 'applied', 'partly_applied',
                                     'cancelled')),
  uploaded_by       uuid not null,
  uploaded_at       timestamptz not null default pg_catalog.clock_timestamp(),
  created_event_id  uuid not null,
  primary key (business_id, code),
  check (hash_alg = 'sha512' and file_digest ~ '^[0-9a-f]{128}$'),
  foreign key (business_id, uploaded_by) references foundation.actor (business_id, id),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id) deferrable initially deferred
);

create table control.import_row (
  business_id  uuid not null,
  batch_code   text not null,
  row_no       integer not null check (row_no >= 1),
  -- the texts of the row, one for each header
  cells        jsonb not null check (pg_catalog.jsonb_typeof(cells) = 'array'),
  primary key (business_id, batch_code, row_no),
  foreign key (business_id, batch_code) references control.import_batch (business_id, code)
);

-- import.upload: a part of a file. The first part makes the batch; a further part names it. A row is kept once: a
-- part that holds a row twice, a row the batch already holds, or a row beyond the file's rows keeps nothing. The
-- batch is uploaded when rows 1 to total_rows are all there.
create function control.upload_import(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  actor uuid := nullif(pg_catalog.current_setting('ledger.actor_id', true), '')::uuid;
  batch control.import_batch;
  code text := r ->> 'batch';
  columns integer;
  bad record;
  n bigint;
  rows_held integer;
begin
  if pg_catalog.jsonb_typeof(r -> 'rows') is distinct from 'array' or pg_catalog.jsonb_array_length(r -> 'rows') = 0 then
    perform kernel.invalid('an upload carries rows');
  end if;
  if code is null then
    if pg_catalog.jsonb_typeof(r -> 'headers') is distinct from 'array'
       or not exists (select 1 from pg_catalog.jsonb_array_elements_text(r -> 'headers') h where pg_catalog.btrim(h) <> '') then
      perform kernel.invalid('the header row has no name in it: a file''s first row names its columns');
    end if;
    -- one numbering at a time per business: no gap, no number twice
    perform pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended(b::text || '|IMP', 0));
    select coalesce(pg_catalog.max(pg_catalog.substr(i.code, 5)::bigint), 0) + 1 into n
      from control.import_batch i where i.business_id = b;
    code := 'IMP-' || pg_catalog.lpad(n::text, 6, '0');
    insert into control.import_batch (business_id, code, kind, file_name, file_digest, headers, total_rows, uploaded_by,
                                      created_event_id)
    values (b, code, r ->> 'kind', r ->> 'file_name', r ->> 'file_digest', r -> 'headers', (r ->> 'total_rows')::integer,
            actor, ev)
    returning * into batch;
  else
    select i.* into batch from control.import_batch i where i.business_id = b and i.code = code for update;
    if not found then
      perform kernel.invalid(pg_catalog.format('there is no import batch %s', code));
    end if;
    if batch.uploaded_by is distinct from actor then
      perform kernel.forbid(pg_catalog.format('the batch %s is %s''s: a further part is its uploader''s', code,
        (select a.code from foundation.actor a where a.business_id = b and a.id = batch.uploaded_by)));
    end if;
    if batch.state <> 'uploading' then
      perform kernel.invalid(pg_catalog.format('the batch %s is %s: it takes no further part', code,
        pg_catalog.replace(batch.state, '_', ' ')));
    end if;
  end if;
  columns := pg_catalog.jsonb_array_length(batch.headers);

  -- the part, checked whole before any of it is kept
  select x.n, x.width into bad
    from (select (e ->> 'n')::bigint as n, pg_catalog.jsonb_array_length(e -> 'cells') as width
            from pg_catalog.jsonb_array_elements(r -> 'rows') e) x
   where x.n < 1 or x.n > batch.total_rows or x.width <> columns
   order by x.n limit 1;
  if found then
    if bad.n < 1 then
      perform kernel.invalid(pg_catalog.format('row %s: the rows of a file are numbered from 1', bad.n));
    elsif bad.n > batch.total_rows then
      perform kernel.invalid(pg_catalog.format('row %s is beyond the file''s %s rows', bad.n, batch.total_rows));
    end if;
    perform kernel.invalid(pg_catalog.format('row %s has %s values and the header has %s columns', bad.n, bad.width,
                                             columns));
  end if;
  select (e ->> 'n')::bigint into n from pg_catalog.jsonb_array_elements(r -> 'rows') e
   group by 1 having pg_catalog.count(*) > 1 order by 1 limit 1;
  if found then
    perform kernel.invalid(pg_catalog.format('row %s is twice in this part', n));
  end if;
  select i.row_no into n from control.import_row i
   where i.business_id = b and i.batch_code = code
     and i.row_no in (select (e ->> 'n')::integer from pg_catalog.jsonb_array_elements(r -> 'rows') e)
   order by 1 limit 1;
  if found then
    perform kernel.invalid(pg_catalog.format('row %s is already in the batch %s', n, code));
  end if;

  insert into control.import_row (business_id, batch_code, row_no, cells)
  select b, code, (e ->> 'n')::integer, e -> 'cells' from pg_catalog.jsonb_array_elements(r -> 'rows') e;
  select pg_catalog.count(*) into rows_held from control.import_row i where i.business_id = b and i.batch_code = code;
  if rows_held = batch.total_rows then
    update control.import_batch i set state = 'uploaded' where i.business_id = b and i.code = code
    returning * into batch;
  end if;
  return pg_catalog.jsonb_build_object('batch', code, 'state', batch.state, 'rows_held', rows_held,
                                       'total_rows', batch.total_rows);
end;
$$;

grant execute on function control.upload_import(jsonb) to ledger_app;
