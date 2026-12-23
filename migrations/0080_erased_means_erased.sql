-- Erased means erased (milestone M8, after 0079). A person erased with party.redact was still in the rows of the files they
-- were imported with, in requests held for approval, in follow-ups, in refusals kept under their keys, in tasks and in the
-- reasons of events.
--
-- - A file's rows live as long as they are needed: a row's cells go when its command is done, the others when the batch
--   ends. What stays: the batch, its digests and counts, and each row's key, outcome and event.
-- - import.close ends a batch partly applied. A batch nobody finished is ended by a nightly job (clear-imports).
-- - party.redact blanks what a person was known by wherever it still stands, says how much where, and says what the chain
--   covers and so must stay.
-- - An erased party stays erased.

-- ---------------------------------------------------------------- a file's rows

alter table control.import_row
  alter column cells drop not null,
  -- the row's key as the business writes it (a party's code, a SKU) and its item's code: they say what a row was
  add column key   text,
  add column item  text;

alter table control.import_batch drop constraint import_batch_state_check;
alter table control.import_batch add constraint import_batch_state_check
  check (state in ('uploading', 'uploaded', 'mapped', 'previewed', 'applied', 'partly_applied', 'cancelled', 'closed'));
alter table control.import_batch add column last_step_at timestamptz;
update control.import_batch i
   set last_step_at = coalesce((select pg_catalog.max(e.recorded_at) from kernel.event e
                                 where e.business_id = i.business_id
                                   and e.id in (i.created_event_id, i.mapped_event_id, i.previewed_event_id,
                                                i.applied_event_id)), i.uploaded_at);
alter table control.import_batch
  alter column last_step_at set not null,
  alter column last_step_at set default pg_catalog.clock_timestamp();

-- every step on a batch writes its row: that is its last step. Blanking a name in it is none.
create function control.import_steps() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if pg_catalog.current_setting('ledger.redacting', true) is distinct from 'yes' then
    new.last_step_at := pg_catalog.clock_timestamp();
  end if;
  return new;
end;
$$;
create trigger import_steps before update on control.import_batch for each row execute function control.import_steps();

-- the batches there are: what is done keeps its key and loses its cells; one nobody finished is left to the job
update control.import_row x
   set key = pg_catalog.upper(nullif(pg_catalog.btrim(coalesce(x.cells ->> (k.place - 1), k.fixed, '')), '')),
       item = pg_catalog.upper(nullif(pg_catalog.btrim(coalesce(x.cells ->> (k.item_place - 1), k.item_fixed, '')), '')),
       cells = null
  from (select i.business_id, i.code, i.state,
               (select c.key::integer from pg_catalog.jsonb_each_text(i.mapping -> 'columns') c
                 where c.value = case when i.kind = 'items' then 'sku' else 'code' end limit 1) as place,
               i.mapping -> 'fixed' ->> case when i.kind = 'items' then 'sku' else 'code' end as fixed,
               (select c.key::integer from pg_catalog.jsonb_each_text(i.mapping -> 'columns') c
                 where i.kind = 'items' and c.value = 'code' limit 1) as item_place,
               case when i.kind = 'items' then i.mapping -> 'fixed' ->> 'code' end as item_fixed
          from control.import_batch i) k
 where k.business_id = x.business_id and k.code = x.batch_code
   and (k.state in ('applied', 'cancelled') or (k.state = 'partly_applied' and x.outcome = 'applied'));

-- 0050's: each row's key and item's code too, also of a row whose cells are gone.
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
    -- a row whose cells are gone says its key and its item's code itself
    select x.row_no, x.cells, x.event_id,
           case when x.cells is null then x.key
                else pg_catalog.upper(nullif(pg_catalog.btrim(coalesce(case when key_column is null then key_fixed
                                                                  else x.cells ->> (key_column - 1) end, '')), '')) end as k,
           case when x.cells is null then x.item
                else pg_catalog.upper(nullif(pg_catalog.btrim(coalesce(case when item_column is null then item_fixed
                                                                  else x.cells ->> (item_column - 1) end, '')), '')) end as i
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
           'key', h.k,
           'item', h.i,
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

-- 0051's: its rows go with it.
create or replace function control.cancel_import(r jsonb) returns jsonb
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
           when batch.state = 'closed' then 'it is closed already'
           when batch.state = 'partly_applied' then 'its rows are events now: reverse them, each as any event; import.close '
                || 'ends it as it is'
           else 'its rows are events now: reverse them, each as any event' end));
  end if;
  was := batch.state;
  update control.import_batch i set state = 'cancelled' where i.business_id = b and i.code = code
  returning * into batch;
  update control.import_row x set cells = null -- cancelled: none of it is needed
   where x.business_id = b and x.batch_code = code and x.cells is not null;
  return pg_catalog.jsonb_build_object('batch', code, 'kind', batch.kind, 'state', batch.state, 'was', was);
