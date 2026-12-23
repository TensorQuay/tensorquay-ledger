-- What a command moves in money (milestone M8, after 0077). A limit on an amount was kept on the lines a journal gives and
-- on nothing else: on a sale, an invoice, a refund or a payout it was accepted and did nothing. The gate asks this after the
-- command has run, inside its transaction, so tax and discounts are in it; and a request keeps the answer, as who decides on
-- it has a limit too.

-- By what the command's handler says of itself: `document`, the total of the document its answer names; `answer`, an amount
-- of its answer, in that document's currency; `written`, the money its entries put anywhere, one side of each entry.
create function kernel.money_moved(how text, field text, answer jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  moved jsonb;
begin
  if how in ('document', 'answer') then
    select pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object('currency', d.currency,
             'amount_minor', case when how = 'document' then d.total_minor else (answer ->> field)::bigint end)) into moved
      from kernel.document d where d.business_id = b and d.number = answer ->> 'document';
    -- a figure that cannot be read is no figure of 0: a limit is not passed over
    if moved is null or moved -> 0 ->> 'amount_minor' is null or moved -> 0 ->> 'currency' is null then
      perform kernel.invalid('what this command moves cannot be read, so no limit on an amount can be kept');
    end if;
    return moved;
  end if;
  return coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('currency', x.currency, 'amount_minor', x.m)
                                               order by x.currency)
                     from (select l.currency, pg_catalog.sum(l.amount_minor) as m
                             from kernel.entry e join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
                            where e.business_id = b and e.event_id = kernel.current_event_id() and l.amount_minor > 0
                            group by l.currency) x), '[]'::jsonb);
end;
$$;
revoke all on function kernel.money_moved(text, text, jsonb) from public;
grant execute on function kernel.money_moved(text, text, jsonb) to ledger_app;

-- What a held command would move: null for a request of before.
alter table control.pending_command add column moves jsonb;
create function control.request_moves(number text, moved jsonb) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  update control.pending_command p set moves = moved
   where p.business_id = foundation.current_business() and p.number = $1 and p.status = 'pending' and p.moves is null
$$;
revoke all on function control.request_moves(text, jsonb) from public;
grant execute on function control.request_moves(text, jsonb) to ledger_app;
create function control.moves_of_request(number text) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select p.moves from control.pending_command p
   where p.business_id = foundation.current_business() and p.number = $1
$$;
revoke all on function control.moves_of_request(text) from public;
grant execute on function control.moves_of_request(text) to ledger_app;
