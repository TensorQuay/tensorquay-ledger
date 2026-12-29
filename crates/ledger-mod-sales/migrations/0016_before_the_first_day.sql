-- A shop that has sold before its first day in the books (milestone M8). Its shelf is counted without what was sold already, and the
-- platform still owes it for that. The orders file booked last week's orders all the same: their goods left a shelf that never had them.
-- The first payouts asked about each of their rows, and took from the clearing account what nobody had put there.
--
-- What tells the first day is the opening of the shelf. An order paid on a day before it is not booked by a file; a payout's row from before
-- it comes out of what the platform owed on that morning, and asks nobody once that is in the books. Nothing here knows a platform.

alter table mod_sales.payout_transaction
  add column happened_at timestamptz,
  add column early boolean not null default false;
comment on column mod_sales.payout_transaction.early is 'from before the first day, of no order the books have: booked at its net';

-- The day this entry opened something at that location, or at any; null when it did not, or was undone.
create function mod_sales.opened_on(entry uuid, place text, zone text) returns date
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select (e.effective_at at time zone zone)::date from kernel.entry e
   where e.business_id = foundation.current_business() and e.id = entry and e.phase = 'posted' and e.reverses_entry_id is null
     and not exists (select 1 from kernel.entry u where u.business_id = e.business_id and u.reverses_entry_id = e.id)
     and exists (select 1 from kernel.entry_line l join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
                  where l.business_id = e.business_id and l.entry_id = e.id and l.quantity > 0 and a.kind = 'quantity'
                    and (place is null or pg_catalog.upper(a.code) = pg_catalog.upper(place)))
$$;
revoke all on function mod_sales.opened_on(uuid, text, text) from public;

-- The first day of a location, or of the first one of all: the day its shelf was opened, by the business's clock. Null where none was; and
-- where something had been sold from it before its opening was entered: that shop ran already, and opened an article it had forgotten.
--
-- It is asked for a day, the earliest there is to judge, and is null too when that day isn't before the first one. So on every day after the
-- first weeks one opening answers it, whichever is found: none can make the first day later than itself. Only for a day before that one all
-- of them are read, two lines for each article opened.
create function mod_sales.first_day(place text, since date) returns date
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  zone text;
  way uuid;
  one date;
  shelf record;
begin
  select x.time_zone into zone from foundation.business x where x.id = b;
  if since is null then
    return null;
  end if;
  -- one opening, whichever comes first: line by line, so that the rest is not read
  for way in
    select ol.entry_id from kernel.entry_line ol
     where ol.business_id = b and ol.account_id = (select o.id from kernel.account o where o.business_id = b and o.code = 'BND-OPENING')
  loop
    one := mod_sales.opened_on(way, place, zone);
    exit when one is not null;
  end loop;
  if one is null or since >= one then
    return null;
  end if;
  -- all of them, each shelf with its first day, the earliest first. Each step begins at what the one before found (offset 0): the planner,
  -- left alone, reads every entry of the shop
  for shelf in
    select its.account_id, pg_catalog.min(e.day) as day, (pg_catalog.array_agg(e.id order by e.id))[1] as entry_id
      from (select distinct ol.entry_id as id from kernel.entry_line ol
             where ol.business_id = b and ol.account_id = (select o.id from kernel.account o where o.business_id = b and o.code = 'BND-OPENING')) i
     cross join lateral (select i.id, mod_sales.opened_on(i.id, place, zone) as day offset 0) e
     cross join lateral (select distinct l.account_id from kernel.entry_line l join kernel.account a on a.business_id = b and a.id = l.account_id
                          where l.business_id = b and l.entry_id = e.id and l.quantity > 0 and a.kind = 'quantity'
                            and (place is null or pg_catalog.upper(a.code) = pg_catalog.upper(place)) offset 0) its
     where e.day is not null
     group by its.account_id order by 2, 1
  loop
    exit when since >= shelf.day;
    -- from the papers of before, of which there are few or none; never from the lines of the shelf. A paper's goods leave in its own event
    if not exists (
         select 1 from (select d.id, d.created_event_id from kernel.document d
                         where d.business_id = b and d.id < shelf.entry_id and d.doc_type in ('sale', 'invoice') offset 0) d
          cross join lateral (select 1 from kernel.entry g join kernel.entry_line w on w.business_id = b and w.entry_id = g.id
                               where g.business_id = b and g.event_id = d.created_event_id and g.document_id = d.id
                                 and w.account_id = shelf.account_id offset 0) its) then
      return shelf.day;
    end if;
  end loop;
  return null;
