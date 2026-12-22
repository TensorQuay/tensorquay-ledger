-- A document out of the session's reach is not found (milestone M8, a fix after task 8b-4). The kernel's functions run
-- as the tables' owner and see every unit's documents; the reach of a write is checked by the gate only when the
-- command is done (`kernel.units_written`, and a module's landing). A command that names a document and is refused
-- before it writes was never checked, so its refusal could tell of a document the session may not see: its status,
-- its day and age (an exchange's window), its items. Each lookup by number or key now finds a document only when the
-- session may see it, by the document policy's own test (0015): its unit is one the session sees, or the actor made
-- it, where a role is scoped so. Out of reach, it answers in the lookup's own words for a document that does not
-- exist, so a made-up number and another shop's read the same. The session is the actor's sight (its read grants):
-- a role with a write grant and no read grant at a unit finds nothing there.

-- the document policy's test, for a document the kernel has found
create function kernel.in_reach(d kernel.document) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select foundation.sees_unit(d.org_unit_id) or foundation.sees_own_event(d.business_id, d.created_event_id)
$$;

-- A sale or an invoice to refund or exchange (0066's), in reach.
create or replace function kernel.refund_of_named(name text) returns kernel.document
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  d kernel.document;
begin
  select * into d from kernel.document x
   where x.business_id = b and pg_catalog.upper(x.number) = pg_catalog.upper(name) for update;
  if not found then
    select x.* into d from kernel.document x
      join kernel.event e on e.business_id = x.business_id and e.id = x.created_event_id
     where x.business_id = b and e.idempotency_key = name and x.doc_type in ('sale', 'invoice')
     order by x.number limit 1;
    if found then
      select * into d from kernel.document x where x.business_id = b and x.id = d.id for update;
    end if;
  end if;
  if d.id is null or not kernel.in_reach(d) then
    perform kernel.invalid(pg_catalog.format(
      'there is no sale or invoice %s: name it by its number or by the key of the command that made it',
      coalesce(name, '(none)')));
  end if;
  if d.doc_type = 'refund' then
    perform kernel.refuse('refund.of-not-open',
      pg_catalog.jsonb_build_object('document', d.number, 'status', d.status, 'doc_type', d.doc_type),
      pg_catalog.format('%s is a refund: a refund is undone by refund.reverse, not refunded', d.number));
  end if;
  if d.doc_type not in ('sale', 'invoice') then
    perform kernel.invalid(pg_catalog.format('%s is a %s: a refund gives back a sale or an invoice', d.number, d.doc_type));
  end if;
  if (d.doc_type = 'sale' and d.status <> 'posted')
     or (d.doc_type = 'invoice' and d.status not in ('issued', 'part_paid', 'paid')) then
    perform kernel.refuse('refund.of-not-open',
      pg_catalog.jsonb_build_object('document', d.number, 'status', d.status, 'doc_type', d.doc_type),
      pg_catalog.format('%s is %s: it takes no refund', d.number, d.status));
  end if;
  return d;
end;
$$;

-- An invoice, a quote (0065's), in reach.
create or replace function kernel.sale_document_named(doc_type text, number text) returns kernel.document
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  d kernel.document;
begin
  select * into d from kernel.document x
   where x.business_id = foundation.current_business() and pg_catalog.upper(x.number) = pg_catalog.upper(number)
     for update;
  if not found or not kernel.in_reach(d) then
    perform kernel.invalid(pg_catalog.format('there is no %s %s', pg_catalog.replace(doc_type, '_', ' '),
                                             coalesce(number, '(none)')));
  end if;
  if d.doc_type <> doc_type then
    perform kernel.invalid(pg_catalog.format('%s is a %s, not a %s', d.number, d.doc_type, doc_type));
  end if;
  return d;
end;
$$;

-- A refund undone (0066's): the refund named, in reach.
create or replace function kernel.reverse_refund(r jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  refund kernel.document;
  orig kernel.document;
  orig_id uuid;
  made record;
  other text;
  undone jsonb;
  docid text;
  standing text;
  answer jsonb;
begin
  select * into refund from kernel.document d
   where d.business_id = b and pg_catalog.upper(d.number) = pg_catalog.upper(r ->> 'refund');
  if not found or refund.doc_type <> 'refund' or not kernel.in_reach(refund) then
    perform kernel.invalid(pg_catalog.format('there is no refund %s', coalesce(r ->> 'refund', '(none)')));
  end if;
  select l.to_document_id into orig_id from kernel.document_link l
   where l.business_id = b and l.from_document_id = refund.id and l.kind = 'refund_of';
  -- 0. the document's row first, as a refund locks it
  select * into orig from kernel.document d where d.business_id = b and d.id = orig_id for update;
  -- an exchange's sale: undone with its refund, unless it was refunded itself
  for made in select d.id, d.number from kernel.document d
               where d.business_id = b and d.created_event_id = refund.created_event_id and d.id <> refund.id loop
    other := kernel.refund_posted(made.id);
    if other is not null then
      perform kernel.refuse('refund.reverse-refunded',
        pg_catalog.jsonb_build_object('refund', refund.number, 'sale', made.number, 'refunded_by', other),
        pg_catalog.format('%s was refunded by %s: undo that first', made.number, other));
    end if;
  end loop;
  undone := kernel.reverse_entries(refund.created_event_id, r -> 'effective_at');
  for docid in select pg_catalog.jsonb_array_elements_text(undone -> 'documents') loop
    perform kernel.move_document(docid::uuid, 'reversed', true);
  end loop;
  answer := pg_catalog.jsonb_build_object('document', refund.number, 'status', 'reversed', 'of', orig.number,
    'left_minor', kernel.refund_left(orig.id),
    'sale', (select d.number from kernel.document d
              where d.business_id = b and d.created_event_id = refund.created_event_id and d.doc_type = 'sale'));
  if orig.doc_type = 'invoice' then
    standing := kernel.invoice_standing(orig.id, false);
    if standing <> orig.status then
      perform kernel.move_document(orig.id, standing, true);
    end if;
    answer := answer || pg_catalog.jsonb_build_object('owed_minor', kernel.invoice_owed(orig.id), 'invoice_status', standing);
  end if;
  return pg_catalog.jsonb_strip_nulls(answer);
end;
$$;

-- A payment undone (0066's): the payment named, in reach.
create or replace function kernel.reverse_payment(p jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  payment kernel.document;
  invoice kernel.document;
  invoice_id uuid;
  owed bigint;
  moved_to text;
  refund text;
begin
  select * into payment from kernel.document x
   where x.business_id = b and pg_catalog.upper(x.number) = pg_catalog.upper(p ->> 'payment');
  if not found or payment.doc_type <> 'payment' or not kernel.in_reach(payment) then
    perform kernel.invalid(pg_catalog.format('there is no payment %s', coalesce(p ->> 'payment', '(none)')));
  end if;
  select l.to_document_id into invoice_id from kernel.document_link l
   where l.business_id = b and l.from_document_id = payment.id and l.kind = 'payment_for';
  -- 0. the invoice's row, before anything else (22.2.4)
  select * into invoice from kernel.document x where x.business_id = b and x.id = invoice_id for update;
  refund := kernel.refund_posted(invoice.id);
  if refund is not null then
    perform kernel.refuse('payment.reverse-refunded',
      pg_catalog.jsonb_build_object('payment', payment.number, 'invoice', invoice.number, 'refund', refund),
      pg_catalog.format('%s has a refund posted, %s: undo it before %s', invoice.number, refund, payment.number));
  end if;
  perform kernel.reverse_entries(payment.created_event_id, null);
  perform kernel.move_document(payment.id, 'reversed', true);
  owed := kernel.invoice_owed(invoice.id);
  moved_to := case when owed = invoice.total_minor then 'issued' else 'part_paid' end;
  if invoice.status <> moved_to then
    perform kernel.move_document(invoice.id, moved_to, true);
  end if;
  return pg_catalog.jsonb_build_object('document', payment.number, 'status', 'reversed', 'invoice', invoice.number,
    'owed_minor', owed, 'invoice_status', moved_to);
end;
$$;
