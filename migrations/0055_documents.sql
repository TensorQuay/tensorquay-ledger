-- 0055: documents in the kernel (milestone M8, task 2a; docs/design/m8-shop-track.md, section 14; decision 0015).
--
-- A sale, a refund or an exchange is a document of trade: its own number, its totals, its lines, its links to other
-- documents, and its entries under it. These are the kernel's steps for that, for the kernel's own `record_*`
-- functions (tasks 4 and 5); none of them is granted to the service, so a gate or a module can't make a bare document.
--
-- 1. write_entry takes a document_id from the kernel: the entry goes under that document, which must have been made by
--    the current event (rule entry.own-document). post_entry strips it, as it strips reverses_entry_id.
-- 2. make_document makes a document with its totals and, from an outside system, its source and reference; a reference
--    is taken once per source (rule document.outside-ref-taken), guarded by a unique index.
-- 3. next_number takes every number, in type order within an event (bytewise), so two events never wait on each
--    other's counters and a refused event loses no number.
-- 4. write_document_lines writes a document's lines once, in its own event (rule document.lines-in-own-event); they add
--    up to its total and its tax (rule document.lines-add-up). A document with a total and no lines does not commit.
-- 5. document_link (unchangeable) and link_kind, the links a business allows; link_documents makes a link from a
--    document of the current event (rules document.link-in-own-event, document.link-kind).

-- ---------------------------------------------------------------- the tables

alter table kernel.document
  add column currency     text check (currency ~ '^[A-Z]{3}$'),
  add column total_minor  bigint,
  add column tax_minor    bigint,
  add column source       text check (source ~ '^[a-z][a-z0-9_-]{0,30}$'),
  add column outside_ref  text check (pg_catalog.length(outside_ref) between 1 and 200),
  add constraint document_outside_ref_whole check ((source is null) = (outside_ref is null)),
  add constraint document_totals_whole check ((total_minor is null) = (tax_minor is null)
                                              and (total_minor is null or currency is not null));
-- the guard of an outside reference: two at once can't both pass
create unique index document_outside_ref on kernel.document (business_id, source, outside_ref) where source is not null;

alter table kernel.document_line
  add column tax_code              text,
  add column tax_rate              numeric(9, 4),
  add column tax_minor             bigint,
  add column discount_minor        bigint not null default 0,
  add column order_discount_minor  bigint not null default 0;

-- the links a business allows: a kind, from one type of document to another (the installer's link-kinds section)
create table kernel.link_kind (
  business_id    uuid not null references foundation.business (id),
  kind           text not null check (kind ~ '^[a-z][a-z0-9_]{0,30}$'),
  from_doc_type  text not null,
  to_doc_type    text not null,
  primary key (business_id, kind, from_doc_type, to_doc_type)
);

create table kernel.document_link (
  business_id       uuid not null references foundation.business (id),
  from_document_id  uuid not null,
  to_document_id    uuid not null,
  kind              text not null,
  event_id          uuid not null,
  at                timestamptz not null default pg_catalog.clock_timestamp(),
  primary key (business_id, from_document_id, to_document_id, kind),
  foreign key (business_id, from_document_id) references kernel.document (business_id, id),
  foreign key (business_id, to_document_id) references kernel.document (business_id, id),
  foreign key (business_id, event_id) references kernel.event (business_id, id) deferrable initially deferred
);
create index document_link_to on kernel.document_link (business_id, to_document_id);
create trigger document_link_unchangeable before update or delete or truncate on kernel.document_link
  for each statement execute function kernel.refuse_change();

alter table kernel.link_kind enable row level security;
alter table kernel.document_link enable row level security;
create policy link_kind_of_business on kernel.link_kind for select to ledger_app
  using (foundation.session_business_is(business_id));
-- a link is seen with the document it starts from, as lines are
create policy document_link_in_scope on kernel.document_link for select to ledger_app
  using (foundation.session_business_is(business_id)
         and exists (select 1 from kernel.document d where d.business_id = document_link.business_id
                                                       and d.id = document_link.from_document_id));

-- ---------------------------------------------------------------- kernel.next_number

create function kernel.next_number(doc_type text) returns text
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  numbered text[] := pg_catalog.string_to_array(nullif(pg_catalog.current_setting('ledger.numbered_types', true), ''), ',');
  last text;
  counter kernel.numbering;
begin
  -- the types this event has numbered: a type that sorts before one of them would take the counters out of order
  select max(t collate "C") into last from pg_catalog.unnest(numbered) t;
  if last is not null and doc_type collate "C" < last collate "C" then
    perform kernel.invalid(pg_catalog.format(
      'a %s number is taken after a %s number in this event: an event takes its numbers in type order (%s before %s)',
      doc_type, last, doc_type, last));
  end if;
  select * into counter from kernel.numbering n where n.business_id = b and n.doc_type = doc_type for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('documents of type %s have no numbering', doc_type));
  end if;
  update kernel.numbering n set next_no = n.next_no + 1 where n.business_id = b and n.doc_type = doc_type;
  if last is distinct from doc_type then
    perform pg_catalog.set_config('ledger.numbered_types',
      pg_catalog.array_to_string(pg_catalog.array_append(coalesce(numbered, '{}'::text[]), doc_type), ','), true);
  end if;
  return counter.prefix || pg_catalog.lpad(counter.next_no::text, 6, '0');
