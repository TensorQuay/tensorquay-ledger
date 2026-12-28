-- A row of a file whose request has ended is no longer said to wait (milestone M8). A row's command that a rule holds leaves its
-- request under the row's key. When nobody decided it in time, or it was approved and the books refused it (the shelf was empty by then), the
-- key was taken for good, and the row was answered "held for approval already" each time its file was applied. Such a row is asked again
-- now, under the next key: the row's own, then the same with `:2`, `:3`. What a person said no to, or who asked took back, stays out,
-- and the answer says who. So does what was closed as the person it named was erased.

-- A request is found by the event that asked for it: once for each row of a page.
create index pending_command_request_event on control.pending_command (business_id, request_event_id);

-- How a request ended, for who sends its command again: {request, status, by?, withdrawn, erased}; null when there is none. Of one that was
-- approved and booked also {event, documents}: the event that booked it, as approval.get names it, and the numbers of the documents it made,
-- those the session reaches. No amount and no cost: the answer to a command sent again is read by who asked, whatever they may see.
create function control.request_end(number text) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.jsonb_build_object('request', p.number, 'status', p.status, 'by', a.code,
           -- taken back by who asked, or by the person it was asked for
           'withdrawn', p.status = 'rejected' and coalesce(p.decided_by in (p.proposed_by, p.on_behalf_of), false),
           -- an erasure closes what names the person, and nobody decided it (0080)
           'erased', p.status <> 'pending' and p.decided_by is null)
         || case when p.status = 'committed' then pg_catalog.jsonb_build_object(
              'event', pg_catalog.jsonb_build_object('seq', v.seq, 'command', v.command, 'key', v.idempotency_key),
              'documents', (select coalesce(pg_catalog.jsonb_agg(d.number order by d.id), '[]'::jsonb) from kernel.document d
                             where d.business_id = p.business_id and d.created_event_id = p.decided_event_id and kernel.in_reach(d)))
            else '{}'::jsonb end
    from control.pending_command p
    left join foundation.actor a on a.business_id = p.business_id and a.id = p.decided_by
    left join kernel.event v on v.business_id = p.business_id and v.id = p.decided_event_id
   where p.business_id = foundation.current_business() and p.number = request_end.number
$$;

-- keys: the keys of a page's rows, in their order -> for each {key, ended}: the key its command runs under now, or ran under; and
-- how its request ended, when that is the last word.
create function control.row_tries(keys jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  base text;
  try text;
  n integer;
  asked record;
  ended jsonb;
  tries jsonb[] := '{}';
begin
  for base in select k.value from pg_catalog.jsonb_array_elements_text(keys) with ordinality k(value, place) order by k.place loop
    n := 1;
    try := base;
    ended := null;
    loop
      select q.number, q.status, q.decided_by into asked
        from kernel.event ev
        join control.pending_command q on q.business_id = ev.business_id and q.request_event_id = ev.id
       where ev.business_id = b and ev.idempotency_key = try and ev.command = 'approval.request';
      -- never asked, or done without asking; it waits; it was approved and done
      exit when not found or asked.status in ('pending', 'committed');
      if asked.status = 'rejected' or asked.decided_by is null then
        ended := control.request_end(asked.number);
        exit;
      end if;
      -- expired, or approved and then refused by the books: asked again
      n := n + 1;
      try := base || ':' || n;
    end loop;
    tries := pg_catalog.array_append(tries, pg_catalog.jsonb_build_object('key', try, 'ended', ended));
  end loop;
  return pg_catalog.to_jsonb(tries);
end;
$$;

grant execute on function control.request_end(text) to ledger_app;
grant execute on function control.row_tries(jsonb) to ledger_app;
