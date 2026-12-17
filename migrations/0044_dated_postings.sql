-- M7, task 5d: a posting says when it takes effect (design m7-shared-services.md, "Task 5d in detail").
--
-- hold.post and event.reverse wrote their entry at the service's clock, always. A business posts yesterday's leave
-- today, an import brings in a past, a simulated year is replayed in a minute: the caller may now say when the entry
-- takes effect, as journal.post lets it. Not given, it is the service's clock, as before.
--
-- Each function is its latest definition (kernel.resolve_hold from 0035, kernel.reverse_event from 0009) with one
-- change: the entry it writes is given the command's effective_at. kernel.write_entry reads it, and refuses a time
-- that does not read.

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
  if not found then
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
  o kernel.entry;
  done text;
  lines jsonb;
  written jsonb;
  doc_number text;
begin
  select v.id into first_event from kernel.event v where v.business_id = b and v.idempotency_key = key;
  if first_event is null then
    perform kernel.invalid(pg_catalog.format('there is no event %s', key));
  end if;
  select e.* into o from kernel.entry e
   where e.business_id = b and e.event_id = first_event and e.phase = 'posted' and e.reverses_entry_id is null
   for update;
  if not found then
    perform kernel.invalid(pg_catalog.format(
      '%s cannot be reversed: it posted no entry (a hold is voided; records come with their own commands)', key));
  end if;
  select v.idempotency_key into done from kernel.entry r join kernel.event v on v.business_id = r.business_id and v.id = r.event_id
   where r.business_id = b and r.reverses_entry_id = o.id;
  if done is not null then
    perform kernel.refuse('event.reversed-once', pg_catalog.jsonb_build_object('event', key, 'by', done),
      pg_catalog.format('%s was already reversed, by %s', key, done));
  end if;
  select pg_catalog.jsonb_agg(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
           'account', a.code, 'sku', x.sku, 'currency', l.currency, 'party', p.code,
           'quantity', (-l.quantity)::text, 'amount_minor', -l.amount_minor)) order by l.line_no)
    into lines
    from kernel.entry_line l
    join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
    left join kernel.item_variant x on x.business_id = l.business_id and x.id = l.variant_id
    left join kernel.party p on p.business_id = l.business_id and p.id = l.party_id
   where l.business_id = b and l.entry_id = o.id;
  -- the reversal takes effect when the command says, or now (task 5d)
  written := kernel.write_entry(pg_catalog.jsonb_build_object('kind', o.kind, 'lines', lines, 'reverses_entry_id', o.id,
                                                              'effective_at', reversal -> 'effective_at'), null);
  doc_number := kernel.move_document(o.document_id, 'reversed', true);
  -- the event written last in this transaction points to the first
  perform pg_catalog.set_config('ledger.reverses_event_id', first_event::text, true);
  return pg_catalog.jsonb_build_object('reversed', key, 'entry_id', written -> 'entry_id', 'document', doc_number);
end;
$$;
