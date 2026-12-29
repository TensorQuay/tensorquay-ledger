-- A file of many articles (milestone M8): 0012's two functions that read a whole file beside the shop's articles, as they were but for how two
-- lists are laid together. An order file of 5,000 lines and each page of a product file of 20,000 took seconds in them. And the
-- database doesn't compile them first (jit): that took longer than running them.

create or replace function mod_sales.file_items(m jsonb)
returns table (row_no integer, order_name text, order_id text, item_id text, sku text, words text, units numeric, price text,
               sku_many boolean, words_many boolean, ours text, found_by text, said_in bigint)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
set jit = off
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
    -- by one word made of the three, an empty one kept apart from none: compared one by one, each line of a file met every thing in it
    join things t on pg_catalog.jsonb_build_array(t.item_id, t.sku, t.words) = pg_catalog.jsonb_build_array(l.item_id, l.sku, l.words)
$$;

create or replace function mod_sales.products_known(m jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
set jit = off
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
           -- the file's keys are asked by a list made once: joined, each row of a page read the whole file again
           exists (select 1 from kernel.external_id x, b
                    where x.business_id = b.id and x.record_id = f.holds_sku and x.record_type = 'variant'
                      and x.source = (m ->> 'source') || '.variant' and pg_catalog.upper(x.external_id) <> pg_catalog.upper(f.key)
                      and pg_catalog.upper(x.external_id) in (select pg_catalog.upper(o.key) from file o)) as sku_is_another_s,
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
      'kin', (select pg_catalog.min(i.code) from kin k join b on true join kernel.item i on i.business_id = b.id and i.id = k.item_id where k.handle = j.handle),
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

-- The papers of one sale are a handful, and so are the ways it was paid. The database takes a function that gives rows for one of a thousand
-- unless it is told, and then read every paper of the shop, twice, for a refund. Whoever restates one of these says it again.
alter function mod_sales.paper_family(uuid) rows 3;
alter function mod_sales.ways_of(uuid, boolean) rows 3;
