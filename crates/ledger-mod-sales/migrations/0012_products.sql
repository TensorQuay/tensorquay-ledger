-- A platform's products by file (milestone M8, after section 31; design m8-shop-track.md, section 32): each product one item, each of its
-- sizes a variant, whether or not the shop ever gave them a SKU; and the names the orders and the shelf will call them by.
--
-- A variant has up to three outside ids of the file's source: `<source>.variant`, its handle and values, by which every later file finds
-- it; `<source>.words`, what an order's line says (0011's line_key); `<source>.made`, when its code is one Ledger made.

insert into control.import_kind (business_id, kind, owner) select b.id, 'products', 'sales' from foundation.business b;
create or replace function mod_sales.ship_kinds() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into control.import_kind (business_id, kind, owner)
  select new.id, k, 'sales' from pg_catalog.unnest(array['orders', 'payout_transactions', 'refunds', 'products']) k on conflict do nothing;
  return new;
end;
$$;

-- 0011's: the core makes it now, as Stock looks for the same (core 0093).
create or replace function mod_sales.words_key(words text) returns text
language sql
immutable
set search_path = pg_catalog, pg_temp
as $$
  select kernel.outside_key(words)
$$;

-- A barcode for all sizes is no article's either: remembered with the words and the SKUs that stand for several things.
alter table mod_sales.word_of_many drop constraint word_of_many_what_check;
alter table mod_sales.word_of_many add constraint word_of_many_what_check check (what in ('sku', 'words', 'barcode'));

-- 0011's, with what a product file taught.
create or replace function mod_sales.file_items(m jsonb)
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
             -- and where the words stand for several things, only a person says which
             and (mod_sales.word_digest(mod_sales.line_key(t.sku, t.words)) not in (select r.digest from remembered r where r.what = 'words')
                  or kernel.person_answered(x.seq))
          union all
          select 4, v.sku, 'sku', null from kernel.item_variant v
           where not t.sku_many and v.business_id = foundation.current_business() and pg_catalog.upper(v.sku) = pg_catalog.upper(t.sku)
             -- a code Ledger made is no SKU of any platform's: one that reads the same there is another article's
             and not exists (select 1 from kernel.external_id k where k.business_id = v.business_id and k.record_type = 'variant'
                                and k.record_id = v.id and k.source like '%.made')
          union all
          select 5, x.sku, 'words', x.seq from mod_sales.answered((m ->> 'source') || '.words', t.words) x
           where t.sku is not null and not t.words_many
             -- a SKU nobody knows: a new article may have an old one's title, and the product file comes after the orders. So by a person's
             -- answer alone; or the line has our own code, copied onto the platform
             and (kernel.person_answered(x.seq) or pg_catalog.upper(x.sku) = pg_catalog.upper(t.sku))) f
        order by f.turn limit 1) a on true
  )
  select l.row_no, l.order_name, l.order_id, l.item_id, l.sku, l.words, l.units, l.price, t.sku_many, t.words_many, t.ours, t.found_by, t.said_in
    from lines l
    join things t on t.item_id is not distinct from l.item_id and t.sku is not distinct from l.sku and t.words is not distinct from l.words
$$;

