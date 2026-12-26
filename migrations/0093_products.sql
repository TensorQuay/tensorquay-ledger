-- A platform's products by file (milestone M8, after section 31; design m8-shop-track.md, section 32). What the core lacks for it:
-- - an article's name outside, made one way for every module: Sales writes it, Stock looks for it;
-- - item.add and variant.add take the names an article has outside (`known_as`), written with it, in its event: an item that waits for
--   a yes has them the moment it is there;
-- - variant.add takes several variants of one item (`variants`): one product of a file is one command and one event;
-- - who gave an answer is kept: a person's stands where a file's or an agent's gives way;
-- - a kind of import may find a row's group by several columns: the platform's handle and what tells its sizes apart.

-- An outside id made of words: every blank, tab, line break or no-break space is one blank, and none at the ends; longer than 200
-- characters, their beginning and a digest of the whole (Sales 0011's words_key, which calls this now).
create function kernel.outside_key(words text) returns text
language sql
immutable
set search_path = pg_catalog, pg_temp
as $$
  with said as (select pg_catalog.btrim(pg_catalog.regexp_replace(words, '[\s\u00a0\u2007\u202f]+', ' ', 'g')) as w)
  select case when pg_catalog.length(said.w) <= 200 then nullif(said.w, '')
              else pg_catalog.left(said.w, 135) || '~'
                   || pg_catalog.encode(pg_catalog.sha256(pg_catalog.convert_to(said.w, 'UTF8')), 'hex') end
    from said
$$;

-- What a platform calls one article: `Linen shirt - S / Blue`; without a size or a colour, the head alone. A product without options
-- has the one value `Default Title`, which nobody reads anywhere.
create function kernel.article_words(head text, options jsonb) returns text
language sql
immutable
set search_path = pg_catalog, pg_temp
as $$
  select nullif(pg_catalog.btrim(head), '') || coalesce(' - ' || (
    select pg_catalog.string_agg(pg_catalog.btrim(o.word), ' / ' order by o.n)
      from pg_catalog.jsonb_array_elements_text(options) with ordinality o(word, n)
     where nullif(pg_catalog.btrim(o.word), '') is not null and pg_catalog.lower(pg_catalog.btrim(o.word)) <> 'default title'), '')
$$;

-- The same of a row of a file, by its handle: `linen-shirt - S / Blue`. named_by: the columns, numbered from 1, the handle's first.
create function kernel.article_key(cells jsonb, named_by jsonb) returns text
language sql
immutable
set search_path = pg_catalog, pg_temp
as $$
  select kernel.outside_key(kernel.article_words(pg_catalog.lower(cells ->> ((named_by ->> 0)::int - 1)),
    (select pg_catalog.jsonb_agg(cells ->> (c.word::int - 1) order by c.n)
       from pg_catalog.jsonb_array_elements_text(named_by) with ordinality c(word, n) where c.n > 1)))
$$;
revoke all on function kernel.outside_key(text), kernel.article_words(text, jsonb), kernel.article_key(jsonb, jsonb) from public;

-- The names a variant has outside, by their source, each mapped as externalid.map would, in the event of the command that adds it.
create function kernel.name_variant(sku text, known_as jsonb) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  one record;
begin
  for one in select * from pg_catalog.jsonb_each_text(coalesce(known_as, '{}'::jsonb)) loop
    perform kernel.map_external_id(pg_catalog.jsonb_build_object('source', one.key, 'external_id', one.value, 'type', 'variant', 'code', sku));
  end loop;
end;
$$;
revoke all on function kernel.name_variant(text, jsonb) from public;

-- item.add: the item as kernel.add_record makes it, then its variants' names outside.
create function kernel.add_item(item jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  added jsonb := kernel.add_record('item', item);
  one jsonb;
begin
  for one in select * from pg_catalog.jsonb_array_elements(item -> 'variants') loop
    perform kernel.name_variant(one ->> 'sku', one -> 'known_as');
  end loop;
  return added;
end;
$$;
revoke all on function kernel.add_item(jsonb) from public;
grant execute on function kernel.add_item(jsonb) to ledger_app;

-- variant.add: one variant, answered as before; or `variants`, all of them or none.
create function kernel.add_variants(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  one jsonb;
  added jsonb;
  done jsonb := '[]'::jsonb;
begin
  if (m ? 'variants') = (m ? 'sku') then
    perform kernel.invalid(pg_catalog.format('item %s: a variant is given by its sku, or several by variants', m ->> 'item'));
  end if;
  if m ? 'sku' then
    added := kernel.add_variant(m);
    perform kernel.name_variant(m ->> 'sku', m -> 'known_as');
    return added;
  end if;
  if m ? 'barcode' or m ? 'attributes' or m ? 'known_as' then
    perform kernel.invalid(pg_catalog.format('item %s: with variants, each says its own barcode, attributes and known_as', m ->> 'item'));
  end if;
  for one in select * from pg_catalog.jsonb_array_elements(m -> 'variants') loop
    added := kernel.add_variant(one || pg_catalog.jsonb_build_object('item', m ->> 'item'));
    perform kernel.name_variant(one ->> 'sku', one -> 'known_as');
    done := done || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object('id', added ->> 'id', 'sku', added ->> 'sku'));
  end loop;
  return pg_catalog.jsonb_build_object('kind', 'variant', 'item', m ->> 'item', 'variants', done);
end;
$$;
revoke all on function kernel.add_variants(jsonb) from public;
grant execute on function kernel.add_variants(jsonb) to ledger_app;
revoke execute on function kernel.add_variant(jsonb) from ledger_app;

-- Whether a person gave the answer of this event, or said yes to an agent's. A name that came with a file is no answer, nor is an agent's
-- word alone.
create function kernel.person_answered(event_seq bigint) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select exists (select 1 from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id in (e.actor_id, e.approved_by)
                  where e.business_id = foundation.current_business() and e.seq = event_seq and e.command = 'externalid.map'
                    and a.kind = 'person')
$$;
revoke all on function kernel.person_answered(bigint) from public;

-- the platform writes "S" today and "s" tomorrow: a name is looked for by its letters, whatever their size
create index external_id_letters on kernel.external_id (business_id, source, (pg_catalog.upper(external_id)));

-- externalid.map: as before; and a name no person gave, confirmed as it is, is of the event that confirms it. A product file's names give
-- way when a second product has them (Sales 0012), and "it is still this one" must not come to nothing.
create function kernel.answer_external_id(mapping jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  done jsonb := kernel.map_external_id(mapping);
begin
  if (done ->> 'already')::boolean then
    update kernel.external_id x set created_event_id = kernel.current_event_id()
      from kernel.event e
     where x.business_id = foundation.current_business() and x.source = done ->> 'source' and x.external_id = done ->> 'external_id'
       and e.business_id = x.business_id and e.id = x.created_event_id and not kernel.person_answered(e.seq);
  end if;
  return done;
end;
$$;
revoke all on function kernel.answer_external_id(jsonb) from public;
grant execute on function kernel.answer_external_id(jsonb) to ledger_app;
revoke execute on function kernel.map_external_id(jsonb) from ledger_app;

-- 0090's, with one more way to name a group.
create or replace function control.import_groups(r jsonb) returns jsonb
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
  group_column integer := (r ->> 'group_column')::integer;
  group_fixed text := r ->> 'group_fixed';
  item_column integer := (r ->> 'item_column')::integer;
  item_fixed text := r ->> 'item_fixed';
  -- the columns that name an article outside: its handle, then what tells one size from another (0093)
  named_by jsonb := r -> 'outside_columns';
  keys jsonb := coalesce(r -> 'keys', '[]'::jsonb);
  page jsonb;
begin
  if not exists (select 1 from control.import_batch i where i.business_id = b and i.code = code) then
    perform kernel.invalid(pg_catalog.format('there is no import batch %s', coalesce(code, '(none)')));
  end if;
  with every as (
    -- a row whose cells are gone (0080) says itself which group it was of, and which record it was
    select x.row_no, x.cells, x.event_id,
           case when x.cells is null then x.key
                when named_by is not null then kernel.article_key(x.cells, named_by)
                else nullif(pg_catalog.btrim(coalesce(case when group_column is null then group_fixed
                                                           else x.cells ->> (group_column - 1) end, '')), '') end as name,
           case when x.cells is null then x.item
                else nullif(pg_catalog.btrim(coalesce(case when item_column is null then item_fixed
                                                           else x.cells ->> (item_column - 1) end, '')), '') end as item
      from control.import_row x
     where x.business_id = b and x.batch_code = code
  ), firsts as (
    select e.*, case when e.name is null then e.row_no
                     else pg_catalog.min(e.row_no) over (partition by pg_catalog.upper(e.name)) end as first_row
      from every e
  ), made as (
    select f.first_row, pg_catalog.min(f.name) filter (where f.row_no = f.first_row) as name,
           pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('row', f.row_no, 'cells', f.cells, 'key', f.name, 'item', f.item)
                                order by f.row_no) as rows,
           -- one event for the group: any of its rows has it
           (pg_catalog.array_agg(f.event_id) filter (where f.event_id is not null))[1] as event_id
      from firsts f
     where f.first_row > after and f.first_row <= after + lim
     group by f.first_row
  ), known as (
    select m.*, coalesce(m.event_id, case when k.command <> 'approval.request' then k.id end,
                         case when p.status = 'committed' then p.decided_event_id end) as event,
           case when p.status = 'pending' then p.number end as held
      from made m
      left join lateral (select ev.id, ev.command from kernel.event ev
                          where ev.business_id = b and ev.idempotency_key = keys ->> (m.first_row - after - 1)) k on true
      left join lateral (select q.number, q.status, q.decided_event_id from control.pending_command q
                          where q.business_id = b and q.request_event_id = k.id and k.command = 'approval.request') p on true
  )
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'row', n.first_row, 'name', n.name, 'rows', n.rows, 'done', n.event is not null, 'event', n.event, 'held', n.held,
           'undone', (select pg_catalog.min(d.number) from kernel.document d
                       where d.business_id = b and d.created_event_id = n.event and d.source is not null
                         and d.status in ('reversed', 'voided') and kernel.in_reach(d)))
         order by n.first_row), '[]'::jsonb)
    into page from known n;
  return page;
end;
$$;
