-- Which article a line of a platform's order is (milestone M8; design m8-shop-track.md, section 31). Many small shops give their articles
-- no SKU, or one SKU to all sizes. What a person said once goes before what the ledger finds by itself:
--   1. the platform's id of the article, as an outside id of the source;
--   2. their SKU, answered for whatever its words are (`<source>.sku`): "BAG-1 is one article";
--   3. the line's words, with its SKU before them where it has one (`<source>.words`);
--   4. our own article of that SKU, unless the SKU stands for several things;
--   5. the words alone of a line with a SKU, unless the words stand for several things.
-- A SKU or words that stand for several things are remembered with the first order booked by them: a row that is done has no cells any more,
-- and the next file may hold one of the things alone.

-- What a word of a source was seen to stand for: more than one article. The words as a digest: a product's may hold a person's name.
create table mod_sales.word_of_many (
  business_id       uuid not null references foundation.business (id),
  source            text not null check (length(source) between 1 and 200),
  what              text not null check (what in ('sku', 'words')),
  digest            text not null check (digest ~ '^[0-9a-f]{64}$'),
  created_event_id  uuid not null,
  primary key (business_id, source, what, digest),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id) deferrable initially deferred
);
alter table mod_sales.word_of_many enable row level security;
create policy word_of_many_in_business on mod_sales.word_of_many for select to ledger_app
  using (foundation.session_business_is(business_id));

-- Words as they are compared and kept as an outside id: every blank, tab, line break or no-break space is one blank, and none at the ends. An
-- outside id has 200 characters: longer words keep their beginning and a digest of the whole.
create function mod_sales.words_key(words text) returns text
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

-- What a line is called where it has no id: its words, with its SKU before them. Two products of one name have two SKUs.
create function mod_sales.line_key(sku text, words text) returns text
language sql
immutable
set search_path = pg_catalog, pg_temp
as $$
  select mod_sales.words_key(case when sku is null or words is null then words else pg_catalog.upper(sku) || ' | ' || words end)
$$;

create function mod_sales.word_digest(word text) returns text
language sql
immutable
set search_path = pg_catalog, pg_temp
as $$ select pg_catalog.encode(pg_catalog.sha256(pg_catalog.convert_to(pg_catalog.upper(word), 'UTF8')), 'hex') $$;

-- A person's answer for an outside id, if it is an article: our SKU, and the number of the event that says so.
create function mod_sales.answered(source text, id text) returns table (sku text, seq bigint)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select v.sku, e.seq
    from kernel.external_id x
    join kernel.item_variant v on v.business_id = x.business_id and v.id = x.record_id
    join kernel.event e on e.business_id = x.business_id and e.id = x.created_event_id
   where x.business_id = foundation.current_business() and x.source = $1 and x.external_id = $2 and x.record_type = 'variant'
$$;

