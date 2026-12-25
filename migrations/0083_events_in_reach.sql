-- The feed of events shows a session the events in its reach (milestone M8, after 0074): event.list gave every event,
-- inputs and results, to whoever held it, at whatever unit it was granted. And a reference recorded twice names the
-- first document only to who may see it; so does a linked document that event.reverse refuses.

-- The units an event touched: 0071's list, in a function of its own, so that finding an event (event.reverse) and
-- listing it (event.list) cannot disagree.
create function kernel.event_units(event uuid) returns setof uuid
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
  )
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
$$;
revoke all on function kernel.event_units(uuid) from public;

-- 0071's, over kernel.event_units: every unit in sight, or the actor's own; one that touched no unit is in reach.
create or replace function kernel.event_in_reach(event uuid) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select exists (select 1 from kernel.event v where v.business_id = foundation.current_business() and v.id = $1)
     and (coalesce(foundation.sees_own_event(foundation.current_business(), $1), false)
          or not exists (select 1 from kernel.event_units($1) u where not coalesce(foundation.sees_unit(u), false)))
$$;

-- Whether event.list shows an event: as above, but one that touched no unit (a party, a setting, a held request, with
-- what it asks) only to a session that sees everything: its inputs may speak of any shop.
create function kernel.event_listed(event uuid) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.current_setting('ledger.scope', true), '') = 'all'
      or (kernel.event_in_reach($1)
          and (exists (select 1 from kernel.event_units($1))
               or coalesce(foundation.sees_own_event(foundation.current_business(), $1), false)))
$$;
revoke all on function kernel.event_listed(uuid) from public;
grant execute on function kernel.event_listed(uuid) to ledger_app;

-- kernel.make_document (0064's): the first document of a reference named only where it is in reach.
create or replace function kernel.make_document(doc jsonb) returns table (id uuid, number text)
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  doc_type text := doc ->> 'doc_type';
  status text := coalesce(doc ->> 'status', 'posted');
  effective timestamptz;
  unit uuid;
  the_unit record;
  total bigint;
  tax bigint;
  doc_id uuid;
  doc_number text;
  violated text;
  first_number text;
  party uuid;
begin
  if doc_type is null or doc_type !~ '^[a-z][a-z0-9_]{0,30}$' then
    perform kernel.invalid('a document needs a type');
  end if;
  begin
    effective := coalesce((doc ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
    unit := (doc ->> 'unit')::uuid;
    total := (doc ->> 'total_minor')::bigint;
    tax := (doc ->> 'tax_minor')::bigint;
  exception when others then
    perform kernel.invalid('a document has a time, a unit and whole amounts in minor units');
  end;
  if (total is null) <> (tax is null) or (total is not null and doc ->> 'currency' is null) then
    perform kernel.invalid('a document''s total, tax and currency come together');
  end if;
  if (doc ->> 'source' is null) <> (doc ->> 'outside_ref' is null) then
    perform kernel.invalid('a document''s source and outside reference come together');
  end if;
  -- a merged party leads to its survivor, as the kernel's lines do
  if doc ->> 'party' is not null then
    select coalesce(p.merged_into_id, p.id) into party from kernel.party p
     where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(doc ->> 'party');
    if party is null then
      perform kernel.invalid(pg_catalog.format('the party %s does not exist', doc ->> 'party'));
    end if;
  end if;
  if unit is null then
    select u.id into unit from foundation.org_unit u where u.business_id = b and u.parent_id is null;
  end if;
  select u.code, u.status into the_unit from foundation.org_unit u where u.business_id = b and u.id = unit for share;
  if not found then
    perform kernel.invalid('a document needs a unit');
  end if;
  if 'closed' = the_unit.status then
    perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', the_unit.code),
      pg_catalog.format('the unit %s is closed: it takes no new document', the_unit.code));
  end if;
  doc_number := kernel.next_number(doc_type);
  begin
    insert into kernel.document (business_id, doc_type, number, status, effective_at, created_event_id, org_unit_id,
                                 currency, total_minor, tax_minor, source, outside_ref, party_id)
    values (b, doc_type, doc_number, status, effective, ev, unit,
            doc ->> 'currency', total, tax, doc ->> 'source', doc ->> 'outside_ref', party)
    returning document.id into doc_id;
  exception when unique_violation then
    get stacked diagnostics violated = constraint_name;
    if violated is distinct from 'document_outside_ref' then
      raise;
    end if;
    -- the first to take the reference has committed: it is seen now. Its number is told to who may see it; that the
    -- reference is taken is told to all, as it is recorded once in the business
    select d.number into first_number from kernel.document d
     where d.business_id = b and d.source = doc ->> 'source' and d.outside_ref = doc ->> 'outside_ref'
       and kernel.in_reach(d);
    if first_number is null then
      perform kernel.refuse('document.outside-ref-taken',
        pg_catalog.jsonb_build_object('source', doc ->> 'source', 'outside_ref', doc ->> 'outside_ref'),
        pg_catalog.format('%s %s is already recorded', doc ->> 'source', doc ->> 'outside_ref'));
    end if;
    perform kernel.refuse('document.outside-ref-taken',
      pg_catalog.jsonb_build_object('source', doc ->> 'source', 'outside_ref', doc ->> 'outside_ref', 'document', first_number),
      pg_catalog.format('%s %s is already recorded as %s', doc ->> 'source', doc ->> 'outside_ref', first_number));
  end;
  insert into kernel.document_status (business_id, document_id, seq, status, event_id)
  values (b, doc_id, 1, status, ev);
  return query select doc_id, doc_number;
end;
$$;

-- event.reverse (0071's): the document a linked one is linked with, named only where it is in reach.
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
    -- the linked document may be another shop's (goods that left here and arrived there): its number only where it is in reach
    select l.kind, case when kernel.in_reach(o) then o.number end as other into link
      from kernel.document_link l
      join kernel.document o on o.business_id = l.business_id
                            and o.id = case when l.from_document_id = d.id then l.to_document_id else l.from_document_id end
     where l.business_id = b and (l.from_document_id = d.id or l.to_document_id = d.id)
     order by l.at, o.number limit 1;
    if found then
      perform kernel.refuse('event.reverse-linked',
        pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('event', key, 'document', d.number, 'kind', link.kind,
                                                                   'linked', link.other)),
        pg_catalog.format('%s is linked (%s%s): undo it with its own command, not event.reverse', d.number,
                          link.kind, coalesce(', with ' || link.other, '')));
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