-- The articles of a product file: a row with an option's value or a SKU; of a product with neither on any row, its first. What stands on
-- the product's first row alone (title, the options' names) is given to each. line: what an order's line of it is called
-- (line_key). m: {batch, source, and the columns handle, title, option1_name to option3_name, option1 to option3, sku, barcode, gift_card, status, shipped, numbered from 1, where the mapping has them}.
create function mod_sales.file_products(m jsonb)
returns table (row_no integer, handle text, key text, words text, line text, title text, sku text, skus bigint, alike bigint, barcode text,
               barcodes bigint, more_barcodes boolean, gift boolean, status text, shipped text)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with cells as materialized (
    select r.row_no, pg_catalog.lower(nullif(pg_catalog.btrim(r.cells ->> ((m ->> 'handle')::int - 1)), '')) as handle,
           nullif(pg_catalog.btrim(r.cells ->> ((m ->> 'title')::int - 1)), '') as title,
           pg_catalog.jsonb_build_array(r.cells ->> ((m ->> 'option1')::int - 1), r.cells ->> ((m ->> 'option2')::int - 1),
                                        r.cells ->> ((m ->> 'option3')::int - 1)) as options,
           pg_catalog.upper(mod_sales.words_key(r.cells ->> ((m ->> 'sku')::int - 1))) as sku,
           nullif(pg_catalog.btrim(r.cells ->> ((m ->> 'barcode')::int - 1)), '') as barcode,
           pg_catalog.lower(pg_catalog.btrim(r.cells ->> ((m ->> 'gift_card')::int - 1))) in ('true', 'yes', '1') as gift,
           pg_catalog.lower(nullif(pg_catalog.btrim(r.cells ->> ((m ->> 'status')::int - 1)), '')) as status,
           pg_catalog.lower(nullif(pg_catalog.btrim(r.cells ->> ((m ->> 'shipped')::int - 1)), '')) as shipped
      from control.import_row r
     where r.business_id = foundation.current_business() and r.batch_code = m ->> 'batch' and r.cells is not null
  ), told as (
    select c.*, c.sku is not null or exists (select 1 from pg_catalog.jsonb_array_elements_text(c.options) o
                                              where nullif(pg_catalog.btrim(o), '') is not null) as tells
      from cells c where c.handle is not null
  ), heads as (
    select t.handle, pg_catalog.min(t.row_no) as first_row, pg_catalog.bool_or(t.tells) as tells,
           (pg_catalog.array_agg(t.title order by t.row_no) filter (where t.title is not null))[1] as title,
           pg_catalog.bool_or(coalesce(t.gift, false)) as gift,
           (pg_catalog.array_agg(t.status order by t.row_no) filter (where t.status is not null))[1] as status
      from told t group by t.handle
  ), articles as materialized (
    select t.row_no, t.handle, h.title, h.gift, h.status, t.shipped, t.sku,
           kernel.outside_key(kernel.article_words(t.handle, t.options)) as key,
           kernel.outside_key(kernel.article_words(h.title, t.options)) as words,
           -- the first of a list, without the kind before it (`gtin:`) and without the mark that keeps a spreadsheet from rounding it
           pg_catalog.ltrim(pg_catalog.regexp_replace(pg_catalog.btrim(pg_catalog.split_part(t.barcode, ';', 1)), '^[A-Za-z_]+:\s*', ''), '''')
             as barcode,
           pg_catalog.btrim(pg_catalog.split_part(t.barcode, ';', 2)) <> '' as more
      from told t join heads h on h.handle = t.handle
     where t.tells or (not h.tells and t.row_no = h.first_row)
  )
  select a.row_no, a.handle, a.key, a.words, mod_sales.line_key(a.sku, a.words), a.title, a.sku, pg_catalog.count(a.sku) over (partition by a.sku),
         pg_catalog.count(a.words) over (partition by mod_sales.line_key(a.sku, a.words)), nullif(a.barcode, ''),
         pg_catalog.count(nullif(a.barcode, '')) over (partition by a.barcode), coalesce(a.more, false), a.gift, a.status, a.shipped
    from articles a
$$;
revoke all on function mod_sales.file_products(jsonb) from public;

-- What the books know of the articles of these rows. m: file_products' with rows: [n], and renamed: no. {"fields": [the variant's fields of the business],
-- "rows": {"<row>": {key, words, title, sign (the key's digest, eight signs), handle_sign, status, shipped, gift,
--   known: {sku, item, name}, kin (our item of its handle, whose other sizes are here), lost (the SKUs of its
--   handle's sizes that the file has no more), lost_made (one of them is a code of ours), named (its key is kept), worded (its words have an answer), sku (one of its own, free to take), sku_twice,
--   barcode (one of its own), barcode_left, more_barcodes, twin (the words are another article's too), moved (whose words they are, under
--   a handle that isn't in the file any more)}}}
create function mod_sales.products_known(m jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with b as (select foundation.current_business() as id), file as materialized (
    select * from mod_sales.file_products(m)
  ), handles as materialized (
    -- a page that was recorded has no cells: its rows keep the handle
    select f.handle from file f
    union
    select pg_catalog.lower(r.key) from control.import_row r, b
     where r.business_id = b.id and r.batch_code = m ->> 'batch' and r.cells is null and r.key is not null
  ), asked as (
    select f.* from file f where f.row_no in (select n::int from pg_catalog.jsonb_array_elements_text(m -> 'rows') n)
  ), found as (
    select a.*,
           (select x.record_id from kernel.external_id x, b
             where x.business_id = b.id and x.source = (m ->> 'source') || '.variant' and pg_catalog.upper(x.external_id) = pg_catalog.upper(a.key)
               and x.record_type = 'variant' order by (x.external_id = a.key) desc limit 1) as by_key,
           (select v.id from kernel.item_variant v, b where v.business_id = b.id and pg_catalog.upper(v.sku) = a.sku) as holds_sku,
           (select x.record_id from kernel.external_id x, b
             where x.business_id = b.id and x.source = (m ->> 'source') || '.words' and x.external_id = a.line and x.record_type = 'variant') as by_words,
           a.skus > 1 or exists (select 1 from mod_sales.word_of_many t, b where t.business_id = b.id and t.source = m ->> 'source'
                                    and t.what = 'sku' and t.digest = mod_sales.word_digest(a.sku)) as sku_twice,
           a.alike > 1 or exists (select 1 from mod_sales.word_of_many t, b where t.business_id = b.id and t.source = m ->> 'source'
                                    and t.what = 'words' and t.digest = mod_sales.word_digest(a.line)) as words_twice,
           a.barcodes > 1 or exists (select 1 from mod_sales.word_of_many t, b where t.business_id = b.id and t.source = m ->> 'source'
                                    and t.what = 'barcode' and t.digest = mod_sales.word_digest(a.barcode)) as barcode_twice
      from asked a
  ), whose as (
    -- the handle's key of whoever holds the SKU and of whoever holds the words
    select f.*,
           exists (select 1 from kernel.external_id x, b where x.business_id = b.id and x.record_id = f.holds_sku and x.record_type = 'variant'
                      and x.source like '%.made') as sku_is_made,
           exists (select 1 from kernel.external_id x join file o on pg_catalog.upper(o.key) = pg_catalog.upper(x.external_id), b
                    where x.business_id = b.id and x.record_id = f.holds_sku and x.record_type = 'variant'
                      and x.source = (m ->> 'source') || '.variant' and pg_catalog.upper(o.key) <> pg_catalog.upper(f.key)) as sku_is_another_s,
           (select x.external_id from kernel.external_id x, b where x.business_id = b.id and x.record_id = f.by_words
               and x.record_type = 'variant' and x.source = (m ->> 'source') || '.variant' order by x.external_id limit 1) as words_key,
           -- answered by a person: their word stands
           exists (select 1 from kernel.external_id x join kernel.event e on e.business_id = x.business_id and e.id = x.created_event_id, b
                    where x.business_id = b.id and x.source = (m ->> 'source') || '.words' and x.external_id = f.line
                      and kernel.person_answered(e.seq)) as answered
      from found f
  ), kin as materialized (
    -- a handle has no blanks: what stands before the first ` - ` of a key is one
    select pg_catalog.lower(pg_catalog.split_part(x.external_id, ' - ', 1)) as handle, v.id, v.sku, v.item_id, v.status,
           exists (select 1 from kernel.external_id k where k.business_id = v.business_id and k.record_id = v.id and k.record_type = 'variant'
                      and k.source like '%.made') as made
      from b join kernel.external_id x on x.business_id = b.id and x.source = (m ->> 'source') || '.variant' and x.record_type = 'variant'
             join kernel.item_variant v on v.business_id = x.business_id and v.id = x.record_id
     where pg_catalog.lower(pg_catalog.split_part(x.external_id, ' - ', 1)) in (select k.handle from asked k)
  ), moving as (
    -- its words are those of an article whose handle isn't in the file any more. Once a person has said of one size that the handle was
    -- changed, the others of that article follow. `renamed:no` says of the whole file that nothing was
    select w.*, w.words_key is not null and w.by_key is null and not w.words_twice and coalesce(m ->> 'renamed', '') <> 'no'
             and not exists (select 1 from handles h where w.words_key = h.handle
                                                        or pg_catalog.starts_with(w.words_key, h.handle || ' - ')) as gone,
           exists (select 1 from kin k join kernel.item_variant v on v.item_id = k.item_id, b
                    where k.handle = w.handle and v.business_id = b.id and v.id = w.by_words) as follows
      from whose w
  ), judged as (
    select w.*,
           coalesce(w.by_key,
                    case when not w.sku_twice and not w.sku_is_made and not w.sku_is_another_s then w.holds_sku end,
                    -- named by a person, from an order, before the product file came
                    case when not w.words_twice and w.words_key is null then w.by_words end,
                    case when w.gone and w.follows then w.by_words end) as variant
      from moving w
  ), lost as (
    -- sizes of the handle that are here, open, and nobody in the file any more
    select k.handle, pg_catalog.jsonb_agg(distinct k.sku) as skus, pg_catalog.bool_or(k.made) as made
      from kin k
     where k.status <> 'closed' and coalesce(m ->> 'renamed', '') <> 'no'
       and not exists (select 1 from judged j where j.handle = k.handle and j.variant = k.id)
     group by k.handle
  )
  select pg_catalog.jsonb_build_object(
    'fields', (select coalesce(pg_catalog.jsonb_agg(d.name order by d.name), '[]'::jsonb) from foundation.field_def d, b
                where d.business_id = b.id and d.record_type = 'variant' and d.status = 'active'),
    'rows', coalesce(pg_catalog.jsonb_object_agg(j.row_no::text, pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
      'key', j.key, 'words', j.words, 'line', j.line, 'title', j.title, 'gift', j.gift, 'status', j.status, 'shipped', j.shipped,
      'sign', pg_catalog.upper(pg_catalog.left(pg_catalog.encode(pg_catalog.sha256(pg_catalog.convert_to(j.key, 'UTF8')), 'hex'), 8)),
      'handle_sign', pg_catalog.upper(pg_catalog.left(pg_catalog.encode(pg_catalog.sha256(pg_catalog.convert_to(j.handle, 'UTF8')), 'hex'), 8)),
      'known', (select pg_catalog.jsonb_build_object('sku', v.sku, 'item', i.code, 'name', n.name)
                  from kernel.item_variant v join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
                  join kernel.item_version n on n.business_id = i.business_id and n.item_id = i.id and n.superseded_by_event_id is null, b
                 where v.business_id = b.id and v.id = j.variant),
      'kin', (select pg_catalog.min(i.code) from kin k join kernel.item i on i.id = k.item_id, b where i.business_id = b.id and k.handle = j.handle),
      'lost', (select l.skus from lost l where l.handle = j.handle), 'lost_made', (select l.made from lost l where l.handle = j.handle), 'named', j.by_key is not null, 'worded', j.by_words is not null,
      'sku', case when not j.sku_twice and j.holds_sku is null and j.sku ~ '^[A-Z0-9][A-Z0-9._-]{0,63}$' then j.sku end,
      'sku_said', j.sku, 'sku_twice', j.sku_twice,
      'barcode', case when not j.barcode_twice and j.barcode ~ '^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$'
                       and not exists (select 1 from kernel.item_variant v, b where v.business_id = b.id and v.barcode = j.barcode) then j.barcode end,
      'barcode_said', j.barcode, 'barcode_twice', j.barcode_twice, 'more_barcodes', j.more_barcodes,
      'twin', j.words_twice or (j.by_words is not null and j.by_words is distinct from j.variant and not j.gone and not j.answered),
      'moved', case when j.variant is null and j.gone then j.words_key end))), '{}'::jsonb))
    from judged j
$$;

-- Orders under a source that has no name of any article, whose words another source knows: it was typed differently that day.
-- {source, count}, the one that knows most; nothing else.
create function mod_sales.known_elsewhere(m jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with b as (select foundation.current_business() as id), sources as (
    select distinct x.source from kernel.external_id x, b where x.business_id = b.id and x.record_type = 'variant' and x.source like '%.words'
  ), lines as (
    select distinct mod_sales.line_key(f.sku, f.words) as line from mod_sales.file_items(m) f where f.ours is null and f.words is not null
  )
  select pg_catalog.jsonb_build_object('source', pg_catalog.left(s.source, -6), 'count', pg_catalog.count(*))
    from sources s join kernel.external_id x on x.source = s.source join b on b.id = x.business_id join lines l on l.line = x.external_id
   where x.record_type = 'variant' and not exists (select 1 from kernel.external_id o
     where o.business_id = b.id and o.record_type = 'variant'
       and o.source in (m ->> 'source', (m ->> 'source') || '.words', (m ->> 'source') || '.sku', (m ->> 'source') || '.variant'))
   group by s.source order by pg_catalog.count(*) desc, s.source limit 1
$$;

-- Which of these codes are taken: by an article of ours, or as a SKU of the file itself. m: file_products' with codes: [..].
create function mod_sales.codes_taken(m jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_agg(c.code), '[]'::jsonb)
    from (select distinct pg_catalog.upper(x) as code from pg_catalog.jsonb_array_elements_text(m -> 'codes') x) c
   where exists (select 1 from kernel.item_variant v where v.business_id = foundation.current_business() and pg_catalog.upper(v.sku) = c.code)
      or exists (select 1 from control.import_row r where r.business_id = foundation.current_business() and r.batch_code = m ->> 'batch'
                    and pg_catalog.upper(mod_sales.words_key(r.cells ->> ((m ->> 'sku')::int - 1))) = c.code)
$$;

-- Which of these codes are items here already.
create function mod_sales.items_held(codes text[]) returns text[]
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.array_agg(c), array[]::text[]) from pg_catalog.unnest(codes) c
   where exists (select 1 from kernel.item i where i.business_id = foundation.current_business() and pg_catalog.upper(i.code) = pg_catalog.upper(c))
$$;

-- What the whole file has that its reader should know before they say yes: how many products (count), and of which kinds.
create function mod_sales.products_said(m jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with file as materialized (select * from mod_sales.file_products(m)), twins as (
    select pg_catalog.min(f.words) as words, pg_catalog.jsonb_agg(distinct f.handle) as handles from file f
     where not f.gift and f.words is not null group by f.line having pg_catalog.count(*) > 1
  )
  select nullif(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'count', (select nullif(pg_catalog.count(distinct f.handle), 0) from file f),
    'draft', (select nullif(pg_catalog.count(distinct f.handle), 0) from file f where f.status = 'draft'),
    'archived', (select nullif(pg_catalog.count(distinct f.handle), 0) from file f where f.status = 'archived'),
    'not_shipped', (select nullif(pg_catalog.count(distinct f.handle), 0) from file f where f.shipped in ('false', 'no', '0') and not f.gift),
    'vouchers', (select nullif(pg_catalog.count(distinct f.handle), 0) from file f where f.gift),
    'same_words', (select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('words', t.words, 'handles', t.handles) order by t.words)
                     from (select * from twins order by words limit 50) t))), '{}'::jsonb)
$$;

-- What a recorded page leaves beside its items: what stood on two articles, and the names of articles that were here already.
-- m: {source, twice: [{what, value}], known: [{sku, key, line}]}
create function mod_sales.settle_products(m jsonb) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  one record;
begin
  perform mod_sales.remember_many(pg_catalog.jsonb_build_object('source', m ->> 'source', 'many',
    (select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('what', x ->> 'what', 'digest', mod_sales.word_digest(x ->> 'value'))), '[]'::jsonb)
       from pg_catalog.jsonb_array_elements(m -> 'twice') x)));
  for one in
    select k ->> 'sku' as sku, (m ->> 'source') || s.name as source, k ->> s.field as id
      from pg_catalog.jsonb_array_elements(m -> 'known') k, (values ('.variant', 'key'), ('.words', 'line')) s(name, field)
     where k ->> s.field is not null
     order by 2, 3
  loop
    -- one that is there stays as it is: who says otherwise says so by name (externalid.map, replace)
    if not exists (select 1 from kernel.external_id x where x.business_id = b and x.source = one.source and x.external_id = one.id) then
      perform kernel.map_external_id(pg_catalog.jsonb_build_object('source', one.source, 'external_id', one.id, 'type', 'variant', 'code', one.sku));
    end if;
  end loop;
end;
$$;
revoke all on function mod_sales.known_elsewhere(jsonb), mod_sales.products_known(jsonb), mod_sales.codes_taken(jsonb), mod_sales.items_held(text[]),
  mod_sales.products_said(jsonb), mod_sales.settle_products(jsonb) from public;
grant execute on function mod_sales.known_elsewhere(jsonb), mod_sales.products_known(jsonb), mod_sales.codes_taken(jsonb), mod_sales.items_held(text[]),
  mod_sales.products_said(jsonb), mod_sales.settle_products(jsonb) to ledger_app;