-- Each line of a file of orders with the article it is, and by what. m: {batch, source, and the columns order, order_id, item_id, sku,
-- item_words, quantity, unit_price, numbered from 1, where the mapping has them}. Rows that are done have no cells any more, and are
-- not here. sku_many, words_many: the word stands for several things, in this file or as remembered.
create function mod_sales.file_items(m jsonb)
returns table (row_no integer, order_name text, order_id text, item_id text, sku text, words text, units numeric, price text,
               sku_many boolean, words_many boolean, ours text, found_by text, said_in bigint)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with lines as materialized (
    select r.row_no,
           nullif(pg_catalog.btrim(r.cells ->> ((m ->> 'order')::int - 1)), '') as order_name,
           nullif(pg_catalog.btrim(r.cells ->> ((m ->> 'order_id')::int - 1)), '') as order_id,
           mod_sales.words_key(r.cells ->> ((m ->> 'item_id')::int - 1)) as item_id,
           mod_sales.words_key(r.cells ->> ((m ->> 'sku')::int - 1)) as sku,
           mod_sales.words_key(r.cells ->> ((m ->> 'item_words')::int - 1)) as words,
           case when r.cells ->> ((m ->> 'quantity')::int - 1) ~ '^[0-9]{1,9}(\.[0-9]{1,4})?$'
                then (r.cells ->> ((m ->> 'quantity')::int - 1))::numeric end as units,
           nullif(pg_catalog.btrim(r.cells ->> ((m ->> 'unit_price')::int - 1)), '') as price
      from control.import_row r
     where r.business_id = foundation.current_business() and r.batch_code = m ->> 'batch' and r.cells is not null
  ), remembered as (
    select w.what, w.digest from mod_sales.word_of_many w
     where w.business_id = foundation.current_business() and w.source = m ->> 'source'
  ), skus as (
    -- two ids under it, two different words where there is no id, or one of each: more than one thing
    select pg_catalog.upper(l.sku) as sku,
           pg_catalog.count(distinct l.item_id) + pg_catalog.count(distinct l.words) filter (where l.item_id is null) > 1
             or mod_sales.word_digest(l.sku) in (select r.digest from remembered r where r.what = 'sku') as many
      from lines l where l.sku is not null group by pg_catalog.upper(l.sku), mod_sales.word_digest(l.sku)
  ), names as (
    select l.words, pg_catalog.count(distinct l.item_id) > 1 or pg_catalog.count(distinct pg_catalog.upper(l.sku)) > 1
             or mod_sales.word_digest(l.words) in (select r.digest from remembered r where r.what = 'words') as many
      from lines l where l.words is not null group by l.words
  ), things as (
    -- each different thing once, however many lines have it
    select t.*, a.ours, a.found_by, a.said_in
      from (select distinct l.item_id, l.sku, l.words, coalesce(s.many, false) as sku_many, coalesce(n.many, false) as words_many
              from lines l left join skus s on s.sku = pg_catalog.upper(l.sku) left join names n on n.words = l.words
             where coalesce(l.item_id, l.sku, l.words) is not null) t
      left join lateral (
        select f.ours, f.found_by, f.said_in from (
          select 1 as turn, x.sku as ours, 'id' as found_by, x.seq as said_in from mod_sales.answered(m ->> 'source', t.item_id) x
          union all
          select 2, x.sku, 'their sku', x.seq from mod_sales.answered((m ->> 'source') || '.sku', pg_catalog.upper(t.sku)) x
          union all
          -- an id nobody has answered, whose words two ids have: the words can't say which
          select 3, x.sku, 'words', x.seq from mod_sales.answered((m ->> 'source') || '.words', mod_sales.line_key(t.sku, t.words)) x
           where not (t.item_id is not null and t.words_many)
          union all
          select 4, v.sku, 'sku', null from kernel.item_variant v
           where not t.sku_many and v.business_id = foundation.current_business() and pg_catalog.upper(v.sku) = pg_catalog.upper(t.sku)
          union all
          select 5, x.sku, 'words', x.seq from mod_sales.answered((m ->> 'source') || '.words', t.words) x
           where t.sku is not null and not t.words_many) f
        order by f.turn limit 1) a on true
  )
  select l.row_no, l.order_name, l.order_id, l.item_id, l.sku, l.words, l.units, l.price, t.sku_many, t.words_many, t.ours, t.found_by, t.said_in
    from lines l
    join things t on t.item_id is not distinct from l.item_id and t.sku is not distinct from l.sku and t.words is not distinct from l.words
$$;
revoke all on function mod_sales.words_key(text), mod_sales.line_key(text, text), mod_sales.word_digest(text), mod_sales.answered(text, text),
                       mod_sales.file_items(jsonb) from public;

-- The articles of these rows: {"<row>": {ours, said, later, many}}. said: what the file calls it. later: the answer was given after the
-- order was booked, so the goods booked are another answer's. many: the words of it that stand for several things, to be remembered.
-- m: file_items' with rows: [n].
create function mod_sales.items_found(m jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_object_agg(f.row_no::text, pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
           'ours', f.ours, 'said', coalesce(f.words, f.sku, f.item_id),
           'later', case when f.said_in > (select pg_catalog.max(e.seq) from kernel.document d
                                             join kernel.event e on e.business_id = d.business_id and e.id = d.created_event_id
                                            where d.business_id = foundation.current_business() and d.source = m ->> 'source'
                                              and d.outside_ref = f.order_id and d.doc_type in ('sale', 'invoice')) then true end,
           'many', case when f.sku_many or f.words_many then
             case when f.sku_many then pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object('what', 'sku', 'digest', mod_sales.word_digest(f.sku)))
                  else '[]'::jsonb end
             || case when f.words_many then pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object('what', 'words', 'digest', mod_sales.word_digest(f.words)))
                     else '[]'::jsonb end end))), '{}'::jsonb)
    from mod_sales.file_items(m) f
   where f.row_no in (select n::int from pg_catalog.jsonb_array_elements_text(m -> 'rows') n)
