-- The journal's commands find nothing out of the session's reach (milestone M8, after 0070): document.move, hold.post,
-- hold.void and event.reverse named a document, a hold or an event, and could be refused with what it is before anyone
-- asked whether the actor may see it. Each now answers for one out of reach, word for word, as for one that does not
-- exist.

-- 0070's test, which says no unless it is yes: an unknown (a document without a unit) is not in reach. Its callers read
-- "if not kernel.in_reach(d)", which an unknown would pass.
create or replace function kernel.in_reach(d kernel.document) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(foundation.sees_unit(d.org_unit_id) or foundation.sees_own_event(d.business_id, d.created_event_id), false)
$$;

-- Whether an event is in reach: the session sees EVERY unit it touched, or its actor made it, where a role is scoped so.
-- The units: of its entries, held ones too; of the documents it made or moved
-- (making one writes its first status, under the same event); and of the locations its lines move,
-- since a move from one shop to another is one document, the sending shop's, and undoing it changes both. The transit
-- location does not count: goods on their way belong to the shop that sent them (the stock module's rule for where a
-- command lands). It is the one the setting names on the event's day. An event that touched no unit (a party, a setting)
-- belongs to no shop: it is in everyone's reach, and its caller says what it is.
create function kernel.event_in_reach(event uuid) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with ev as (
    select v.business_id, v.id, control.setting_on('stock.transit_location', (v.recorded_at at time zone z.time_zone)::date)
                                  ->> 'value' as transit
      from kernel.event v join foundation.business z on z.id = v.business_id
     where v.business_id = foundation.current_business() and v.id = $1
  ), units as (
    select e.org_unit_id as unit from ev join kernel.entry e on e.business_id = ev.business_id and e.event_id = ev.id
    union
    select d.org_unit_id
      from ev join kernel.document_status s on s.business_id = ev.business_id and s.event_id = ev.id
      join kernel.document d on d.business_id = s.business_id and d.id = s.document_id
    union
    select a.org_unit_id
      from ev join kernel.entry e on e.business_id = ev.business_id and e.event_id = ev.id
      join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
      join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
     where a.org_unit_id is not null and pg_catalog.upper(a.code) is distinct from pg_catalog.upper(ev.transit)
  )
  select exists (select 1 from ev)
     and (coalesce(foundation.sees_own_event(foundation.current_business(), $1), false)
          or not exists (select 1 from units u where not coalesce(foundation.sees_unit(u.unit), false)))
$$;

-- Whether a hold is in reach: the session sees its unit, or its actor made it, where a role is scoped so; and the
-- built-in job finds every hold to void it, not to post it: it voids those past their time, and the core gives it no read.
create function kernel.hold_in_reach(h kernel.entry, action text) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(foundation.sees_unit(h.org_unit_id) or foundation.sees_own_event(h.business_id, h.event_id), false)
      or (coalesce(action = 'void', false)
          and exists (select 1 from foundation.actor a
                       where a.business_id = h.business_id and a.code = 'job'
                         and a.id::text = pg_catalog.current_setting('ledger.actor_id', true)))
$$;

