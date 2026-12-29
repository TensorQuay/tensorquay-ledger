-- An order that was cancelled before any file of orders had it is never booked, and rightly: nothing was sold. But its charge and its refund
-- stand in the platform's payouts, and the payout asked a person to bring in that order's file, which changes nothing: a question nobody
-- could answer, after nearly every payout (milestone M8).
--
-- Rows of an order the books don't have, which come to nothing together, ask nobody. Until the refund has come, in the same payout or a later
-- one, the charge is asked about as before: the clearing account holds that money. 0010's three functions with that alone; the preview
-- asks nothing that the payout then doesn't.

-- What a platform charged and gave back for an order the books don't have, over all its payouts there are; null without a row.
create function mod_sales.of_no_order(platform text, ref text) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select case when pg_catalog.count(*) > 0 then
           pg_catalog.jsonb_build_object('minor', pg_catalog.sum(t.amount_minor), 'refund', pg_catalog.bool_or(t.kind = 'refund')) end
    from mod_sales.payout_transaction t
    join kernel.document p on p.business_id = t.business_id and p.id = t.document_id and p.source = platform and p.status = 'posted'
   where t.business_id = foundation.current_business() and t.order_document_id is null and t.order_ref is not null
     and mod_sales.order_key(t.order_ref) = mod_sales.order_key(ref) and t.kind in ('charge', 'refund')
$$;
revoke all on function mod_sales.of_no_order(text, text) from public;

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
  about jsonb;
begin
  select d.number, d.source into number, platform from kernel.document d where d.business_id = b and d.id = payout;
  select pg_catalog.string_agg(t.words, ', ' order by t.place) filter (where t.place <= 10)
         || case when pg_catalog.count(*) > 10 then pg_catalog.format(' and %s more', pg_catalog.count(*) - 10) else '' end into asked
    from (select pg_catalog.concat_ws(' ', x.platform_type, x.order_ref, kernel.sale_money(x.amount_minor)) as words,
                 pg_catalog.row_number() over (order by x.line_no) as place
            from mod_sales.payout_transaction x
           where x.business_id = b and x.document_id = payout and x.platform_type is not null and x.platform_type <> 'reserved_funds'
             and (x.kind = 'adjustment' or (x.order_ref is not null and x.order_document_id is null
                                            and mod_sales.of_no_order(platform, x.order_ref) is distinct from
                                                '{"minor": 0, "refund": true}'::jsonb))) t;
  if asked is null then
    update control.task t set status = 'closed', closed_event_id = kernel.current_event_id(), note = 'nothing of it is left to ask'
     where t.business_id = b and t.kind = 'flag' and t.subject_key = 'sales.payout:' || number and t.status = 'open';
    return;
  end if;
  words := pg_catalog.format('%s has rows nobody can place: %s. An order the books don''t have: bring in its file. Anything else: what was it? '
                             'Until it is booked where it belongs, the clearing account keeps it', number, asked);
  about := pg_catalog.jsonb_build_object('document', number, 'rows', asked);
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
begin
  select (pg_catalog.now() at time zone x.time_zone)::date into today from foundation.business x where x.id = b;
  if m ->> 'paid_on' ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}$' and (m ->> 'paid_on')::date > today then
    perform kernel.invalid(pg_catalog.format('paid_on: %s is in the future (today is %s): record it when it is paid',
                                             m ->> 'paid_on', today));
  end if;
  r := kernel.record_payout(pg_catalog.jsonb_build_object(
    'reference', m ->> 'reference', 'paid_on', m ->> 'paid_on', 'transactions', m -> 'transactions',
    'net', m ->> 'net', 'source', m ->> 'source', 'currency', m ->> 'currency', 'again', m ->> 'again'));
  for t in select * from pg_catalog.jsonb_array_elements(r -> 'rows') loop
    found_id := null;
    if t ->> 'order' is not null then
      found_id := mod_sales.order_found(m ->> 'source', t ->> 'order');
      if found_id is null and not (t ->> 'order' = any (unmatched)) then
        unmatched := unmatched || (t ->> 'order');
      end if;
    end if;
    insert into mod_sales.payout_transaction (business_id, document_id, line_no, kind, order_ref, amount_minor,
                                              fee_minor, net_minor, order_document_id, platform_type)
    values (b, (r ->> 'document_id')::uuid, (t ->> 'line')::integer, t ->> 'kind', t ->> 'order',
            (t ->> 'amount_minor')::bigint, (t ->> 'fee_minor')::bigint, (t ->> 'net_minor')::bigint, found_id,
            m -> 'transactions' -> ((t ->> 'line')::integer - 1) ->> 'platform_type');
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
         || pg_catalog.jsonb_build_object('unmatched', pg_catalog.to_jsonb(unmatched));
end;
$$;

create or replace function mod_sales.payouts_known(m jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ours text := (m ->> 'source') || '-payouts';
  reference text;
  here uuid;
  held jsonb := '[]'::jsonb;
begin
  for reference in select * from pg_catalog.jsonb_array_elements_text(m -> 'payouts') loop
    here := null;
    select d.id into here from kernel.document d
     where d.business_id = b and d.doc_type = 'payout' and d.source = ours
       and d.outside_ref = any (array[reference, pg_catalog.upper(reference), pg_catalog.lower(reference)])
     order by (d.status not in ('reversed', 'voided')) desc, d.id desc limit 1;
    held := held || pg_catalog.jsonb_build_array(coalesce(mod_sales.payout_said(here) || '{"known": true}'::jsonb, '{}'::jsonb)
      || pg_catalog.jsonb_build_object('elsewhere', (select coalesce(pg_catalog.jsonb_agg(mod_sales.payout_said(d.id) order by d.id), '[]'::jsonb)
           from kernel.document d
          where d.business_id = b and d.doc_type = 'payout' and d.source is distinct from ours and d.status not in ('reversed', 'voided')
            and d.outside_ref = any (array[reference, pg_catalog.upper(reference), pg_catalog.lower(reference)]))));
  end loop;
  return pg_catalog.jsonb_build_object('payouts', held,
    'payouts_in_file', case when m ->> 'column' is null then 1 else
      (select pg_catalog.count(distinct pg_catalog.upper(nullif(pg_catalog.btrim(r.cells ->> ((m ->> 'column')::int - 1)), '')))
         from control.import_row r where r.business_id = b and r.batch_code = m ->> 'batch') end,
    'currency', (select a.currency from kernel.account a join foundation.business x on x.id = a.business_id
                  where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(
                        kernel.sale_setting('sales.payout_clearing_account', (pg_catalog.now() at time zone x.time_zone)::date))),
    -- what those of its orders the books don't have come to in the payouts there are already: with the file's rows it may be nothing
    'before', (select coalesce(pg_catalog.jsonb_object_agg(w.word, e.held), '{}'::jsonb)
                 from (select distinct x.word from pg_catalog.jsonb_array_elements_text(m -> 'orders') x(word)) w
                cross join lateral mod_sales.of_no_order(ours, w.word) e(held)
                where e.held is not null and mod_sales.order_found(m ->> 'source', w.word) is null),
    'unfound', (select coalesce(pg_catalog.jsonb_agg(distinct w.word), '[]'::jsonb) from pg_catalog.jsonb_array_elements_text(m -> 'orders') w(word)
                 where mod_sales.order_found(m ->> 'source', w.word) is null));
end;
$$;
