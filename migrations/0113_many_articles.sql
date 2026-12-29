-- A shop with many articles, and one with years of papers (milestone M8). Run with 20,000 of them, a delivery of 100 new ones and the nightly comparison went over the time
-- limit, and so did an order file of 5,000 lines: each article asked for was looked for among all there are. What is asked of one article, one
-- item or one outside code is found by an index now, and what is asked of all of them is laid together once.

-- the lines of an account, and those of one article in it: in place of 0002's of the account alone
create index entry_line_account_variant_key on kernel.entry_line (business_id, account_id, variant_id);
drop index kernel.entry_line_account_key;
-- the lines by which goods came in, which a delivery and an undoing ask of an article: not every one by which it was sold
create index entry_line_came_in on kernel.entry_line (business_id, values_variant_id) where values_quantity > 0;
-- the outside codes of one record: asked for each row of a file
create index external_id_record_key on kernel.external_id (business_id, record_id);
-- the variants of one item: asked for each item of a list
create index item_variant_item_key on kernel.item_variant (business_id, item_id);

-- a shop some months old: what a command looks for in its papers, events and entries, each found without reading them all. A paper is named by
-- its number, small letters or not
create index document_number_as_typed on kernel.document (business_id, upper(number));
-- the papers of one customer, and who was merged into them
create index document_party_key on kernel.document (business_id, party_id) where party_id is not null;
create index party_merged_key on kernel.party (business_id, merged_into_id) where merged_into_id is not null;
-- the entries of one paper
create index entry_document_key on kernel.entry (business_id, document_id) where document_id is not null;
-- the holds, which the service looks through every few seconds for one that is due
create index entry_pending_key on kernel.entry (business_id, expires_at) where phase = 'pending';
-- the night's checkpoints, for the last one
create index event_checkpoints on kernel.event (business_id, seq) where command = 'audit.checkpoint';

-- kernel.current_event_id() makes the event's id when there is none, so it is volatile: compared with it, every entry of the shop was read to
-- find the two of this event. Asked once, before, it is a key like any other. And what may be undone is named by its key only, as
-- kernel.reverse_event takes it. The entry that an undoing has just written is looked for by its key too, not by the key's text. Five functions, by
-- their own text: nothing else in them moves, and a text that isn't there stops the upgrade
do $$
declare
  f record;
  said text;
begin
  for f in select * from (values
      ('kernel.cost_fits(uuid,text,numeric,bigint,text,uuid)', 'e.event_id = kernel.current_event_id()', 'e.event_id = (select kernel.current_event_id())'),
      ('kernel.money_moved(text,text,jsonb)', 'e.event_id = kernel.current_event_id()', 'e.event_id = (select kernel.current_event_id())'),
      ('kernel.undo(jsonb)', 'e.event_id = kernel.current_event_id()', 'e.event_id = (select kernel.current_event_id())'),
      ('kernel.undo(jsonb)', 'e.id::text = done ->> ''entry_id''', 'e.id = (done ->> ''entry_id'')::uuid'),
      ('kernel.reverse_entries(uuid,jsonb)', 'e.id::text = first_written ->> ''entry_id''', 'e.id = (first_written ->> ''entry_id'')::uuid'),
      ('kernel.may_be_reversed(jsonb)', '(e.id::text = reversal ->> ''event'' or e.idempotency_key = reversal ->> ''event'')', 'e.idempotency_key = reversal ->> ''event''')
    ) x(name, was, becomes) loop
    said := pg_catalog.pg_get_functiondef(f.name::regprocedure);
    if pg_catalog.length(said) - pg_catalog.length(pg_catalog.replace(said, f.was, '')) <> pg_catalog.length(f.was) then
      raise exception '% does not say once: %', f.name, f.was;
    end if;
    execute pg_catalog.replace(said, f.was, f.becomes);
  end loop;
end;
$$;

