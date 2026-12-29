-- Goods on their way (milestone M8). Two things were wrong with goods sent from one shop to another.
--
-- 1. Sent and never taken in, they stood on their way for ever and nobody was told. After so many days (stock.transit_days, 7 unless the
--    business says otherwise) the shop they were going to has a task that names what is still missing; the night's check of stock opens
--    it, and closes it once nothing is on its way any more.
--    - mod_stock.late(on_day): what is late, as the reader may see it: by the place the goods go TO, as who has the parcel or hasn't is
--      there. `rests`: its task was closed by hand less than as many days ago, so it isn't opened again yet. `done`: the tasks whose
--      transfer isn't late any more: arrived, written off, or the days were made more.
--      `lists`: for each place that has or had one task for many, that task, and whether it rests.
--    - mod_stock.flag_late: the job's command. One task for a transfer, or one for a place where many are late. Either names the place, so
--      who doesn't see it doesn't find the task (control.task_in_reach).
-- 2. `stock.move --of` with a `--to` took them in where they had been sent, and dropped the `--to` without a word; and what was sent to the
--    wrong shop could not be called back. With `to` they arrive there: back at the shop that sent them, or at another. By somebody who
--    sees the transfer, the sender or whoever sees the place it was going to, and who may take goods in at the place named: a third shop
--    can't fetch a parcel by its number.
--
-- transfer_arrive, landing, ship_kinds and grant_job are the newest ones with these changes alone.

create function mod_stock.late(on_day date) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with b as (
    select f.id, f.time_zone as zone, coalesce(on_day, (pg_catalog.now() at time zone f.time_zone)::date) as today,
           case when mod_stock.setting('stock.transit_days') ~ '^[0-9]{1,4}(\.[0-9]+)?$'
                then pg_catalog.trim_scale(mod_stock.setting('stock.transit_days')::numeric) else 7 end as days
      from foundation.business f where f.id = foundation.current_business()
  ), late as (
    select d.id, d.number, b.today - (d.effective_at at time zone b.zone)::date as days, (d.effective_at at time zone b.zone)::date as sent_on,
           a.name as from_name, z.code as to_code, z.name as to_name, b.today, b.zone, b.days as allowed
      from b
      join mod_stock.transfer t on t.business_id = b.id
      join kernel.document d on d.business_id = b.id and d.id = t.document_id and d.status = 'in_transit'
      join kernel.account a on a.business_id = b.id and a.id = t.from_account_id
      join kernel.account z on z.business_id = b.id and z.id = t.to_account_id
     where b.today - (d.effective_at at time zone b.zone)::date > b.days
       and foundation.sees_unit(z.org_unit_id)
  ), rested as (
    -- when the last task of each was closed, by the shop's calendar
    select x.subject_key, pg_catalog.max((e.recorded_at at time zone b.zone)::date) as closed_on
      from b join control.task x on x.business_id = b.id and x.kind = 'transfer-late' and x.status = 'closed'
      join kernel.event e on e.business_id = b.id and e.id = x.closed_event_id
     group by x.subject_key
  )
  select pg_catalog.jsonb_build_object(
    'days', (select b.days from b),
    'rows', coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'transfer', l.number, 'from_name', l.from_name, 'to', l.to_code, 'to_name', l.to_name, 'sent_on', l.sent_on, 'days', l.days,
        'missing', (select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('sku', v.sku,
                             'quantity', (x.sent - x.arrived - x.lost)::text) order by v.sku)
                      from b join mod_stock.transfer_line x on x.business_id = b.id and x.document_id = l.id
                      join kernel.item_variant v on v.business_id = b.id and v.id = x.variant_id
                     where x.sent - x.arrived - x.lost > 0),
        'task', (select x.id from b join control.task x on x.business_id = b.id and x.kind = 'transfer-late' and x.status = 'open'
                                     and x.subject_key = l.id::text),
        'rests', coalesce(l.today - (select r.closed_on from rested r where r.subject_key = l.id::text) <= l.allowed, false))
        order by l.sent_on, l.number) from late l), '[]'::jsonb),
    'lists', coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('to', z.code, 'task', x.id,
                                'rests', coalesce(b.today - r.closed_on <= b.days, false)) order by z.code)
                         from b join kernel.account z on z.business_id = b.id and foundation.sees_unit(z.org_unit_id)
                         left join control.task x on x.business_id = b.id and x.kind = 'transfer-late' and x.status = 'open'
                                                  and x.subject_key = 'all:' || z.id::text
                         left join rested r on r.subject_key = 'all:' || z.id::text
                        where x.id is not null or r.closed_on is not null), '[]'::jsonb),
    'done', coalesce((select pg_catalog.jsonb_agg(x.id order by x.id)
                        from b join control.task x on x.business_id = b.id and x.kind = 'transfer-late' and x.status = 'open'
                                                  and x.subject_key not like 'all:%' and control.task_in_reach(x)
                       where not exists (select 1 from late l where l.id::text = x.subject_key)), '[]'::jsonb))