end;
$$;


-- 0051's: a row done keeps its key and loses its cells; a batch applied whole keeps no cells.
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
           event_id = case when outcome = 'applied' then (one ->> 'event')::uuid end,
           -- what a row was, by its key, stays; what stood in it goes with its command done
           key = case when x.cells is null then x.key else one ->> 'key' end,
           item = case when x.cells is null then x.item else one ->> 'item' end,
           cells = case when outcome <> 'applied' then x.cells end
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
    -- the whole file is done: the rows that repeated others are not needed any more
    if batch.state = 'applied' then
      update control.import_row x set cells = null
       where x.business_id = b and x.batch_code = code and x.cells is not null;
    end if;
  else
    update control.import_batch i set applied_counts = i.applied_counts where i.business_id = b and i.code = code;
  end if;
  return pg_catalog.jsonb_build_object('batch', code, 'kind', batch.kind, 'state', batch.state,
                                       'mapping_digest', batch.mapping_digest, 'total_rows', batch.total_rows,
                                       'from', after + 1, 'through', least(after + lim, batch.total_rows),
                                       'counts', page);
end;
$$;

-- import.close: a batch partly applied is ended as it is. Its answer says what was left undone: rows that failed, and rows
-- that wait for approval, whose requests go on by themselves. r: {batch, rows: [{row, outcome, event?, key?, item?}]},
-- every row as the gate finds it now.
create function control.close_import(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := r ->> 'batch';
  batch control.import_batch;
  counts jsonb;
begin
  select i.* into batch from control.import_batch i where i.business_id = b and i.code = code for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no import batch %s', coalesce(code, '(none)')));
  end if;
  if batch.state <> 'partly_applied' then
    perform kernel.invalid(pg_catalog.format('the batch %s is %s: %s', code, pg_catalog.replace(batch.state, '_', ' '),
      case when batch.state = 'closed' then 'it is closed already'
           when batch.state = 'cancelled' then 'it is cancelled'
           when batch.state = 'applied' then 'every row of it is done'
           else 'none of it is applied: cancel it with import.cancel' end));
  end if;
  update control.import_row x
     set outcome = o ->> 'outcome', event_id = (o ->> 'event')::uuid,
         key = case when x.cells is null then x.key else o ->> 'key' end,
         item = case when x.cells is null then x.item else o ->> 'item' end,
         cells = null
    from pg_catalog.jsonb_array_elements(coalesce(r -> 'rows', '[]'::jsonb)) o
   where x.business_id = b and x.batch_code = code and x.row_no = (o ->> 'row')::integer;
  update control.import_row x set cells = null
   where x.business_id = b and x.batch_code = code and x.cells is not null;
  select pg_catalog.jsonb_build_object(
           'applied', pg_catalog.count(*) filter (where x.outcome = 'applied'),
           'skipped', pg_catalog.count(*) filter (where x.outcome = 'skipped'),
           'held', pg_catalog.count(*) filter (where x.outcome = 'held'),
           'failed', pg_catalog.count(*) filter (where x.outcome is null or x.outcome = 'failed'))
    into counts from control.import_row x where x.business_id = b and x.batch_code = code;
  update control.import_batch i set state = 'closed', applied_counts = counts where i.business_id = b and i.code = code;
  return pg_catalog.jsonb_build_object('batch', code, 'kind', batch.kind, 'state', 'closed', 'counts', counts,
    'left_undone', pg_catalog.jsonb_build_object('failed', counts -> 'failed', 'waiting', counts -> 'held'));
end;
$$;
revoke all on function control.close_import(jsonb) from public;
grant execute on function control.close_import(jsonb) to ledger_app;

-- The batches nobody has touched for so many days, oldest first, each with the command that ends it.
create function control.unfinished_imports(days integer) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('batch', i.code,
           'command', case when i.state = 'partly_applied' then 'import.close' else 'import.cancel' end)
           order by i.last_step_at, i.code), '[]'::jsonb)
    from control.import_batch i
   where i.business_id = foundation.current_business()
     and i.state in ('uploading', 'uploaded', 'mapped', 'previewed', 'partly_applied')
     and i.last_step_at <= pg_catalog.clock_timestamp() - pg_catalog.make_interval(days => $1)
$$;
revoke all on function control.unfinished_imports(integer) from public;
grant execute on function control.unfinished_imports(integer) to ledger_app;