-- 0104's, laid together by one grouping
create or replace function kernel.reconcile(b uuid) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with posted as (
    select l.account_id, l.variant_id, l.currency, l.party_id,
           pg_catalog.sum(l.quantity) as q, pg_catalog.sum(l.amount_minor) as m
      from kernel.entry_line l
      join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
     where l.business_id = b and e.phase = 'posted'
     group by 1, 2, 3, 4),
  pending as (
    select l.account_id, l.variant_id, l.currency, l.party_id,
           pg_catalog.sum(case when l.quantity < 0 then -l.quantity end) as q,
           pg_catalog.sum(case when l.amount_minor < 0 then -l.amount_minor end) as m
      from kernel.entry_line l
      join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
     where l.business_id = b and e.phase = 'pending'
       and not exists (select 1 from kernel.entry r where r.business_id = e.business_id and r.resolves_entry_id = e.id)
     group by 1, 2, 3, 4),
  -- each figure in a row of its own, then one row for each account, article, currency and party: read once and laid together. Compared row by
  -- row, every article of a place against every other, 14,000 articles in one place took half a minute
  compared as (
    select x.account_id, x.variant_id, x.currency, x.party_id,
           pg_catalog.max(x.quantity_posted) as quantity_posted, pg_catalog.max(x.amount_posted_minor) as amount_posted_minor,
           pg_catalog.max(x.quantity_pending_out) as quantity_pending_out,
           pg_catalog.max(x.amount_pending_out_minor) as amount_pending_out_minor,
           pg_catalog.max(x.posted_q) as posted_q, pg_catalog.max(x.posted_m) as posted_m,
           pg_catalog.max(x.pending_q) as pending_q, pg_catalog.max(x.pending_m) as pending_m
      from (select k.account_id, k.variant_id, k.currency, k.party_id, k.quantity_posted, k.amount_posted_minor, k.quantity_pending_out,
                   k.amount_pending_out_minor, null::numeric as posted_q, null::numeric as posted_m, null::numeric as pending_q,
                   null::numeric as pending_m
              from kernel.balance k where k.business_id = b
            union all
            select p.account_id, p.variant_id, p.currency, p.party_id, null, null, null, null, p.q, p.m, null, null from posted p
            union all
            select h.account_id, h.variant_id, h.currency, h.party_id, null, null, null, null, null, null, h.q, h.m from pending h) x
     group by x.account_id, x.variant_id, x.currency, x.party_id),
  differences as (
    select c.*, 'posted' as figure,
           case when c.currency is not null then pg_catalog.to_jsonb(coalesce(c.amount_posted_minor, 0)::text)
                else pg_catalog.to_jsonb(coalesce(c.quantity_posted, 0)::text) end as said,
           case when c.currency is not null then pg_catalog.to_jsonb(coalesce(c.posted_m, 0)::text)
                else pg_catalog.to_jsonb(coalesce(c.posted_q, 0)::text) end as summed,
           kernel.figure_words(c.currency, c.amount_posted_minor, c.quantity_posted) as said_words,
           kernel.figure_words(c.currency, c.posted_m, c.posted_q) as summed_words
      from compared c
     where coalesce(c.quantity_posted, 0) <> coalesce(c.posted_q, 0)
        or coalesce(c.amount_posted_minor, 0) <> coalesce(c.posted_m, 0)
    union all
    select c.*, 'pending_out',
           case when c.currency is not null then pg_catalog.to_jsonb(coalesce(c.amount_pending_out_minor, 0)::text)
                else pg_catalog.to_jsonb(coalesce(c.quantity_pending_out, 0)::text) end,
           case when c.currency is not null then pg_catalog.to_jsonb(coalesce(c.pending_m, 0)::text)
                else pg_catalog.to_jsonb(coalesce(c.pending_q, 0)::text) end,
           kernel.figure_words(c.currency, c.amount_pending_out_minor, c.quantity_pending_out),
           kernel.figure_words(c.currency, c.pending_m, c.pending_q)
      from compared c
     where coalesce(c.quantity_pending_out, 0) <> coalesce(c.pending_q, 0)
        or coalesce(c.amount_pending_out_minor, 0) <> coalesce(c.pending_m, 0)),
  -- a valuation is the sum of its variant's posted valued lines (M8, task 2b)
  valued as (
    select l.values_variant_id as variant_id, pg_catalog.sum(l.amount_minor) as m
      from kernel.entry_line l
      join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
     where l.business_id = b and e.phase = 'posted' and l.values_variant_id is not null
     group by 1),
  valuation_differences as (
    select x.variant_id, x.account_id, x.currency, x.amount_minor as said, coalesce(v.m, 0) as summed
      from kernel.valuation x
      left join valued v on v.variant_id = x.variant_id
     where x.business_id = b and x.amount_minor <> coalesce(v.m, 0)),
  -- a valuation may add up and still make no sense: a value where nothing is, goods worth less than nothing, or units below zero that
  -- aren't booked at the cost the next delivery settles them against (M8)
  there as (
    select x.*, coalesce(h.units, 0) as units
      from kernel.valuation x
      left join (select k.variant_id, pg_catalog.sum(k.quantity_posted) as units from kernel.balance k
                   join kernel.account a on a.business_id = k.business_id and a.id = k.account_id and a.kind = 'quantity'
                  where k.business_id = b group by k.variant_id) h on h.variant_id = x.variant_id
     where x.business_id = b),
  senseless as (
    select t.*, case when t.units < 0 then pg_catalog.round(coalesce(t.below_zero_cost_minor, 0) * t.units)::bigint else 0 end as fits
      from there t
     where (t.units = 0 and t.amount_minor <> 0) or (t.units > 0 and t.amount_minor < 0)
        or (t.units < 0 and pg_catalog.abs(t.amount_minor - coalesce(t.below_zero_cost_minor, 0) * t.units) > 1 - t.units))
  select coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
           'account', a.code, 'sku', v.sku, 'currency', d.currency, 'party', p.code, 'figure', d.figure,
           'balance', d.said, 'lines', d.summed, 'balance_words', d.said_words, 'lines_words', d.summed_words))
           order by a.code, v.sku, d.currency, p.code, d.figure)
    from differences d
    join kernel.account a on a.business_id = b and a.id = d.account_id
    left join kernel.item_variant v on v.business_id = b and v.id = d.variant_id
    left join kernel.party p on p.business_id = b and p.id = d.party_id), '[]'::jsonb)
    || coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'account', a.code, 'sku', v.sku, 'currency', w.currency, 'figure', 'valuation',
           'balance', pg_catalog.to_jsonb(w.said::text), 'lines', pg_catalog.to_jsonb(w.summed::text),
           'balance_words', kernel.figure_words(w.currency, w.said, null::numeric),
           'lines_words', kernel.figure_words(w.currency, w.summed, null::numeric))
           order by a.code, v.sku)
    from valuation_differences w
    join kernel.account a on a.business_id = b and a.id = w.account_id
    join kernel.item_variant v on v.business_id = b and v.id = w.variant_id), '[]'::jsonb)
    || coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'account', a.code, 'sku', v.sku, 'currency', w.currency, 'figure', 'worth',
           'balance', pg_catalog.to_jsonb(w.amount_minor::text), 'lines', pg_catalog.to_jsonb(w.fits::text),
           'balance_words', kernel.figure_words(w.currency, w.amount_minor, null::numeric),
           'lines_words', kernel.figure_words(w.currency, w.fits, null::numeric))
           order by a.code, v.sku)
    from senseless w
    join kernel.account a on a.business_id = b and a.id = w.account_id
    join kernel.item_variant v on v.business_id = b and v.id = w.variant_id), '[]'::jsonb)
$$;