end;
$$;

-- ---------------------------------------------------------------- kernel.create_document: its number through next_number

create or replace function kernel.create_document(doc_type text, status text, effective timestamptz, unit uuid)
returns table (id uuid, number text)
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  doc_id uuid;
  doc_number text;
  the_unit record;
begin
  -- shared: a unit cannot close while a document is made in it (design, section 6.3)
  select u.code, u.status into the_unit from foundation.org_unit u where u.business_id = b and u.id = unit for share;
  if not found then
    perform kernel.invalid('a document needs a unit');
  end if;
  if the_unit.status = 'closed' then
    perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', the_unit.code),
      pg_catalog.format('the unit %s is closed: it takes no new document', the_unit.code));
  end if;
  doc_number := kernel.next_number(doc_type);
  insert into kernel.document (business_id, doc_type, number, status, effective_at, created_event_id, org_unit_id)
  values (b, doc_type, doc_number, status, effective, ev, unit)
  returning document.id into doc_id;
  insert into kernel.document_status (business_id, document_id, seq, status, event_id)
  values (b, doc_id, 1, status, ev);
  return query select doc_id, doc_number;
end;
$$;

-- ---------------------------------------------------------------- kernel.make_document

create function kernel.make_document(doc jsonb) returns table (id uuid, number text)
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
                                 currency, total_minor, tax_minor, source, outside_ref)
    values (b, doc_type, doc_number, status, effective, ev, unit,
            doc ->> 'currency', total, tax, doc ->> 'source', doc ->> 'outside_ref')
    returning document.id into doc_id;
  exception when unique_violation then
    get stacked diagnostics violated = constraint_name;
    if violated is distinct from 'document_outside_ref' then
      raise;
    end if;
    -- the first to take the reference has committed: it is seen now
    select d.number into first_number from kernel.document d
     where d.business_id = b and d.source = doc ->> 'source' and d.outside_ref = doc ->> 'outside_ref';
    perform kernel.refuse('document.outside-ref-taken',
      pg_catalog.jsonb_build_object('source', doc ->> 'source', 'outside_ref', doc ->> 'outside_ref', 'document', first_number),
      pg_catalog.format('%s %s is already recorded as %s', doc ->> 'source', doc ->> 'outside_ref', first_number));
  end;
  insert into kernel.document_status (business_id, document_id, seq, status, event_id)
  values (b, doc_id, 1, status, ev);
  return query select doc_id, doc_number;
end;
$$;

-- ---------------------------------------------------------------- kernel.write_document_lines

