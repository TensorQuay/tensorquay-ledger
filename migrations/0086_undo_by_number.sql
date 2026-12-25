-- event.reverse by the number of the paper (milestone M8). The number is what stands on a receipt; the key of the command that made
-- it is known to nobody a month later. And the answer says on which day the undoing stands and on which the first did: without
-- --effective-at a sale of last month is undone today, and last month's figures keep it.
create function kernel.undo(reversal jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  given text := reversal ->> 'event';
  by_key record;
  by_number record;
  done jsonb;
  days jsonb;
begin
  -- what is out of reach is as if it weren't there, in both ways: the words of a refusal would else tell the key of a move whose
  -- other end is another shop's, or that such a key exists
  select v.id, v.idempotency_key as key,
         (select d.number from kernel.document d where d.business_id = b and d.created_event_id = v.id order by d.number limit 1) as number
    into by_key
    from kernel.event v
   where v.business_id = b and v.idempotency_key = given and kernel.event_in_reach(v.id);
  select v.id, v.idempotency_key as key, d.number into by_number
    from kernel.document d join kernel.event v on v.business_id = d.business_id and v.id = d.created_event_id
   where d.business_id = b and d.number = pg_catalog.upper(pg_catalog.btrim(given)) and kernel.in_reach(d) and kernel.event_in_reach(v.id);
  -- a key is any text its sender chose, the number of another paper too: the owner means the paper in hand, and who sent the key
  -- means the key. Neither is guessed; each has another name that is its own
  if by_key.id <> by_number.id then
    perform kernel.refuse('event.two-names',
      pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('given', given, 'paper_key', by_number.key, 'key_paper', by_key.number)),
      pg_catalog.format('%s is the number of one paper and the key of another command. To undo the paper: --event ''%s''; to undo the other: --event %s',
                        given, by_number.key, coalesce(by_key.number, 'its id')));
  end if;
  done := kernel.reverse_event(kernel.may_be_reversed(
            case when by_key.id is null and by_number.id is not null
                 then reversal || pg_catalog.jsonb_build_object('event', by_number.key) else reversal end));
  select pg_catalog.jsonb_build_object('effective_at', e.effective_at, 'first_effective_at', f.effective_at) into days
    from kernel.entry e join kernel.entry f on f.business_id = e.business_id and f.id = e.reverses_entry_id
   where e.business_id = b and e.id::text = done ->> 'entry_id';
  return done || coalesce(days, '{}');
end;
$$;
revoke all on function kernel.undo(jsonb) from public;
grant execute on function kernel.undo(jsonb) to ledger_app;
