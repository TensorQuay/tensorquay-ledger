-- An export of a platform's orders overlaps the one before it, so most of its orders are known, and each is looked up as a page is applied:
-- was it shipped since, and was money given back. The lookup named the platform's id of the order and not the platform, inside an update
-- that joined two tables: every order of the shop was read for every order of the file, and more than once. With 560 orders a page met
-- the ten seconds a statement may take; with some thousands no file could be applied any more (milestone M8).
--
-- 0010's, with the order found first, by itself.
create or replace function mod_sales.settle_orders(m jsonb) returns integer
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  one jsonb;
  key text;
  sale uuid;
  asked integer := 0;
begin
  for one in select * from pg_catalog.jsonb_array_elements(m -> 'orders') loop
    -- the order once, by the platform and its id there; what stands on it afterwards by its own key. In one statement with the
    -- update the planner may begin at the other end, and read every order of the shop
    sale := null;
    if one ->> 'shipped_on' is not null or one ->> 'refunded_minor' is not null then
      select d.id into sale from kernel.document d
       where d.business_id = b and d.source = m ->> 'source' and d.outside_ref = one ->> 'id' and d.status not in ('reversed', 'voided')
       order by d.id desc limit 1;
    end if;
    if sale is not null and one ->> 'shipped_on' is not null then
      update mod_sales.platform_order o set shipped_on = (one ->> 'shipped_on')::date, shipped_event_id = kernel.current_event_id()
       where o.business_id = b and o.document_id = sale and o.shipped_on is null;
    end if;
    if sale is not null and one ->> 'refunded_minor' is not null then
      update mod_sales.platform_order o set refunded_minor = greatest(o.refunded_minor, (one ->> 'refunded_minor')::bigint),
             cancelled = o.cancelled or coalesce((one ->> 'cancelled')::boolean, false)
       where o.business_id = b and o.document_id = sale;
      if found then
        perform mod_sales.refund_settle(sale);
      end if;
    end if;
    if one -> 'ask' is not null then
      -- a digest: an order's id is the platform's, and may be as long as it likes
      key := 'sales.order:' || pg_catalog.encode(pg_catalog.sha256(pg_catalog.convert_to((m ->> 'source') || '|' || (one ->> 'id'), 'UTF8')), 'hex');
      if not exists (select 1 from control.task t where t.business_id = b and t.kind = 'flag' and t.subject_key = key
                                                    and t.subject -> 'figures' = one -> 'ask' -> 'figures') then
        -- other figures than those asked about: the open question is asked anew
        update control.task t set status = 'closed', closed_event_id = kernel.current_event_id(), note = 'the export has other figures now'
         where t.business_id = b and t.kind = 'flag' and t.subject_key = key and t.status = 'open';
        perform control.open_task('flag', pg_catalog.jsonb_build_object('source', m ->> 'source', 'order', one ->> 'name',
                                    'figures', one -> 'ask' -> 'figures'), key, one -> 'ask' ->> 'sentence');
        asked := asked + 1;
      end if;
    end if;
  end loop;
  return asked;
end;
$$;
