-- What a sale's paper has given away, for the rules (milestone M8, the till's guard; sales pack 1.4). Asked by the gate after the
-- command has run, in its transaction, so the command itself is in every sum. All of it is read from what the kernel wrote: a
-- paper of an earlier version is judged as one of today.
--
-- A sale and what it was exchanged for are one paper here, however long the chain: an exchange makes a new sale, and what was
-- given back before would be forgotten with each.

-- The papers of one: the first sale or the invoice, and every sale that stands by an exchange of it.
create function mod_sales.paper_family(document uuid) returns table (id uuid)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with recursive b as (select foundation.current_business() as id), up as (
    select $1 as id, 0 as n
    union all
    select k.to_document_id, up.n + 1 from up cross join b
      join kernel.document_link k on k.business_id = b.id and k.from_document_id = up.id and k.kind = 'exchange_of'
  ), down as (
    select (select up.id from up order by up.n desc limit 1) as id
    union
    select k.from_document_id from down cross join b
      join kernel.document_link k on k.business_id = b.id and k.to_document_id = down.id and k.kind = 'exchange_of'
      join kernel.document d on d.business_id = k.business_id and d.id = k.from_document_id and d.status = 'posted'
  )
  select down.id from down
$$;
revoke all on function mod_sales.paper_family(uuid) from public;

-- What a document's own money entry put into accounts by its ways to pay (in: above zero; back: below). Not a way: what a
-- customer owes (it names the party), the goods and their cost, the sales and the tax.
-- Whoever gives a sale, a payment or a refund a new money line: a line this function doesn't know counts as a way to pay when it
-- stands on the same side as the money, and every refund of such a sale then waits as one that goes another way. Leave the line out here, by
-- what it is, in the same change; the test `what_a_sale_s_entry_holds` names the accounts there are.
create function mod_sales.ways_of(document uuid, back boolean) returns table (account_id uuid, amount bigint)
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select l.account_id, pg_catalog.sum(pg_catalog.abs(l.amount_minor))::bigint
    from kernel.entry e
    join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
   where e.business_id = foundation.current_business() and e.document_id = $1 and e.kind = 'money'
     and e.reverses_entry_id is null and l.party_id is null and l.values_variant_id is null
     and case when back then l.amount_minor < 0 else l.amount_minor > 0 end
     and not exists (select 1 from kernel.account a where a.business_id = l.business_id and a.cost_account_id = l.account_id)
   group by l.account_id
$$;
revoke all on function mod_sales.ways_of(uuid, boolean) from public;

-- What a paper has given back in all, how much of it by a way it did not come in by, and how much for goods that didn't return: a
-- refund that moved none. An exchange always takes its goods back.
create function mod_sales.given_away(document uuid, out given_back bigint, out other_way bigint, out goods_not_back bigint)
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_column
declare
  b uuid := foundation.current_business();