-- the job's kind and the two commands it runs, for the businesses there are and for each one made from now on; after
-- business_ships_access_roles, by its name
create function control.ship_clear_imports() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into control.job_kind (business_id, kind, owner) values (new.id, 'clear-imports', 'core') on conflict do nothing;
  insert into control.permission (business_id, role_code, resource, scope_kind)
  select new.id, 'job', r, 'all' from pg_catalog.unnest(array['command:import.cancel', 'command:import.close']) r;
  return new;
end;
$$;
revoke all on function control.ship_clear_imports() from public;
create trigger business_ships_clear_imports after insert on foundation.business
  for each row execute function control.ship_clear_imports();
insert into control.job_kind (business_id, kind, owner) select b.id, 'clear-imports', 'core' from foundation.business b;
insert into control.permission (business_id, role_code, resource, scope_kind)
  select l.business_id, 'job', r, 'all'
    from control.role l, pg_catalog.unnest(array['command:import.cancel', 'command:import.close']) r
   where l.code = 'job' and l.origin = 'core';

-- ---------------------------------------------------------------- what a person was known by

-- A text as a pattern that stands by itself: no letter or digit right before it or after it. Between its words any blanks: a
-- line break too, as a json document writes it.
create function control.alone(word text) returns text
language sql immutable
set search_path = pg_catalog, pg_temp
as $$
  select '(?<![[:alnum:]])'
         || pg_catalog.regexp_replace(
              pg_catalog.regexp_replace(pg_catalog.btrim(word), '([^[:alnum:][:space:]\u00a0])', '\\\1', 'g'),
              '[[:space:]\u00a0]+', '(?:[[:space:]\\u00a0]|\\\\[nrt])+', 'g')
         || '(?![[:alnum:]])'
$$;

-- The digits of a phone number, a number of Singapore without its 65; null for what has fewer than six.
create function control.phone_digits(phone text) returns text
language sql immutable
set search_path = pg_catalog, pg_temp
as $$
  select case when d ~ '^(00)?65[0-9]{8}$' then pg_catalog.right(d, 8) when pg_catalog.length(d) >= 6 then d end
    from (select pg_catalog.regexp_replace(phone, '[^0-9]', '', 'g') as d) s
$$;

-- A phone number however it is written: its digits, with spaces, dashes, dots and brackets between them, after +65, 0065, 65
-- or nothing, and never a part of a longer number or an amount. One with fewer than six digits is a text like any other.
create function control.phone_pattern(phone text) returns text
language sql immutable
set search_path = pg_catalog, pg_temp
as $$
  select case when control.phone_digits(phone) is null then control.alone(phone)
              else '(?<![0-9]|[0-9][.,])(?:(?:\+|00)?65[ .()-]*|\+|00)?[(]?'
                   || pg_catalog.array_to_string(pg_catalog.regexp_split_to_array(control.phone_digits(phone), ''), '[ .()-]*')
                   || '(?![0-9]|[.,][0-9])' end
$$;

-- Whether a personal field written as text can name a person by itself: an @ or five digits in it, and neither a day nor an
-- amount as people write them. A city, a day, a size are shared by many.
create function control.may_name_alone(value text) returns boolean
language sql immutable
set search_path = pg_catalog, pg_temp
as $$
  select (value ~ '@' or pg_catalog.length(pg_catalog.regexp_replace(value, '[^0-9]', '', 'g')) >= 5)
     -- 2026-12-01, 1/12/2026, 20261201, 01122026, with a time or without
     and value !~ '^\s*[0-9]{4}[-/. ][0-9]{1,2}[-/. ][0-9]{1,2}([T ].*)?\s*$'
     and value !~ '^\s*[0-9]{1,2}[-/. ][0-9]{1,2}[-/. ]([0-9]{2}|[0-9]{4})([T ].*)?\s*$'
     and value !~ '^\s*(19|20)[0-9]{2}(0[1-9]|1[0-2])(0[1-9]|[12][0-9]|3[01])\s*$'
     and value !~ '^\s*(0[1-9]|[12][0-9]|3[01])(0[1-9]|1[0-2])(19|20)[0-9]{2}\s*$'
     -- 1 December 2026, Dec 1, 2026
     and value !~* '\m(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\M.*[0-9]{4}'
     -- 12500, 12,500.00, S$12,500.00, SGD 12500: a number of up to seven digits alone may be an amount
     and value !~* '^\s*[+-]?\s*([a-z]{0,3}\s*[$€£¥]|[a-z]{3}\s)?\s*[+-]?[0-9]{1,3}([, ][0-9]{3})+([.][0-9]+)?\s*([a-z]{3})?\s*$'
     and value !~* '^\s*[+-]?\s*([a-z]{0,3}\s*[$€£¥]|[a-z]{3}\s)\s*[0-9]+([.,][0-9]+)?\s*$'
     and value !~* '^\s*[+-]?[0-9]+[.,][0-9]+\s*([a-z]{3})?\s*$'
     and value !~ '^\s*[+-]?[0-9]{1,7}\s*$'