end;
$$;
revoke all on function mod_sales.first_day(text, date) from public;

-- Whether the books say what the platform owed on the first morning: something was posted between OPENING and the account its payouts clear.
create function mod_sales.owed_opened() returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select exists (
    select 1 from foundation.business x
      join kernel.account o on o.business_id = x.id and o.code = 'OPENING'
      join kernel.account c on c.business_id = x.id and pg_catalog.upper(c.code) = pg_catalog.upper(
             kernel.sale_setting('sales.payout_clearing_account', (pg_catalog.now() at time zone x.time_zone)::date))
      join kernel.entry_line ol on ol.business_id = x.id and ol.account_id = o.id
      join kernel.entry e on e.business_id = x.id and e.id = ol.entry_id and e.phase = 'posted' and e.reverses_entry_id is null
      join kernel.entry_line cl on cl.business_id = x.id and cl.entry_id = e.id and cl.account_id = c.id
     where x.id = foundation.current_business()
       and not exists (select 1 from kernel.entry u where u.business_id = x.id and u.reverses_entry_id = e.id))
$$;
revoke all on function mod_sales.owed_opened() from public;

-- What a file's preview asks before it books anything. m: {location, moments: [a time with its offset], days: [a day]}: the first day of
-- that location, or of the books without one; the first day of the books; which of the moments lie on a day before it, each with its day; and
-- whether what the platform owed is in the books. When none of them lies before it, nothing more is looked up, and the days are null.
create function mod_sales.before_first_day(m jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  zone text;
  since date;
  first date;
  early jsonb;
begin
  select x.time_zone into zone from foundation.business x where x.id = foundation.current_business();
  select pg_catalog.min(v.day) into since
    from (select (x.word::timestamptz at time zone zone)::date as day from pg_catalog.jsonb_array_elements_text(m -> 'moments') x(word)
           where pg_catalog.pg_input_is_valid(x.word, 'timestamptz')
          union all
          select x.word::date from pg_catalog.jsonb_array_elements_text(m -> 'days') x(word)
           where pg_catalog.pg_input_is_valid(x.word, 'date')) v;
  first := mod_sales.first_day(m ->> 'location', since);
  if first is null then
    return '{"before": {}}'::jsonb;
  end if;
  select coalesce(pg_catalog.jsonb_object_agg(w.word, w.day), '{}'::jsonb) into early
    from (select distinct x.word, (x.word::timestamptz at time zone zone)::date as day
            from pg_catalog.jsonb_array_elements_text(m -> 'moments') x(word)
           where pg_catalog.pg_input_is_valid(x.word, 'timestamptz')) w
   where w.day < first;
  return pg_catalog.jsonb_build_object('first_day', first, 'before', early, 'owed', mod_sales.owed_opened(),
    'books', case when m ->> 'location' is null then first else mod_sales.first_day(null, since) end);
end;
$$;
revoke all on function mod_sales.before_first_day(jsonb) from public;
grant execute on function mod_sales.before_first_day(jsonb) to ledger_app;

-- 0015's three functions, with what a row from before the first day is.
create or replace function mod_sales.of_no_order(platform text, ref text) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select case when pg_catalog.count(*) > 0 then
           pg_catalog.jsonb_build_object('minor', pg_catalog.sum(t.amount_minor), 'refund', pg_catalog.bool_or(t.kind = 'refund')) end
    from mod_sales.payout_transaction t
    join kernel.document p on p.business_id = t.business_id and p.id = t.document_id and p.source = platform and p.status = 'posted'
   where t.business_id = foundation.current_business() and t.order_document_id is null and t.order_ref is not null and not t.early
     and mod_sales.order_key(t.order_ref) = mod_sales.order_key(ref) and t.kind in ('charge', 'refund')
$$;

create or replace function mod_sales.payout_settle(payout uuid, opening boolean) returns void
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  number text;
  platform text;
  asked text;
  words text;
  owing text;
  today date;
  clearing text;
  about jsonb;
begin
  select d.number, d.source into number, platform from kernel.document d where d.business_id = b and d.id = payout;
  select pg_catalog.string_agg(t.words, ', ' order by t.place) filter (where t.place <= 10)
         || case when pg_catalog.count(*) > 10 then pg_catalog.format(' and %s more', pg_catalog.count(*) - 10) else '' end into asked
    from (select pg_catalog.concat_ws(' ', x.platform_type, x.order_ref, kernel.sale_money(x.amount_minor)) as words,
                 pg_catalog.row_number() over (order by x.line_no) as place
            from mod_sales.payout_transaction x
           where x.business_id = b and x.document_id = payout and x.platform_type is not null and x.platform_type <> 'reserved_funds'
             and not x.early
             and (x.kind = 'adjustment' or (x.order_ref is not null and x.order_document_id is null
                                            and mod_sales.of_no_order(platform, x.order_ref) is distinct from
                                                '{"minor": 0, "refund": true}'::jsonb))) t;
  select (pg_catalog.now() at time zone x.time_zone)::date into today from foundation.business x where x.id = b;
  clearing := coalesce(kernel.sale_setting('sales.payout_clearing_account', today), 'the clearing account');
  -- rows from before the first day come out of what the platform owed on that morning: if nobody said what that was, it is asked
  if exists (select 1 from mod_sales.payout_transaction x where x.business_id = b and x.document_id = payout and x.platform_type is not null and x.early)
     and not mod_sales.owed_opened() then
    select pg_catalog.format('%s of its rows, %s together, are from before your first day, and the books don''t say what the platform owed you on '
                             'that morning. Post that, all of it: into %s, out of OPENING', pg_catalog.count(*),
                             kernel.sale_money(pg_catalog.sum(x.net_minor)::bigint), clearing) into owing
      from mod_sales.payout_transaction x
     where x.business_id = b and x.document_id = payout and x.platform_type is not null and x.early having pg_catalog.count(*) > 0;
  end if;
  if asked is null and owing is null then
    update control.task t set status = 'closed', closed_event_id = kernel.current_event_id(), note = 'nothing of it is left to ask'
     where t.business_id = b and t.kind = 'flag' and t.subject_key = 'sales.payout:' || number and t.status = 'open';
    return;
  end if;
  words := case when asked is not null then
             pg_catalog.format('%s has rows nobody can place: %s. An order the books don''t have: bring in its file. Anything else: what was it? '
                               'Until it is booked where it belongs, the clearing account keeps it', number, asked) end;
  if asked is not null and exists (
              select 1 from mod_sales.payout_transaction x where x.business_id = b and x.document_id = payout and x.platform_type is not null
                and x.kind = 'refund' and x.order_document_id is null and not x.early) then
    words := pg_catalog.concat_ws('. ', words, pg_catalog.format('If something was given back of an order from before your first day: post it out of %s into %s',
      clearing, coalesce(kernel.sale_setting('sales.sales_account', today), 'the sales account')));
  end if;
  words := pg_catalog.concat_ws('. ', words, case when asked is null then number || ': ' || owing else owing end);
  about := pg_catalog.jsonb_build_object('document', number, 'rows', coalesce(asked, 'from before the first day'));
  if opening then
    perform control.open_task('flag', about, 'sales.payout:' || number, words);
  else
    update control.task t set sentence = words, subject = about
     where t.business_id = b and t.kind = 'flag' and t.subject_key = 'sales.payout:' || number and t.status = 'open';
  end if;
end;
$$;

create or replace function mod_sales.payout(m jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  today date;
  r jsonb;
  t jsonb;
  found_id uuid;
  unmatched text[] := '{}';
  matched uuid[] := '{}';
  first date;
  zone text;
  given jsonb := m -> 'transactions';
  booked jsonb := '[]'::jsonb;
  founds uuid[] := '{}';
  earlies boolean[] := '{}';
  early boolean;
  amount bigint;
  fee bigint;
  line integer;
begin
  select (pg_catalog.now() at time zone x.time_zone)::date, x.time_zone into today, zone from foundation.business x where x.id = b;
  if m ->> 'paid_on' ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}$' and (m ->> 'paid_on')::date > today then
    perform kernel.invalid(pg_catalog.format('paid_on: %s is in the future (today is %s): record it when it is paid',
                                             m ->> 'paid_on', today));
  end if;
  -- a row from before the first day, of no order the books have, comes out of what the platform owed on that morning. That figure had the
  -- fees taken off already: so it is booked at its net, and its fee is no cost of now
  if pg_catalog.jsonb_typeof(given) = 'array' then
    select mod_sales.first_day(null, pg_catalog.min(((x.value ->> 'happened_at')::timestamptz at time zone zone)::date)) into first
      from pg_catalog.jsonb_array_elements(given) x;
    for t in select x.value from pg_catalog.jsonb_array_elements(given) with ordinality x(value, n) order by x.n loop
      found_id := case when t ->> 'order' is not null then mod_sales.order_found(m ->> 'source', t ->> 'order') end;
      early := coalesce(found_id is null and ((t ->> 'happened_at')::timestamptz at time zone zone)::date < first, false);
      if early then
        amount := kernel.sale_minor(t ->> 'amount', 'amount');
        fee := kernel.sale_minor(t ->> 'fee', 'fee');
        -- a net that doesn't fit is the kernel's to refuse, by the figures as they were given
        if kernel.sale_minor(t ->> 'net', 'net') is distinct from amount - fee and t ->> 'net' is not null then
          early := false;
        else
          t := t || pg_catalog.jsonb_build_object('amount', kernel.sale_money(amount - fee), 'fee', '0.00');
        end if;
      end if;
      founds := pg_catalog.array_append(founds, found_id);
      earlies := pg_catalog.array_append(earlies, early);
      booked := booked || pg_catalog.jsonb_build_array(t);
    end loop;
  else
    booked := given;
  end if;
  r := kernel.record_payout(pg_catalog.jsonb_build_object(
    'reference', m ->> 'reference', 'paid_on', m ->> 'paid_on', 'transactions', booked,
    'net', m ->> 'net', 'source', m ->> 'source', 'currency', m ->> 'currency', 'again', m ->> 'again'));
  for t in select * from pg_catalog.jsonb_array_elements(r -> 'rows') loop
    line := (t ->> 'line')::integer;
    found_id := founds[line];
    early := earlies[line];
    if t ->> 'order' is not null and found_id is null and not early and not (t ->> 'order' = any (unmatched)) then
      unmatched := unmatched || (t ->> 'order');
    end if;
    -- the row is kept as the platform gave it
    fee := case when early then kernel.sale_minor(given -> (line - 1) ->> 'fee', 'fee') else (t ->> 'fee_minor')::bigint end;
    insert into mod_sales.payout_transaction (business_id, document_id, line_no, kind, order_ref, amount_minor,
                                              fee_minor, net_minor, order_document_id, platform_type, happened_at, early)
    values (b, (r ->> 'document_id')::uuid, line, t ->> 'kind', t ->> 'order',
            (t ->> 'net_minor')::bigint + fee, fee, (t ->> 'net_minor')::bigint, found_id,
            given -> (line - 1) ->> 'platform_type', (given -> (line - 1) ->> 'happened_at')::timestamptz, early);
    if t ->> 'kind' = 'refund' and found_id is not null then
      matched := matched || found_id;
    end if;
  end loop;
  -- what the platform gave back and the books did not: a person says which goods
  for found_id in select distinct u from pg_catalog.unnest(matched) u order by u loop
    perform mod_sales.refund_settle(found_id);
  end loop;
  perform mod_sales.payout_settle((r ->> 'document_id')::uuid, true);
  -- an order the books don't have may come to nothing with this payout: the earlier one that asked about it is brought up to date
  for found_id in
    select distinct x.document_id from pg_catalog.unnest(unmatched) u
      join mod_sales.payout_transaction x on x.business_id = b and x.order_document_id is null and x.order_ref is not null
                                         and mod_sales.order_key(x.order_ref) = mod_sales.order_key(u)
      join kernel.document d on d.business_id = b and d.id = x.document_id and d.status = 'posted'
                            and d.source = (select n.source from kernel.document n where n.business_id = b and n.id = (r ->> 'document_id')::uuid)
     where x.document_id <> (r ->> 'document_id')::uuid order by x.document_id
  loop
    perform mod_sales.payout_settle(found_id, false);
  end loop;
  return (r - 'document_id' - 'rows' - 'source')
         || pg_catalog.jsonb_build_object('unmatched', pg_catalog.to_jsonb(unmatched))
         || case when true = any (earlies) then pg_catalog.jsonb_build_object('before_first_day',
              (select pg_catalog.jsonb_build_object('rows', pg_catalog.count(*), 'net_minor', pg_catalog.sum(x.net_minor))
                 from mod_sales.payout_transaction x where x.business_id = b and x.document_id = (r ->> 'document_id')::uuid and x.early))
            else '{}'::jsonb end;
end;
$$;
