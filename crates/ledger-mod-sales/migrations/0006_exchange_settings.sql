-- The sales module's exchange checks (milestone M8, task 8b-4; design `m8-shop-track.md`, section 25.2.2). Two dated
-- settings the module reads and whose meaning it owns, whichever pack defines them (the fashion pack does: 14 days and
-- true):
--   sales.exchange_window_days  an exchange more than this many days after its sale's day is refused, exchange.window;
--   sales.exchange_same_item    true: every new line of an exchange is the item of a line given back, else
--                               exchange.another-item.
-- Unset, or defined by no pack, is no check: an exchange is taken as task 5c built it. Each is read on the exchange's
-- own day, so a value set from a day leaves an exchange dated before it to the earlier value, however late it is
-- recorded (FSH-008). Both checks run before the kernel is called, so a refusal writes nothing and takes no number;
-- the kernel and its counters are untouched.

create or replace function mod_sales.exchange(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  given_at text := mod_sales.not_future(m ->> 'effective_at');
  zone text;
  day date;
  sale kernel.document;
  sold_on date;
  window_days text;
  given_back text[];
  taken text;
begin
  select z.time_zone into zone from foundation.business z where z.id = b;
  -- 1. the exchange's day: its moment in the business's zone, else today
  day := (coalesce(given_at::timestamptz, pg_catalog.clock_timestamp()) at time zone zone)::date;
  -- 2. the sale, its row locked first, as the kernel then locks it again (the lock order of 5c); its day, the same way
  sale := kernel.refund_of_named(m ->> 'of');
  sold_on := (sale.effective_at at time zone zone)::date;
  -- 3. the window, as it was on the exchange's day
  window_days := kernel.sale_setting('sales.exchange_window_days', day);
  if coalesce(window_days, '') <> '' and day - sold_on > window_days::integer then
    perform kernel.refuse('exchange.window',
      pg_catalog.jsonb_build_object('sale', sale.number, 'sold_on', sold_on, 'exchanged_on', day,
                                    'days', day - sold_on, 'window', window_days::integer),
      pg_catalog.format('%s was sold on %s, %s days before this exchange: the window is %s days. Record a refund '
                        'instead, if the shop agrees.', sale.number, sold_on, day - sold_on, window_days));
  end if;
  -- 4. the same item: each return's item is its sale line's, named by line or by SKU; every new line's must be one
  if kernel.sale_setting('sales.exchange_same_item', day) = 'true'
     and pg_catalog.jsonb_typeof(m -> 'returns') = 'array' and pg_catalog.jsonb_typeof(m -> 'lines') = 'array' then
    given_back := array(
      select i.code from pg_catalog.jsonb_array_elements(m -> 'returns') r
        join kernel.document_line l on l.business_id = b and l.document_id = sale.id
        join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
        join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
       where case when r ->> 'line' is not null then l.line_no::text = r ->> 'line'
                  else pg_catalog.upper(v.sku) = pg_catalog.upper(r ->> 'sku') end
       group by i.code order by i.code);
    -- returns that name no line of the sale are the kernel's to refuse, in its words
    if pg_catalog.cardinality(given_back) > 0 then
      select i.code into taken
        from pg_catalog.jsonb_array_elements(m -> 'lines') with ordinality x (line, n)
        join kernel.item_variant v on v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(x.line ->> 'sku')
        join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
       where not i.code = any (given_back)
       order by x.n limit 1;
      if taken is not null then
        perform kernel.refuse('exchange.another-item',
          pg_catalog.jsonb_build_object('given_back', pg_catalog.to_jsonb(given_back), 'taken', taken),
          pg_catalog.format('an exchange is for the same item: %s is not what was given back (%s). Record a refund '
                            'and a sale.', taken, pg_catalog.array_to_string(given_back, ', ')));
      end if;
    end if;
  end if;
  return kernel.record_exchange(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
    'of', m ->> 'of', 'returns', m -> 'returns', 'lines', m -> 'lines', 'location', m ->> 'location',
    'payments', m -> 'payments', 'effective_at', given_at)));
end;
$$;