begin
  with family as materialized (
    select f.id from mod_sales.paper_family($1) f
  ), exchanged as materialized (
    -- each exchange: its refund, its sale, and the difference: above zero it was paid in, below it went back
    select s.id as sale, r.id as refund, s.total_minor - r.total_minor as difference,
           (select w.account_id from mod_sales.ways_of(s.id, false) w limit 1) as account_id
      from family f
      join kernel.document_link k on k.business_id = b and k.from_document_id = f.id and k.kind = 'exchange_of'
      join kernel.document s on s.business_id = b and s.id = f.id and s.status = 'posted'
      join kernel.document r on r.business_id = b and r.created_event_id = s.created_event_id and r.doc_type = 'refund'
  ), refunded as materialized (
    select r.id, r.total_minor from family f
      join kernel.document_link k on k.business_id = b and k.to_document_id = f.id and k.kind = 'refund_of'
      join kernel.document r on r.business_id = b and r.id = k.from_document_id and r.status = 'posted'
     where not exists (select 1 from exchanged x where x.refund = r.id)
  ), came as (
    select w.account_id, w.amount from family f cross join lateral mod_sales.ways_of(f.id, false) w
     where not exists (select 1 from exchanged x where x.sale = f.id)
       and exists (select 1 from kernel.document d where d.business_id = b and d.id = f.id and d.doc_type = 'sale')
    union all
    select w.account_id, w.amount from family f
      join kernel.document_link k on k.business_id = b and k.to_document_id = f.id and k.kind = 'payment_for'
      join kernel.document p on p.business_id = b and p.id = k.from_document_id and p.status = 'posted'
      cross join lateral mod_sales.ways_of(p.id, false) w
    union all
    select x.account_id, x.difference from exchanged x where x.difference > 0
  ), went as (
    select w.account_id, w.amount from refunded r cross join lateral mod_sales.ways_of(r.id, true) w
    union all
    select x.account_id, -x.difference from exchanged x where x.difference < 0
  )
  select coalesce((select pg_catalog.sum(r.total_minor) from refunded r), 0)
           + coalesce((select pg_catalog.sum(-x.difference) from exchanged x where x.difference < 0), 0),
         coalesce((select pg_catalog.sum(greatest(g.amount - coalesce(c.amount, 0), 0))
                     from (select w.account_id, pg_catalog.sum(w.amount) as amount from went w group by w.account_id) g
                     left join (select c.account_id, pg_catalog.sum(c.amount) as amount from came c group by c.account_id) c
                       on c.account_id = g.account_id), 0),
         coalesce((select pg_catalog.sum(r.total_minor) from refunded r
                    where not exists (select 1 from kernel.entry e
                                       where e.business_id = b and e.document_id = r.id and e.kind = 'quantity')), 0)
    into given_back, other_way, goods_not_back;
end;
$$;
revoke all on function mod_sales.given_away(uuid) from public;

-- How much less than their cost the lines of a sale or an invoice were sold for, their tax left out: summed over the lines that
-- lose, whatever the others earn. Goods whose cost nobody knows lose nothing.
create function mod_sales.under_cost(document uuid) returns bigint
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.sum(greatest(l.cost_minor - (l.total_minor - coalesce(l.tax_minor, 0)), 0)), 0)::bigint
    from kernel.document_line l where l.business_id = foundation.current_business() and l.document_id = $1
$$;
revoke all on function mod_sales.under_cost(uuid) from public;

-- The facts of a command that has run, by its name and its answer: amounts as people write them. A document it can't find
-- fails the command: no figure is no figure of 0.
create function mod_sales.known(command text, answer jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  paper kernel.document;
  given record;
  known jsonb := '{}'::jsonb;
begin
  -- the paper given back, or the one just made
  select * into paper from kernel.document d
   where d.business_id = b
     and d.number = case when command in ('refund.record', 'exchange.record') then answer ->> 'of' else answer ->> 'document' end;
  if not found then
    perform kernel.invalid(pg_catalog.format('what %s gives away can''t be worked out: its document is not there', command));
  end if;
  if command in ('refund.record', 'exchange.record') then
    select * into given from mod_sales.given_away(paper.id);
    known := pg_catalog.jsonb_build_object('given_back', kernel.sale_money(given.given_back),
                                           'other_way', kernel.sale_money(given.other_way));
    if command = 'refund.record' then
      known := known || pg_catalog.jsonb_build_object('goods_not_back', kernel.sale_money(given.goods_not_back));
    end if;
  elsif command = 'invoice.void' then
    known := pg_catalog.jsonb_build_object('given_back', kernel.sale_money(paper.total_minor));
  end if;
  if command = 'exchange.record' then
    select * into paper from kernel.document d where d.business_id = b and d.number = answer ->> 'sale';
    if not found then
      perform kernel.invalid('what the exchange sells can''t be worked out: its sale is not there');
    end if;
  end if;
  if command in ('sale.record', 'invoice.issue', 'quote.accept', 'exchange.record') then
    known := known || pg_catalog.jsonb_build_object('under_cost', kernel.sale_money(mod_sales.under_cost(paper.id)));
  end if;
  return known;
end;
$$;
revoke all on function mod_sales.known(text, jsonb) from public;
grant execute on function mod_sales.known(text, jsonb) to ledger_app;