-- document.move (0008's): the document named, in reach.
create or replace function kernel.set_document_status(number text, to_status text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  d kernel.document;
begin
  select * into d from kernel.document x where x.business_id = b and x.number = number;
  if not found or not kernel.in_reach(d) then
    perform kernel.invalid(pg_catalog.format('there is no document %s', number));
  end if;
  perform kernel.move_document(d.id, to_status, false);
  return pg_catalog.jsonb_build_object('document', number, 'from', d.status, 'to', to_status);
end;
$$;

-- hold.post and hold.void (0044's): the hold named, in reach.
create or replace function kernel.resolve_hold(resolution jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  hold_key text := resolution ->> 'hold';
  action text := resolution ->> 'action';
  h kernel.entry;
  done record;
  held_q numeric(28, 4);
  held_m bigint;
  part_q numeric(28, 4);
  part_m bigint;
  uneven boolean;
  lines jsonb;
  posted jsonb;
  void_id uuid;
  doc_number text;
begin
  select e.* into h from kernel.entry e join kernel.event v on v.business_id = e.business_id and v.id = e.event_id
   where e.business_id = b and v.idempotency_key = hold_key
   for update of e;
  if not found or not kernel.hold_in_reach(h, action) then
    perform kernel.invalid(pg_catalog.format('there is no hold %s', hold_key));
  end if;
  if h.phase <> 'pending' then
    perform kernel.invalid(pg_catalog.format('%s is not a hold: its entry is %s', hold_key, h.phase));
  end if;
  select r.phase, v.idempotency_key into done
    from kernel.entry r join kernel.event v on v.business_id = r.business_id and v.id = r.event_id
   where r.business_id = b and r.resolves_entry_id = h.id;
  if found then
    perform kernel.refuse('hold.resolved-once',
      pg_catalog.jsonb_build_object('hold', hold_key, 'resolved', case when done.phase = 'posted' then 'posted' else 'voided' end,
        'by', done.idempotency_key),
      pg_catalog.format('the hold %s was already %s, by %s', hold_key,
        case when done.phase = 'posted' then 'posted' else 'voided' end, done.idempotency_key));
  end if;

  if action = 'post' then
    select pg_catalog.max(pg_catalog.abs(l.quantity)), pg_catalog.max(pg_catalog.abs(l.amount_minor)),
           pg_catalog.count(distinct coalesce(pg_catalog.abs(l.quantity)::text, pg_catalog.abs(l.amount_minor)::text)) > 1
      into held_q, held_m, uneven
      from kernel.entry_line l where l.business_id = b and l.entry_id = h.id;
    if resolution ? 'quantity' or resolution ? 'amount_minor' then
      if (resolution ? 'quantity') <> (h.kind = 'quantity') then
        perform kernel.invalid(pg_catalog.format('%s is a %s hold: give %s', hold_key, h.kind,
          case when h.kind = 'quantity' then 'quantity' else 'amount_minor' end));
      end if;
      if uneven then
        perform kernel.invalid(pg_catalog.format(
          'the lines of %s do not all move the same amount: only all of it can be posted', hold_key));
      end if;
      begin
        part_q := (resolution ->> 'quantity')::numeric(28, 4);
        part_m := (resolution ->> 'amount_minor')::bigint;
      exception when others then
        perform kernel.invalid(pg_catalog.format('%s is not an amount to post', coalesce(resolution ->> 'quantity', resolution ->> 'amount_minor')));
      end;
      if coalesce(part_q, part_m) <= 0 or part_q > held_q or part_m > held_m then
        perform kernel.refuse('hold.exceeded',
          pg_catalog.jsonb_build_object('hold', hold_key,
            'held', coalesce(held_q::numeric(28, 4)::text, held_m::text),
            'asked', coalesce(part_q::numeric(28, 4)::text, part_m::text)),
          pg_catalog.format('%s holds %s on each line; %s cannot be posted', hold_key,
            coalesce(held_q::numeric(28, 4)::text, held_m::text), coalesce(part_q::numeric(28, 4)::text, part_m::text)));
      end if;
    end if;
    -- the lines as held, or that much of each, scaled alike
    select pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
             'account', a.code, 'sku', x.sku, 'currency', l.currency,
             'party', p.code,
             'quantity', case when l.quantity is null then null
                         else (pg_catalog.sign(l.quantity) * coalesce(part_q, pg_catalog.abs(l.quantity)))::text end,
             'amount_minor', case when l.amount_minor is null then null
                         else pg_catalog.sign(l.amount_minor)::bigint * coalesce(part_m, pg_catalog.abs(l.amount_minor)) end))
             order by l.line_no)
      into lines
      from kernel.entry_line l
      join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
      left join kernel.item_variant x on x.business_id = l.business_id and x.id = l.variant_id
      left join kernel.party p on p.business_id = l.business_id and p.id = l.party_id
     where l.business_id = b and l.entry_id = h.id;
  end if;

  -- the whole reservation is released first, in the fixed order of the locks, so that a part post can use it
  update kernel.balance k
     set quantity_pending_out = k.quantity_pending_out - r.out_q,
         amount_pending_out_minor = k.amount_pending_out_minor - r.out_m,
         version = k.version + 1,
         updated_event_id = ev
    from (select l.account_id, l.variant_id, l.currency, l.party_id,
                 coalesce(pg_catalog.sum(case when l.quantity < 0 then -l.quantity end), 0) as out_q,
                 coalesce(pg_catalog.sum(case when l.amount_minor < 0 then -l.amount_minor end), 0) as out_m
            from kernel.entry_line l where l.business_id = b and l.entry_id = h.id
           group by l.account_id, l.variant_id, l.currency, l.party_id) r
   where k.business_id = b and k.account_id = r.account_id
     and coalesce(k.variant_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(r.variant_id, '00000000-0000-0000-0000-000000000000'::uuid)
         and coalesce(k.currency, '') = coalesce(r.currency, '')
         and coalesce(k.party_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(r.party_id, '00000000-0000-0000-0000-000000000000'::uuid)
     and (r.out_q > 0 or r.out_m > 0);

  if action = 'post' then
    -- the posted entry takes effect when the command says, or now (task 5d)
    posted := kernel.write_entry(pg_catalog.jsonb_build_object('kind', h.kind, 'lines', lines,
                                                               'effective_at', resolution -> 'effective_at'), h.id);
    doc_number := kernel.move_document(h.document_id, 'posted', true);
    return pg_catalog.jsonb_build_object('hold', hold_key, 'resolved', 'posted', 'entry_id', posted -> 'entry_id',
      'document', doc_number);
  elsif action = 'void' then
    insert into kernel.entry (business_id, event_id, kind, phase, effective_at, resolves_entry_id, document_id)
    values (b, ev, h.kind, 'void', pg_catalog.clock_timestamp(), h.id, h.document_id)
    returning id into void_id;
    doc_number := kernel.move_document(h.document_id, 'voided', true);
    return pg_catalog.jsonb_build_object('hold', hold_key, 'resolved', 'voided', 'entry_id', void_id,
      'document', doc_number);
  else
    perform kernel.invalid(pg_catalog.format('%s is not a way to resolve a hold (post or void)', coalesce(action, 'nothing')));
  end if;
  return null;
end;
$$;

-- event.reverse (0065's): the event named, in reach.
create or replace function kernel.reverse_event(reversal jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  key text := reversal ->> 'event';
  first_event uuid;
  d record;
  link record;
  undone jsonb;
  doc text;
  doc_number text;
  first_number text;
  has_null boolean;
begin
  select v.id into first_event from kernel.event v where v.business_id = b and v.idempotency_key = key;
  if first_event is null or not kernel.event_in_reach(first_event) then
    perform kernel.invalid(pg_catalog.format('there is no event %s', key));
  end if;
  -- a document undone by its own command, never by event.reverse: one with a link, from or to, of any kind (22.2.5),
  -- and one whose type's workflow has no move to reversed; refused before anything is written
  for d in
    select distinct x.id, x.number, x.doc_type
      from kernel.entry e join kernel.document x on x.business_id = e.business_id and x.id = e.document_id
     where e.business_id = b and e.event_id = first_event and e.reverses_entry_id is null and e.phase = 'posted'
  loop
    select l.kind, o.number as other into link
      from kernel.document_link l
      join kernel.document o on o.business_id = l.business_id
                            and o.id = case when l.from_document_id = d.id then l.to_document_id else l.from_document_id end
     where l.business_id = b and (l.from_document_id = d.id or l.to_document_id = d.id)
     order by l.at, o.number limit 1;
    if found then
      perform kernel.refuse('event.reverse-linked',
        pg_catalog.jsonb_build_object('event', key, 'document', d.number, 'kind', link.kind, 'linked', link.other),
        pg_catalog.format('%s is linked (%s, with %s): undo it with its own command, not event.reverse', d.number,
                          link.kind, link.other));
    end if;
    if not exists (select 1 from kernel.workflow_move m
                    where m.business_id = b and m.doc_type = d.doc_type and m.to_status = 'reversed') then
      perform kernel.refuse('event.reverse-by-command',
        pg_catalog.jsonb_build_object('event', key, 'document', d.number, 'doc_type', d.doc_type),
        pg_catalog.format('a %s is not reversed by event.reverse: its workflow has no move to reversed; undo %s with its own command',
                          d.doc_type, d.number));
    end if;
  end loop;
  undone := kernel.reverse_entries(first_event, reversal -> 'effective_at');
  for doc in select pg_catalog.jsonb_array_elements_text(undone -> 'documents') loop
    doc_number := kernel.move_document(doc::uuid, 'reversed', true);
    first_number := coalesce(first_number, doc_number);
  end loop;
  return pg_catalog.jsonb_build_object('reversed', key, 'entry_id', undone -> 'entry_id', 'document', first_number);
end;
$$;