$$;
revoke all on function mod_stock.late(date) from public;
grant execute on function mod_stock.late(date) to ledger_app;

create function mod_stock.flag_late(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  seen jsonb := mod_stock.late(null);
  late jsonb;
  many integer;
  missing text;
begin
  if (m ->> 'transfer' is null) = (m ->> 'to' is null) then
    perform kernel.invalid('name the transfer, or the place that many are late for');
  end if;
  if m ->> 'transfer' is null then
    -- the first is the oldest
    select pg_catalog.count(*), (pg_catalog.array_agg(r.value order by r.n))[1] into many, late
      from pg_catalog.jsonb_array_elements(seen -> 'rows') with ordinality r (value, n)
     where pg_catalog.upper(r.value ->> 'to') = pg_catalog.upper(m ->> 'to');
    if many = 0 then
      perform kernel.invalid(pg_catalog.format('no transfer to %s is late', m ->> 'to'));
    end if;
    return control.open_task('transfer-late', pg_catalog.jsonb_build_object('transfers', many, 'location', late ->> 'to'),
      (select 'all:' || z.id::text from kernel.account z where z.business_id = b and z.code = late ->> 'to'),
      pg_catalog.format('%s transfers to %s have been on their way for more than %s days, the oldest, %s, for %s days. Take them in, or write '
                        'off what was lost: tql stock late', many, late ->> 'to_name', seen ->> 'days', late ->> 'transfer', late ->> 'days'));
  end if;
  select r.value into late from pg_catalog.jsonb_array_elements(seen -> 'rows') r where r.value ->> 'transfer' = m ->> 'transfer';
  if late is null then
    perform kernel.invalid(pg_catalog.format('%s is not late', m ->> 'transfer'));
  end if;
  select pg_catalog.string_agg(pg_catalog.format('%s of %s', pg_catalog.trim_scale((x.value ->> 'quantity')::numeric), x.value ->> 'sku'), ', '
                               order by x.n) filter (where x.n <= 5)
         || case when pg_catalog.count(*) > 5 then pg_catalog.format(' and %s more', pg_catalog.count(*) - 5) else '' end
    into missing from pg_catalog.jsonb_array_elements(late -> 'missing') with ordinality x (value, n);
  -- its place is where the goods were going: whoever sees that place has the task
  return control.open_task('transfer-late',
    pg_catalog.jsonb_build_object('transfer', late ->> 'transfer', 'location', late ->> 'to', 'days', late -> 'days'),
    (select d.id::text from kernel.document d where d.business_id = b and d.number = late ->> 'transfer'),
    pg_catalog.format('%s, sent from %s to %s on %s, %s days ago, has not all arrived: %s. Take it in where it is (--to if that is another place), or write off what was lost',
      late ->> 'transfer', late ->> 'from_name', late ->> 'to_name', late ->> 'sent_on', late ->> 'days', missing));
end;
$$;
revoke all on function mod_stock.flag_late(jsonb) from public;
grant execute on function mod_stock.flag_late(jsonb) to ledger_app;

-- The new kind of task, and what the job may do for it: for the businesses there are and those to come.
insert into control.task_kind (business_id, kind, owner) select f.id, 'transfer-late', 'stock' from foundation.business f;
create or replace function mod_stock.ship_kinds() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into control.task_kind (business_id, kind, owner) values (new.id, 'no-cost', 'stock'), (new.id, 'reorder', 'stock'),
    (new.id, 'transfer-late', 'stock') on conflict do nothing;
  insert into control.import_kind (business_id, kind, owner) values (new.id, 'stock_levels', 'stock'), (new.id, 'stock_costs', 'stock')
    on conflict do nothing;
  return new;
end;
$$;
create or replace function mod_stock.grant_job(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.permission (business_id, role_code, resource, scope_kind)
  values (b, 'job', 'command:reorder.flag', 'all'), (b, 'job', 'command:uncosted.flag', 'all'), (b, 'job', 'command:transfer.flag', 'all'),
         (b, 'job', 'command:task.close', 'all'), (b, 'job', 'read:event.list', 'all'), (b, 'job', 'read:stock.low', 'all'),
         (b, 'job', 'read:stock.uncosted', 'all'), (b, 'job', 'read:stock.late', 'all')
  on conflict do nothing;
$$;
select mod_stock.grant_job(r.business_id) from control.role r where r.code = 'job';

create or replace function mod_stock.transfer_arrive(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  d kernel.document;
  t mod_stock.transfer;
  lines jsonb;
  done jsonb;
  meant kernel.account;
  place kernel.account;
begin
  -- said beside the transfer, neither does anything: it was dropped without a word until now
  if m ->> 'from' is not null or coalesce((m ->> 'by_transit')::boolean, false) then
    perform kernel.invalid('an arrival names its transfer (of): where it left and how it came are the transfer''s');
  end if;
  d := mod_stock.document_named('stock_move', m ->> 'of');
  -- step 0: the transfer's row, before any kernel lock (an arrival's)
  select * into t from mod_stock.transfer x where x.document_id = d.id and x.business_id = b for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('%s is a move, not a transfer through transit', d.number));
  end if;
  perform kernel.stock_status_is((select x from kernel.document x where x.business_id = b and x.id = d.id), 'in_transit');
  -- where it was sent, or where it is taken in instead: back at the shop that sent it, or at another
  select a.* into meant from kernel.account a where a.business_id = b and a.id = t.to_account_id;
  place := meant;
  if m ->> 'to' is not null then
    place := kernel.stock_location(m ->> 'to');
    if mod_stock.kind_of(b, place.id) = 'in-transit' then
      perform kernel.invalid(pg_catalog.format('%s holds what is on its way: name the place that takes it in', place.code));
    end if;
  end if;
  lines := mod_stock.transfer_take(d.id, m -> 'lines', 'arrive');
  done := kernel.record_stock(pg_catalog.jsonb_build_object('kind', 'arrival', 'of', d.number, 'accounts', mod_stock.accounts(),
    'to', place.code,
    'close_of', mod_stock.transfer_done(d.id, lines), 'lines', lines));
  update mod_stock.transfer_line x set arrived = x.arrived + l.q
    from (select v.id, pg_catalog.sum((j ->> 'quantity')::numeric) as q from pg_catalog.jsonb_array_elements(lines) j
            join kernel.item_variant v on v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(j ->> 'sku')
           group by v.id) l
   where x.business_id = b and x.document_id = d.id and x.variant_id = l.id;
  return (done - 'document_id') || pg_catalog.jsonb_build_object('transfer', d.number)
         || case when place.id = meant.id then '{}'::jsonb else pg_catalog.jsonb_build_object('to', place.code, 'instead_of', meant.code) end;
end;
$$;

create or replace function mod_stock.landing(command text, m jsonb) returns text[]
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  t record;
  code text;
begin
  if m ->> 'of' is not null then
    begin
      select tr.from_account_id, tr.to_account_id into t from mod_stock.transfer tr
       where tr.business_id = b and tr.document_id = (mod_stock.document_named('stock_move', m ->> 'of')).id;
    exception when others then
      return '{}';
    end;
    -- taken in elsewhere it lands there; who doesn't see the transfer finds none (transfer_arrive).
    return array(select a.org_unit_id::text from kernel.account a
                  where a.business_id = b
                    and case when command = 'stock.move' and m ->> 'to' is not null then pg_catalog.upper(a.code) = pg_catalog.upper(m ->> 'to')
                             when command = 'stock.move' then a.id = t.to_account_id
                             else a.id = t.from_account_id end);
  end if;
  -- a count lands at its location
  if m ->> 'count' is not null then
    begin
      return array(select a.org_unit_id::text from mod_stock.count c
                     join kernel.account a on a.business_id = c.business_id and a.id = c.location_account_id
                    where c.business_id = b and c.document_id = (mod_stock.document_named('stock_count', m ->> 'count')).id);
    exception when others then
      return '{}';
    end;
  end if;
  code := case when command = 'stock.move' then m ->> 'from'
               when command = 'location.add' then m ->> 'code'
               else m ->> 'location' end;
  return coalesce(array(select a.org_unit_id::text from kernel.account a
                         where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(code)
                           and a.org_unit_id is not null), '{}');
end;
$$;