$$;

-- What a person was known by, as patterns:
-- - `sure` names them wherever it stands: a phone, an e-mail, a personal text that can name somebody, each held by nobody else;
-- - `beside` names them only where something sure or their party's code stands too: all the rest. Two people may be called Tan,
--   many live in one city, and a couple has one phone;
-- - `theirs`: every name, phone and e-mail, shared or not: what the erasure's own reason and key must not hold.
create function control.known_by(names text[], sure text[], phones text[], texts text[], codes text[]) returns jsonb
language sql immutable
set search_path = pg_catalog, pg_temp
as $$
  with one as (
    select x, control.phone_pattern(x) as p, x = any (sure) as sure, true as contact from pg_catalog.unnest(phones) x
    union all select x, case when x ~ '^[0-9 +().-]+$' and x = any (sure) then control.phone_pattern(x) else control.alone(x) end,
                     x = any (sure), x ~ '@' from pg_catalog.unnest(texts) x
    union all select x, control.alone(x), false, true from pg_catalog.unnest(names) x)
  select pg_catalog.jsonb_build_object(
    'sure', (select pg_catalog.string_agg(distinct p, '|') from one where sure and pg_catalog.btrim(x) <> ''),
    'beside', (select pg_catalog.string_agg(p, '|' order by pg_catalog.length(p) desc) from one
                where not sure and pg_catalog.btrim(x) <> ''),
    'names', (select pg_catalog.string_agg(control.alone(x), '|') from pg_catalog.unnest(names) x where pg_catalog.btrim(x) <> ''),
    'theirs', (select pg_catalog.string_agg(p, '|') from one where contact and pg_catalog.btrim(x) <> ''),
    'codes', (select pg_catalog.string_agg('(?<![[:alnum:]._-])' || pg_catalog.regexp_replace(x, '([^[:alnum:]])', '\\\1', 'g')
                                           || '(?![[:alnum:]_-])', '|') from pg_catalog.unnest(codes) x))
$$;

-- Of these values, those that a party other than these holds too, in any version: a phone by its digits, any other text
-- whatever its case, as a phone, an e-mail or a personal field. A party that is erased holds nothing any more: its values are gone.
create function control.held_by_others(b uuid, ids uuid[], given text[]) returns text[]
language sql stable
set search_path = pg_catalog, pg_temp
as $$
  with hint as (
    -- quick, and finds more, never less: the digits with anything between them, any other text as it is
    select pg_catalog.string_agg(coalesce(
             pg_catalog.array_to_string(pg_catalog.regexp_split_to_array(control.phone_digits(g), ''), '[^0-9]*'),
             pg_catalog.regexp_replace(pg_catalog.btrim(g), '([^[:alnum:]])', '\\\1', 'g')), '|') as p
      from pg_catalog.unnest(given) g
  ), others as (
    select p.id from kernel.party p where p.business_id = b and p.id <> all (ids)
  ), held as materialized (
    select v.phone as x from kernel.party_version v join others o on o.id = v.party_id
     where v.business_id = b and v.phone ~ (select p from hint)
    union select v.email from kernel.party_version v join others o on o.id = v.party_id
     where v.business_id = b and v.email ~* (select p from hint)
    union select f.value from kernel.record_custom_personal c join others o on o.id = c.record_id
      cross join lateral pg_catalog.jsonb_each_text(c.custom) f
     where c.business_id = b and c.kind = 'party' and f.value ~* (select p from hint)
  )
  select coalesce(pg_catalog.array_agg(distinct g), '{}') from pg_catalog.unnest(given) g
   where exists (select 1 from held h where pg_catalog.lower(pg_catalog.btrim(h.x)) = pg_catalog.lower(pg_catalog.btrim(g))
                    or control.phone_digits(h.x) = control.phone_digits(g))
$$;

-- Whether a text names them: something sure, or something beside it with their code.
create function control.names_them(body text, who jsonb) returns boolean
language sql immutable
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(body ~* (who ->> 'sure'), false)
      or (coalesce(body ~* (who ->> 'codes'), false) and coalesce(body ~* (who ->> 'beside'), false))