create function kernel.write_document_lines(document_id uuid, lines jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  d record;
  line jsonb;
  n integer := 0;
  vid uuid;
  sum_total bigint := 0;
  sum_tax bigint := 0;
  line_total bigint;
  line_tax bigint;
begin
  select x.number, x.created_event_id, x.total_minor, x.tax_minor into d
    from kernel.document x where x.business_id = b and x.id = document_id;
  if not found then
    perform kernel.invalid('the document does not exist');
  end if;
  if d.created_event_id <> ev then
    perform kernel.refuse('document.lines-in-own-event', pg_catalog.jsonb_build_object('document', d.number),
      pg_catalog.format('%s was recorded by an earlier event: its lines are written with it', d.number));
  end if;
  if exists (select 1 from kernel.document_line l where l.business_id = b and l.document_id = document_id) then
    perform kernel.invalid(pg_catalog.format('the lines of %s are written once', d.number));
  end if;
  if pg_catalog.jsonb_typeof(lines) is distinct from 'array' or pg_catalog.jsonb_array_length(lines) = 0 then
    perform kernel.invalid('a document''s lines are a list of at least one');
  end if;
  for line in select * from pg_catalog.jsonb_array_elements(lines) loop
    n := n + 1;
    vid := null;
    if line ->> 'sku' is not null then
      select v.id into vid from kernel.item_variant v where v.business_id = b and v.sku = line ->> 'sku';
      if not found then
        perform kernel.invalid(pg_catalog.format('line %s: the variant %s does not exist', n, line ->> 'sku'));
      end if;
    end if;
    begin
      line_total := (line ->> 'total_minor')::bigint;
      line_tax := (line ->> 'tax_minor')::bigint;
      insert into kernel.document_line (business_id, document_id, line_no, variant_id, description, quantity,
                                        unit_price_minor, total_minor, tax_code, tax_rate, tax_minor, discount_minor,
                                        order_discount_minor)
      values (b, document_id, n, vid, line ->> 'description', (line ->> 'quantity')::numeric(28, 4),
              (line ->> 'unit_price_minor')::bigint, line_total, line ->> 'tax_code', (line ->> 'tax_rate')::numeric(9, 4),
              line_tax, coalesce((line ->> 'discount_minor')::bigint, 0),
              coalesce((line ->> 'order_discount_minor')::bigint, 0));
    exception when data_exception then
      perform kernel.invalid(pg_catalog.format('line %s: quantities are numbers and amounts whole minor units', n));
    end;
    sum_total := sum_total + coalesce(line_total, 0);
    sum_tax := sum_tax + coalesce(line_tax, 0);
  end loop;
  if d.total_minor is not null and (sum_total <> d.total_minor or sum_tax <> d.tax_minor) then
    perform kernel.refuse('document.lines-add-up',
      pg_catalog.jsonb_build_object('document', d.number, 'total_minor', d.total_minor, 'lines_total_minor', sum_total,
                                    'tax_minor', d.tax_minor, 'lines_tax_minor', sum_tax),
      pg_catalog.format('the lines of %s add up to %s with tax %s; the document says %s with tax %s',
                        d.number, sum_total, sum_tax, d.total_minor, d.tax_minor));
  end if;
  return pg_catalog.jsonb_build_object('document', d.number, 'lines', n);
end;
$$;

-- a document with a total and no lines is a fault of the function that made it: its event does not commit
create function kernel.document_has_lines() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if new.total_minor is not null
     and not exists (select 1 from kernel.document_line l where l.business_id = new.business_id and l.document_id = new.id) then
    perform kernel.invalid(pg_catalog.format('%s has a total and no lines', new.number));
  end if;
  return null;
end;
$$;
create constraint trigger document_has_lines after insert on kernel.document
  deferrable initially deferred for each row execute function kernel.document_has_lines();

-- ---------------------------------------------------------------- kernel.link_documents

create function kernel.link_documents(from_id uuid, to_id uuid, kind text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  f record;
  t record;
begin
  if from_id = to_id then
    perform kernel.invalid('a document is not linked to itself');
  end if;
  select d.number, d.doc_type, d.created_event_id into f from kernel.document d where d.business_id = b and d.id = from_id;
  if not found then
    perform kernel.invalid('the document a link starts from does not exist');
  end if;
  select d.number, d.doc_type into t from kernel.document d where d.business_id = b and d.id = to_id;
  if not found then
    perform kernel.invalid('the document a link leads to does not exist');
  end if;
  if f.created_event_id <> ev then
    perform kernel.refuse('document.link-in-own-event', pg_catalog.jsonb_build_object('document', f.number),
      pg_catalog.format('%s was recorded by an earlier event: a link is made with its document', f.number));
  end if;
  if not exists (select 1 from kernel.link_kind k where k.business_id = b and k.kind = kind
                    and k.from_doc_type = f.doc_type and k.to_doc_type = t.doc_type) then
    perform kernel.refuse('document.link-kind',
      pg_catalog.jsonb_build_object('kind', kind, 'from_type', f.doc_type, 'to_type', t.doc_type),
      pg_catalog.format('no link of kind %s goes from a %s to a %s', kind, f.doc_type, t.doc_type));
  end if;
  insert into kernel.document_link (business_id, from_document_id, to_document_id, kind, event_id)
  values (b, from_id, to_id, kind, ev);
  return pg_catalog.jsonb_build_object('from', f.number, 'to', t.number, 'kind', kind);
end;
$$;

-- ---------------------------------------------------------------- post_entry strips the kernel's document_id

create or replace function kernel.post_entry(entry jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  -- only kernel.reverse_event may write an entry that reverses another, and only the kernel puts one under a document
  return kernel.write_entry(entry - 'reverses_entry_id' - 'document_id', null);
end;
$$;

-- ---------------------------------------------------------------- kernel.write_entry: under a document of its event

create or replace function kernel.write_entry(entry jsonb, resolves uuid) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  entry_kind text := entry ->> 'kind';
  effective timestamptz;
  entry_id uuid;
  line jsonb;
  n integer := 0;
  acc record;
  vid uuid;
  q numeric(28, 4);
  m bigint;
  cur text;
  off record;
  bal record;
  old_q numeric(28, 4);
  old_m bigint;
  sku_of text;
  pid uuid;
  for_whom text;
  is_pending boolean;
  expires timestamptz;
  old_pq numeric(28, 4);
  old_pm bigint;
  asked_q numeric(28, 4);
  asked_m bigint;
  short boolean;
  doc record;
  unit_code text;
  line_dims jsonb;
  touched jsonb;
begin
  begin
    is_pending := coalesce((entry ->> 'pending')::boolean, false);
  exception when others then
    perform kernel.invalid(pg_catalog.format('pending is %s: write true or false', entry ->> 'pending'));
  end;
  if entry ->> 'expires_at' is not null then
    if not is_pending then
      perform kernel.invalid('only a hold has a time limit: expires_at goes with pending');
    end if;
    begin
      expires := (entry ->> 'expires_at')::timestamptz;
    exception when others then
      perform kernel.invalid(pg_catalog.format('%s is not a time', entry ->> 'expires_at'));
    end;
  end if;
  if entry_kind is null or entry_kind not in ('money', 'quantity') then
    perform kernel.invalid('an entry is of kind money or quantity');
  end if;
  if pg_catalog.jsonb_typeof(entry -> 'lines') is distinct from 'array'
     or pg_catalog.jsonb_array_length(entry -> 'lines') < 2 then
    perform kernel.invalid('an entry needs at least two lines');
  end if;
  begin
    effective := coalesce((entry ->> 'effective_at')::timestamptz, pg_catalog.clock_timestamp());
  exception when others then
    perform kernel.invalid(pg_catalog.format('%s is not a time', entry ->> 'effective_at'));
  end;

  -- read and check every line before anything is written
  create temporary table if not exists pg_temp.entry_lines_m2 (
    line_no integer, account_id uuid, account_code text, allow_negative boolean,
    variant_id uuid, sku text, quantity numeric(28, 4), amount_minor bigint, currency text,
    party_id uuid, party_code text, dims jsonb
  ) on commit drop;
  delete from pg_temp.entry_lines_m2;

  for line in select * from pg_catalog.jsonb_array_elements(entry -> 'lines') loop
    n := n + 1;
    select a.id, a.code, a.kind, a.currency, a.allow_negative into acc
      from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(line ->> 'account');
    if not found then
      perform kernel.invalid(pg_catalog.format('line %s: the account %s does not exist', n, coalesce(line ->> 'account', '(none)')));
    end if;
    vid := null; q := null; m := null; cur := null; pid := null;
    -- the line's dimensions (M3, task 2): an object of dimension and value, checked below for a new document
    line_dims := coalesce(line -> 'dims', '{}'::jsonb);
    if pg_catalog.jsonb_typeof(line_dims) <> 'object' then
      perform kernel.invalid(pg_catalog.format('line %s: dims is an object of dimension and value', n));
    end if;
    -- the party the line is kept under: the sub-ledger (who owes, whose leave)
    if line ->> 'party' is not null then
      -- a merged party leads to its survivor (M2, task 8)
      select coalesce(p.merged_into_id, p.id) into pid from kernel.party p
        where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(line ->> 'party');
      if not found then
        perform kernel.invalid(pg_catalog.format('line %s: the party %s does not exist', n, line ->> 'party'));
      end if;
    end if;
    if entry_kind = 'quantity' then
      select v.id into vid from kernel.item_variant v
        where v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(line ->> 'sku');
      if not found then
        perform kernel.invalid(pg_catalog.format('line %s: the sku %s does not exist', n, coalesce(line ->> 'sku', '(none)')));
      end if;
      if acc.kind = 'money' then
        perform kernel.invalid(pg_catalog.format('line %s: %s is a money account', n, acc.code));
      end if;
      begin
        q := (line ->> 'quantity')::numeric(28, 4);
      exception when others then
        perform kernel.invalid(pg_catalog.format('line %s: %s is not a quantity', n, line ->> 'quantity'));
      end;
      if q is null or q = 0 then
        perform kernel.invalid(pg_catalog.format('line %s: a quantity line moves something', n));
      end if;
    else
      if acc.kind <> 'money' then
        perform kernel.invalid(pg_catalog.format('line %s: %s is not a money account', n, acc.code));
      end if;
      begin
        m := (line ->> 'amount_minor')::bigint;
      exception when others then
        perform kernel.invalid(pg_catalog.format('line %s: %s is not an amount', n, line ->> 'amount_minor'));
      end;
      cur := line ->> 'currency';
      if m is null or m = 0 then
        perform kernel.invalid(pg_catalog.format('line %s: a money line moves something', n));
      end if;
      if cur is distinct from acc.currency then
        perform kernel.invalid(pg_catalog.format('line %s: %s holds %s, not %s', n, acc.code, acc.currency, coalesce(cur, '(none)')));
      end if;
    end if;
    insert into pg_temp.entry_lines_m2
    values (n, acc.id, acc.code, acc.allow_negative, vid, line ->> 'sku', q, m, cur, pid, line ->> 'party', line_dims);
  end loop;

  -- an entry balances for each item and in each currency
  for off in
    select l.sku as what, null::text as currency, pg_catalog.sum(l.quantity)::text as off_by
      from pg_temp.entry_lines_m2 l where l.variant_id is not null
      group by l.variant_id, l.sku having pg_catalog.sum(l.quantity) <> 0
    union all
    select null, l.currency, pg_catalog.sum(l.amount_minor)::text
      from pg_temp.entry_lines_m2 l where l.variant_id is null
      group by l.currency having pg_catalog.sum(l.amount_minor) <> 0
  loop
    if off.currency is not null then
      perform kernel.refuse('entry.balances', pg_catalog.jsonb_build_object('currency', off.currency, 'off_by', off.off_by),
        pg_catalog.format('the entry does not balance in %s: it is off by %s', off.currency, off.off_by));
    else
      perform kernel.refuse('entry.balances', pg_catalog.jsonb_build_object('sku', off.what, 'off_by', off.off_by),
        pg_catalog.format('the entry does not balance for %s: it is off by %s', off.what, off.off_by));
    end if;
  end loop;

  -- a new document's dims are checked: a journal's, or a document of trade's (M8, task 2a)
  if not (entry ? 'reverses_entry_id') and resolves is null then
    perform kernel.check_dims(effective);
  end if;
  -- every journal is a document: a new one takes the next number; the post of a hold belongs to the hold's document
  if entry ? 'reverses_entry_id' then
    -- a reversal: under the document of the entry it reverses (only kernel.reverse_event sets this; post_entry strips it)
    select d.id, d.number into doc from kernel.entry o join kernel.document d on d.business_id = o.business_id and d.id = o.document_id
     where o.business_id = b and o.id = (entry ->> 'reverses_entry_id')::uuid;
  elsif entry ? 'document_id' then
    -- under a document the kernel made in this event (M8, task 2a; only the kernel sets this, post_entry strips it)
    select d.id, d.number, d.created_event_id into doc from kernel.document d
     where d.business_id = b and d.id = (entry ->> 'document_id')::uuid;
    if not found then
      perform kernel.invalid('the document of the entry does not exist');
    end if;
    if doc.created_event_id <> ev then
      perform kernel.refuse('entry.own-document', pg_catalog.jsonb_build_object('document', doc.number),
        pg_catalog.format('%s was recorded by an earlier event: an entry goes under a document of its own event', doc.number));
    end if;
  elsif resolves is null then
    select * into doc from kernel.create_document('journal', case when is_pending then 'pending' else 'posted' end, effective,
                                                  kernel.unit_for_entry(entry));
  else
    select d.id, d.number into doc from kernel.entry h join kernel.document d on d.business_id = h.business_id and d.id = h.document_id
     where h.business_id = b and h.id = resolves;
  end if;
  insert into kernel.entry (business_id, event_id, kind, phase, effective_at, resolves_entry_id, expires_at, document_id,
                            reverses_entry_id)
  values (b, ev, entry_kind, case when is_pending then 'pending' else 'posted' end, effective, resolves, expires, doc.id,
          (entry ->> 'reverses_entry_id')::uuid)
  returning id into entry_id;
  insert into kernel.entry_line (business_id, entry_id, line_no, account_id, variant_id, quantity, amount_minor, currency, party_id,
                                 dims)
  select b, entry_id, l.line_no, l.account_id, l.variant_id, l.quantity, l.amount_minor, l.currency, l.party_id, l.dims
    from pg_temp.entry_lines_m2 l;

  -- the balances, under row locks taken in a fixed order (account, then variant or currency, then party), so that two entries
  -- touching the same balances cannot wait on each other
  for bal in
    select l.account_id, pg_catalog.min(l.account_code) as account_code, pg_catalog.bool_or(l.allow_negative) as allow_negative,
           l.variant_id, pg_catalog.min(l.sku) as sku, l.currency, l.party_id, pg_catalog.min(l.party_code) as party_code,
           coalesce(pg_catalog.sum(l.quantity), 0) as dq, coalesce(pg_catalog.sum(l.amount_minor), 0) as dm,
           coalesce(pg_catalog.sum(case when l.quantity < 0 then -l.quantity end), 0) as out_q,
           coalesce(pg_catalog.sum(case when l.amount_minor < 0 then -l.amount_minor end), 0) as out_m
      from pg_temp.entry_lines_m2 l
      group by l.account_id, l.variant_id, l.currency, l.party_id
      order by l.account_id, l.variant_id nulls first, l.currency nulls first, l.party_id nulls first
  loop
    select k.quantity_posted, k.amount_posted_minor, k.quantity_pending_out, k.amount_pending_out_minor
      into old_q, old_m, old_pq, old_pm
      from kernel.balance k
      where k.business_id = b and k.account_id = bal.account_id
        and coalesce(k.variant_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(bal.variant_id, '00000000-0000-0000-0000-000000000000'::uuid)
         and coalesce(k.currency, '') = coalesce(bal.currency, '')
         and coalesce(k.party_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(bal.party_id, '00000000-0000-0000-0000-000000000000'::uuid)
      for update;
    if not found then
      old_q := 0; old_m := 0; old_pq := 0; old_pm := 0;
      insert into kernel.balance (business_id, account_id, variant_id, currency, party_id, quantity_posted, amount_posted_minor, updated_event_id)
      values (b, bal.account_id, bal.variant_id, bal.currency, bal.party_id, 0, 0, ev);
    end if;
    -- the floor is on what is available: posted minus what holds have reserved (M2, task 4). A hold asks for what its
    -- lines take out; a posted entry for what it moves.
    if is_pending then
      short := old_q - old_pq - bal.out_q < 0 or old_m - old_pm - bal.out_m < 0;
      asked_q := bal.out_q; asked_m := bal.out_m;
    else
      short := old_q + bal.dq - old_pq < 0 or old_m + bal.dm - old_pm < 0;
      asked_q := -bal.dq; asked_m := -bal.dm;
    end if;
    if not bal.allow_negative and short then
      for_whom := case when bal.party_code is null then '' else ' for ' || bal.party_code end;
      if bal.variant_id is not null then
        perform kernel.refuse('account.no-negative',
          pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('account', bal.account_code, 'sku', bal.sku,
            'available', (old_q - old_pq)::numeric(28, 4)::text, 'asked', asked_q::numeric(28, 4)::text, 'party', bal.party_code)),
          pg_catalog.format('%s has %s of %s%s available; the entry takes %s', bal.account_code, (old_q - old_pq)::numeric(28, 4),
            bal.sku, for_whom, asked_q::numeric(28, 4)));
      else
        perform kernel.refuse('account.no-negative',
          pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('account', bal.account_code, 'currency', bal.currency,
            'available', old_m - old_pm, 'asked', asked_m, 'party', bal.party_code)),
          pg_catalog.format('%s has %s %s%s available; the entry takes %s', bal.account_code, old_m - old_pm, bal.currency,
            for_whom, asked_m));
      end if;
    end if;
    update kernel.balance k
       set quantity_posted = k.quantity_posted + case when is_pending then 0 else bal.dq end,
           amount_posted_minor = k.amount_posted_minor + case when is_pending then 0 else bal.dm end,
           quantity_pending_out = k.quantity_pending_out + case when is_pending then bal.out_q else 0 end,
           amount_pending_out_minor = k.amount_pending_out_minor + case when is_pending then bal.out_m else 0 end,
           version = k.version + 1,
           updated_event_id = ev
     where k.business_id = b and k.account_id = bal.account_id
       and coalesce(k.variant_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(bal.variant_id, '00000000-0000-0000-0000-000000000000'::uuid)
         and coalesce(k.currency, '') = coalesce(bal.currency, '')
         and coalesce(k.party_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(bal.party_id, '00000000-0000-0000-0000-000000000000'::uuid);
  end loop;

  select u.code into unit_code from kernel.document d join foundation.org_unit u on u.business_id = d.business_id and u.id = d.org_unit_id
   where d.business_id = b and d.id = doc.id;
  -- the balances the entry touched, as they stand now: one for each key of its lines, found by the balances' index (M6,
  -- task 8a; the gate listed every balance of each account the entry named)
  select coalesce(pg_catalog.jsonb_agg(x.balance order by x.account_code, x.sku nulls first, x.currency nulls first,
                                       x.party_code nulls first), '[]'::jsonb)
    into touched
    from (select a.code as account_code, v.sku, k.currency, p.code as party_code,
                 case when k.variant_id is not null then
                   pg_catalog.jsonb_build_object('account', a.code, 'sku', v.sku, 'quantity', k.quantity_posted::text,
                     'pending_out', k.quantity_pending_out::text,
                     'available', (k.quantity_posted - k.quantity_pending_out)::text)
                 else
                   pg_catalog.jsonb_build_object('account', a.code, 'currency', k.currency, 'amount_minor', k.amount_posted_minor,
                     'pending_out_minor', k.amount_pending_out_minor,
                     'available_minor', k.amount_posted_minor - k.amount_pending_out_minor)
                 end
                 || case when p.code is not null then pg_catalog.jsonb_build_object('party', p.code) else '{}'::jsonb end as balance
            from (select distinct l.account_id, l.variant_id, l.currency, l.party_id from pg_temp.entry_lines_m2 l) l
            join kernel.balance k on k.business_id = b and k.account_id = l.account_id
             and coalesce(k.variant_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(l.variant_id, '00000000-0000-0000-0000-000000000000'::uuid)
             and coalesce(k.currency, '') = coalesce(l.currency, '')
             and coalesce(k.party_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(l.party_id, '00000000-0000-0000-0000-000000000000'::uuid)
            join kernel.account a on a.business_id = k.business_id and a.id = k.account_id
            left join kernel.item_variant v on v.business_id = k.business_id and v.id = k.variant_id
            left join kernel.party p on p.business_id = k.business_id and p.id = k.party_id) x;
  return pg_catalog.jsonb_build_object('entry_id', entry_id, 'lines', n,
    'phase', case when is_pending then 'pending' else 'posted' end, 'document', doc.number, 'unit', unit_code,
    'balances', touched);
end;
$$;