$$;

-- What the whole file says of its articles. unknown: {count, items: [{item, item_id, sku, words, several, orders, units, prices, answer:
-- {source, external_id}, or: {source, external_id}}]}, what stands in most orders first, fifty at most. answer is what externalid.map takes; or
-- is the other one, for a SKU of several things that is one article after all. used: {count, items: [{item, said, ours, orders, answer}]}, the
-- answers this file is read by. `item` names an entry for whoever answers it, the same in each look.
create function mod_sales.items_asked(m jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with lines as (
    select f.*, case when f.item_id is not null then m ->> 'source'
                     when f.sku is not null and (not f.sku_many or f.words is null) then (m ->> 'source') || '.sku'
                     else (m ->> 'source') || '.words' end as ask_source,
           case when f.item_id is not null then f.item_id
                when f.sku is not null and (not f.sku_many or f.words is null) then pg_catalog.upper(f.sku)
                else mod_sales.line_key(f.sku, f.words) end as ask_id
      from mod_sales.file_items(m) f
  ), things as (
    select l.ask_source, l.ask_id, l.ours is null as unknown, pg_catalog.min(l.item_id) as item_id, pg_catalog.min(l.sku) as sku,
           pg_catalog.min(l.words) as words, pg_catalog.bool_or(l.sku_many) as several, pg_catalog.min(l.ours) as ours,
           pg_catalog.count(distinct pg_catalog.upper(l.order_name)) as orders, pg_catalog.sum(l.units) as units,
           (pg_catalog.array_agg(distinct l.price) filter (where l.price is not null))[1:5] as prices
      from lines l where l.ours is null or l.found_by <> 'sku'
     group by l.ask_source, l.ask_id, l.ours is null, case when l.ours is not null then l.ours end
  ), ranked as (
    select t.*, pg_catalog.left(mod_sales.word_digest(t.ask_source || '|' || t.ask_id), 8) as item,
           pg_catalog.row_number() over (partition by t.unknown order by t.orders desc, t.ask_id) as place,
           pg_catalog.count(*) over (partition by t.unknown) as total
      from things t
  )
  select pg_catalog.jsonb_build_object(
    'unknown', pg_catalog.jsonb_build_object('count', coalesce(pg_catalog.max(r.total) filter (where r.unknown), 0),
      'items', coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
        'item', r.item, 'item_id', r.item_id, 'sku', r.sku, 'words', r.words, 'several', case when r.several then true end, 'orders', r.orders,
        'units', pg_catalog.trim_scale(r.units)::text, 'prices', pg_catalog.to_jsonb(r.prices),
        'answer', pg_catalog.jsonb_build_object('source', r.ask_source, 'external_id', r.ask_id),
        'or', case when r.several and r.item_id is null and r.words is not null
                   then pg_catalog.jsonb_build_object('source', (m ->> 'source') || '.sku', 'external_id', pg_catalog.upper(r.sku)) end))
        order by r.place) filter (where r.unknown and r.place <= 50), '[]'::jsonb)),
    'used', pg_catalog.jsonb_build_object('count', coalesce(pg_catalog.max(r.total) filter (where not r.unknown), 0),
      'items', coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'item', r.item, 'said', coalesce(r.words, r.sku, r.item_id), 'ours', r.ours, 'orders', r.orders,
        'answer', pg_catalog.jsonb_build_object('source', r.ask_source, 'external_id', r.ask_id))
        order by r.place) filter (where not r.unknown and r.place <= 50), '[]'::jsonb)))
    from ranked r
$$;

-- What was seen to stand for several things, remembered in the event of import.apply. m: {source, many: [{what, digest}]}.
create function mod_sales.remember_many(m jsonb) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into mod_sales.word_of_many (business_id, source, what, digest, created_event_id)
  select distinct foundation.current_business(), m ->> 'source', x ->> 'what', x ->> 'digest', kernel.current_event_id()
    from pg_catalog.jsonb_array_elements(m -> 'many') x
  on conflict do nothing
$$;
revoke all on function mod_sales.items_found(jsonb), mod_sales.items_asked(jsonb), mod_sales.remember_many(jsonb) from public;
grant execute on function mod_sales.items_found(jsonb), mod_sales.items_asked(jsonb), mod_sales.remember_many(jsonb) to ledger_app;