$$;

-- A text without them.
create function control.without_them(body text, who jsonb) returns text
language sql immutable
set search_path = pg_catalog, pg_temp
as $$
  select case when who ->> 'beside' is null then t
              else pg_catalog.regexp_replace(t, who ->> 'beside', '[redacted]', 'gi') end
    from (select case when who ->> 'sure' is null then body
                      else pg_catalog.regexp_replace(body, who ->> 'sure', '[redacted]', 'gi') end as t) s
$$;

-- A document without them: every text in it, however deep. Numbers and the names of fields stay.
create function control.without_them(doc jsonb, who jsonb) returns jsonb
language plpgsql immutable
set search_path = pg_catalog, pg_temp
as $$
begin
  case pg_catalog.jsonb_typeof(doc)
    when 'string' then return pg_catalog.to_jsonb(control.without_them(doc #>> '{}', who));
    when 'array' then
      return coalesce((select pg_catalog.jsonb_agg(control.without_them(x, who) order by n)
                         from pg_catalog.jsonb_array_elements(doc) with ordinality e(x, n)), '[]'::jsonb);
    when 'object' then
      return coalesce((select pg_catalog.jsonb_object_agg(k, control.without_them(x, who))
                         from pg_catalog.jsonb_each(doc) e(k, x)), '{}'::jsonb);
    else return doc;
  end case;
end;
$$;

-- What a module holds of an erased person, said by the module's own trigger on kernel.party before it blanks it: the core
-- doesn't read a module's tables. Notes and the like: they count beside something sure.
create function control.also_known_by(words text[]) returns void
language sql
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.set_config('ledger.also_known_by',
    (coalesce(nullif(pg_catalog.current_setting('ledger.also_known_by', true), ''), '[]')::jsonb
     || coalesce(pg_catalog.to_jsonb(words), '[]'::jsonb))::text, true)
$$;

-- ---------------------------------------------------------------- what may change of what is over

-- 0074's: under a redaction, and only then, a request already decided loses what a person was known by.
create or replace function control.pending_command_moves() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if pg_catalog.current_setting('ledger.redacting', true) = 'yes' and old.status <> 'pending'
     and pg_catalog.to_jsonb(new) - 'inputs' - 'reason' = pg_catalog.to_jsonb(old) - 'inputs' - 'reason' then
    return new;
  end if;
  if old.status <> 'pending' then
    perform kernel.refuse('approval.not-pending', pg_catalog.jsonb_build_object('request', old.number, 'status', old.status),
      pg_catalog.format('the request %s is already %s', old.number, old.status));
  end if;
  if new.status <> 'expired' and old.expires_at <= pg_catalog.clock_timestamp() then
    perform kernel.refuse('approval.not-pending', pg_catalog.jsonb_build_object('request', old.number, 'status', 'expired'),
      pg_catalog.format('the request %s is past its time: it expires', old.number));
  end if;
  if new.number <> old.number or new.command <> old.command or new.inputs <> old.inputs or new.proposed_by <> old.proposed_by then
    perform kernel.invalid('a request keeps what it asks');
  end if;
  if not new.rules @> old.rules then
    perform kernel.invalid('a request keeps the rules that held it');
  end if;
  return new;
end;
$$;

-- An event is never changed, but for this: under a redaction its reason may go, whole. The chain does not cover the reason.
create function kernel.event_keeps_all_but_a_reason() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if pg_catalog.current_setting('ledger.redacting', true) = 'yes' then
    return null;
  end if;
  perform kernel.refuse('history.unchangeable', pg_catalog.jsonb_build_object('table', tg_table_name, 'operation', tg_op),
    pg_catalog.format('%s of %s is refused: history is not changed, it is added to', tg_op, tg_table_name));
  return null;
end;
$$;
create function kernel.event_reason_goes() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if pg_catalog.current_setting('ledger.redacting', true) = 'yes' and old.reason is not null and new.reason is null
     and pg_catalog.to_jsonb(new) - 'reason' = pg_catalog.to_jsonb(old) - 'reason' then
    return new;
  end if;
  perform kernel.refuse('history.unchangeable', pg_catalog.jsonb_build_object('table', tg_table_name, 'operation', tg_op),
    'of an event only its reason goes, whole, and only when a person is erased');
  return null;
end;
$$;
drop trigger event_unchangeable on kernel.event;
create trigger event_unchangeable before delete or truncate on kernel.event
  for each statement execute function kernel.refuse_change();
create trigger event_not_updated before update on kernel.event
  for each statement execute function kernel.event_keeps_all_but_a_reason();
create trigger event_reason_goes before update on kernel.event
  for each row execute function kernel.event_reason_goes();

-- The erasure's own event is written after the blanking: its reason and its key must not bring them back. Asked by the gate
-- in the erasure's own transaction, in a dry run too.
create function kernel.erasure_says(said text[]) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  theirs text := nullif(pg_catalog.current_setting('ledger.erased', true), '');
begin
  if theirs is not null and exists (select 1 from pg_catalog.unnest(said) x where x ~* theirs) then
    perform kernel.refuse('party.erasure-names-them', '{}'::jsonb,
      'the reason or the key of the erasure names the person: it would stay when they are gone. Say it without a name, a '
      || 'phone or an e-mail, such as "their request of 23 December"');
  end if;
end;
$$;
revoke all on function kernel.erasure_says(text[]) from public;
grant execute on function kernel.erasure_says(text[]) to ledger_app;

-- ---------------------------------------------------------------- an erased party stays erased

create function kernel.erased_stays_erased() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  one uuid := (pg_catalog.to_jsonb(new) ->> tg_argv[0])::uuid;
  erased text;
begin
  if tg_table_name = 'party_version' then
    if pg_catalog.to_jsonb(new) ->> 'name' = '[redacted]' and pg_catalog.to_jsonb(new) ->> 'phone' is null
       and pg_catalog.to_jsonb(new) ->> 'email' is null then
      return new;
    end if;
  elsif pg_catalog.to_jsonb(new) -> 'custom' = '{}'::jsonb then
    return new;
  end if;
  select p.code into erased from kernel.party p
   where p.business_id = new.business_id and p.id = one and p.redacted_at is not null;
  if found then
    perform kernel.refuse('party.redacted', pg_catalog.jsonb_build_object('party', erased),
      pg_catalog.format('party %s was erased: it takes no name, phone, e-mail or personal field again. Who comes back is a '
                        'new party', erased));
  end if;
  return new;
end;
$$;
create trigger erased_stays_erased before insert on kernel.party_version
  for each row execute function kernel.erased_stays_erased('party_id');
create trigger erased_stays_erased before insert on kernel.record_custom_personal
  for each row execute function kernel.erased_stays_erased('record_id');

-- ---------------------------------------------------------------- the erasure

-- Every place that may still name them, blanked, and what must stay, listed: {blanked: {place: how many}, reasons_blanked:
-- [event numbers], stays: [{place, count, events}]}. Under ledger.redacting, by kernel.redact_party alone.
create function control.blank_them(b uuid, who jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  ev uuid := kernel.current_event_id();
  blanked jsonb := '{}';
  stays jsonb := '[]';
  seqs jsonb;
  n integer;
  -- nothing names them without something sure or their code in it. Asked first, and without looking at what stands before
  -- and after it: that finds more, never less, and is quick, where the rest is not
  hint text := pg_catalog.concat_ws('|', who ->> 'sure', who ->> 'codes');
  around text;
begin
  foreach around in array array['(?<![[:alnum:]])', '(?![[:alnum:]])', '(?<![0-9]|[0-9][.,])', '(?![0-9]|[.,][0-9])',
                                '(?<![[:alnum:]._-])', '(?![[:alnum:]_-])'] loop
    hint := pg_catalog.replace(hint, around, '');
  end loop;
  -- what still waits and names them is not run: a request, then a follow-up
  update control.pending_command p
     set status = case when p.expires_at <= pg_catalog.clock_timestamp() then 'expired' else 'refused' end,
         decided_event_id = ev, decided_at = pg_catalog.clock_timestamp(),
         reason = 'the person it names was erased'
   where p.business_id = b and p.status = 'pending' and (p.inputs::text ~* hint and control.names_them(p.inputs::text, who));
  get diagnostics n = row_count;
  blanked := blanked || pg_catalog.jsonb_build_object('requests_closed', n);
  update control.follow_up f
     set status = 'refused', refused_event_id = ev, reason = 'the person it names was erased'
   where f.business_id = b and f.status = 'waiting' and (f.inputs::text ~* hint and control.names_them(f.inputs::text, who));
  get diagnostics n = row_count;
  blanked := blanked || pg_catalog.jsonb_build_object('follow_ups_closed', n);

  update control.import_row x set cells = control.without_them(x.cells, who)
   where x.business_id = b and x.cells is not null and (x.cells::text ~* hint and control.names_them(x.cells::text, who));
  get diagnostics n = row_count;
  blanked := blanked || pg_catalog.jsonb_build_object('import_rows', n);
  update control.import_batch i set file_name = '[redacted]'
   where i.business_id = b and (i.file_name ~* (who ->> 'sure') or i.file_name ~* (who ->> 'names'));
  get diagnostics n = row_count;
  blanked := blanked || pg_catalog.jsonb_build_object('file_names', n);
  update control.pending_command p set inputs = control.without_them(p.inputs, who), reason = control.without_them(p.reason, who)
   where p.business_id = b and p.status <> 'pending'
     and ((p.inputs::text || ' ' || coalesce(p.reason, '')) ~* hint and control.names_them(p.inputs::text || ' ' || coalesce(p.reason, ''), who));
  get diagnostics n = row_count;
  blanked := blanked || pg_catalog.jsonb_build_object('requests', n);
  update control.follow_up f set inputs = control.without_them(f.inputs, who), reason = control.without_them(f.reason, who)
   where f.business_id = b and ((f.inputs::text || ' ' || coalesce(f.reason, '')) ~* hint and control.names_them(f.inputs::text || ' ' || coalesce(f.reason, ''), who));
  get diagnostics n = row_count;
  blanked := blanked || pg_catalog.jsonb_build_object('follow_ups', n);
  update control.refused_key r set refusal = control.without_them(r.refusal, who)
   where r.business_id = b and (r.refusal::text ~* hint and control.names_them(r.refusal::text, who));
  get diagnostics n = row_count;
  blanked := blanked || pg_catalog.jsonb_build_object('refusals', n);
  -- a key can't be blanked and still be the key: the refusal goes whole. Nothing was done under it
  delete from control.refused_key r where r.business_id = b and (r.key ~* hint and control.names_them(r.key, who));
  get diagnostics n = row_count;
  blanked := pg_catalog.jsonb_set(blanked, '{refusals}', pg_catalog.to_jsonb((blanked ->> 'refusals')::integer + n));
  update control.task t set subject = control.without_them(t.subject, who), sentence = control.without_them(t.sentence, who),
                            note = control.without_them(t.note, who)
   where t.business_id = b
     and ((t.subject::text || ' ' || t.sentence || ' ' || coalesce(t.note, '')) ~* hint and control.names_them(t.subject::text || ' ' || t.sentence || ' ' || coalesce(t.note, ''), who));
  get diagnostics n = row_count;
  blanked := blanked || pg_catalog.jsonb_build_object('tasks', n);
  with gone as (
    update kernel.event e set reason = null
     where e.business_id = b and e.reason is not null and (e.reason ~* hint and control.names_them(e.reason, who)) returning e.seq)
  select coalesce(pg_catalog.jsonb_agg(g.seq order by g.seq), '[]'::jsonb), pg_catalog.count(*) into seqs, n from gone g;
  blanked := blanked || pg_catalog.jsonb_build_object('reasons', n);

  -- what the chain covers, and the lines of a document, can't be changed: said, by place and by event
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('place', s.place, 'count', pg_catalog.jsonb_array_length(s.events),
                                                                     'events', s.events) order by s.place), '[]'::jsonb)
    into stays from (
    select w.place, pg_catalog.jsonb_agg(w.seq order by w.seq) as events from (
      select 'an event''s key' as place, e.seq from kernel.event e
       where e.business_id = b and (e.idempotency_key ~* hint and control.names_them(e.idempotency_key, who))
      union all select 'an event''s inputs', e.seq from kernel.event e
       where e.business_id = b and (e.inputs::text ~* hint and control.names_them(e.inputs::text, who))
      union all select 'an event''s result', e.seq from kernel.event e
       where e.business_id = b and (e.result::text ~* hint and control.names_them(e.result::text, who))
      union all select distinct 'the line of a document', e.seq from kernel.document_line l
        join kernel.document d on d.business_id = l.business_id and d.id = l.document_id
        join kernel.event e on e.business_id = d.business_id and e.id = d.created_event_id
       where l.business_id = b and l.description is not null and (l.description ~* hint and control.names_them(l.description, who))) w
     group by w.place) s;
  return pg_catalog.jsonb_build_object('blanked', blanked, 'reasons_blanked', seqs, 'stays', stays);
end;
$$;

-- 0062's: takes what they were known by before it blanks the versions, then blanks it wherever it still stands.
create or replace function kernel.redact_party(code text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  pid uuid;
  pcode text;
  root uuid;
  ids uuid[];
  others jsonb;
  names text[];
  phones text[];
  emails text[];
  fields text[];
  alone text[];
  shared text[];
  codes text[];
  upper_codes text[];
  who jsonb;
  done jsonb;
  n integer;
begin
  select p.id, p.code, coalesce(p.merged_into_id, p.id) into pid, pcode, root from kernel.party p
   where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(code);
  if pid is null then
    perform kernel.invalid(pg_catalog.format('the party %s does not exist', code));
  end if;
  -- the person's parties, locked in a fixed order: the last survivor and every party merged into it
  select pg_catalog.array_agg(p.id order by p.id) into ids from (
    select p.id from kernel.party p
     where p.business_id = b and (p.id = root or p.merged_into_id = root)
     order by p.id for update) p;
  select coalesce(pg_catalog.jsonb_agg(p.code order by p.code), '[]'::jsonb) into others from kernel.party p
   where p.business_id = b and p.id = any (ids) and p.id <> pid;
  -- a name that is only the party's code says nothing of a person
  select pg_catalog.array_agg(p.code), pg_catalog.array_agg(pg_catalog.upper(p.code)) into codes, upper_codes
    from kernel.party p where p.business_id = b and p.id = any (ids);
  select coalesce(pg_catalog.array_agg(distinct v.name) filter (where v.name <> '[redacted]' and pg_catalog.upper(v.name) <> all (upper_codes)), '{}'),
         coalesce(pg_catalog.array_agg(distinct v.phone) filter (where v.phone is not null), '{}'),
         coalesce(pg_catalog.array_agg(distinct v.email) filter (where v.email is not null), '{}')
    into names, phones, emails
    from kernel.party_version v where v.business_id = b and v.party_id = any (ids);
  -- the personal fields, and those of them that may name a person by themselves: written as text, and like nobody else's
  select coalesce(pg_catalog.array_agg(distinct x.value), '{}'),
         coalesce(pg_catalog.array_agg(distinct x.value) filter (where f.data_type = 'text' and control.may_name_alone(x.value)), '{}')
    into fields, alone
    from kernel.record_custom_personal c cross join lateral pg_catalog.jsonb_each_text(c.custom) x
    join foundation.field_def f on f.business_id = c.business_id and f.record_type = 'party' and f.slot = x.key
   where c.business_id = b and c.kind = 'party' and c.record_id = any (ids) and pg_catalog.btrim(x.value) <> '';
  shared := control.held_by_others(b, ids, phones || emails || alone);
  perform pg_catalog.set_config('ledger.also_known_by', '', true);
  perform pg_catalog.set_config('ledger.redacting', 'yes', true);
  update kernel.party_version v set name = '[redacted]', phone = null, email = null
   where v.business_id = b and v.party_id = any (ids);
  get diagnostics n = row_count;
  -- each party's own triggers blank its personal fields and what the modules hold; a module says first what that is
  update kernel.party p set redacted_at = coalesce(p.redacted_at, pg_catalog.clock_timestamp())
   where p.business_id = b and p.id = any (ids);
  who := control.known_by(names,
    array(select x from pg_catalog.unnest(phones || emails || alone) x where x <> all (shared)), phones,
    emails || fields || array(select pg_catalog.jsonb_array_elements_text(
      coalesce(nullif(pg_catalog.current_setting('ledger.also_known_by', true), ''), '[]')::jsonb)), codes);
  perform pg_catalog.set_config('ledger.also_known_by', '', true);
  done := control.blank_them(b, who);
  -- a code made of their name is for ever: every event of theirs says it
  if exists (select 1 from pg_catalog.unnest(names) x, pg_catalog.regexp_split_to_table(x, '[^[:alnum:]]+') word,
                    pg_catalog.unnest(codes) c
              where pg_catalog.length(word) >= 3 and c ~* control.alone(word)) then
    done := pg_catalog.jsonb_set(done, '{stays}', (done -> 'stays') || '[{"place": "the party''s code", "count": 1, "events": []}]');
  end if;
  perform pg_catalog.set_config('ledger.redacting', '', true);
  perform pg_catalog.set_config('ledger.erased', coalesce(who ->> 'theirs', ''), true);
  return pg_catalog.jsonb_build_object('kind', 'party', 'id', pid, 'code', pcode, 'redacted', true, 'versions', n,
    'merged', others) || done;
end;
$$;

revoke all on function control.alone(text), control.phone_digits(text), control.phone_pattern(text), control.may_name_alone(text),
  control.known_by(text[], text[], text[], text[], text[]), control.held_by_others(uuid, uuid[], text[]),
  control.names_them(text, jsonb), control.without_them(text, jsonb), control.without_them(jsonb, jsonb),
  control.also_known_by(text[]), control.blank_them(uuid, jsonb), control.import_steps(),
  kernel.event_keeps_all_but_a_reason(), kernel.event_reason_goes(), kernel.erased_stays_erased() from public;
