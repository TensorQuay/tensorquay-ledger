-- M2, task 5: documents. Every journal is a document of type `journal`, numbered without a gap; its status moves only
-- as the workflow lists. Written after its tests (crates/ledger-gate/tests/documents.rs).

create table kernel.numbering (
  business_id  uuid not null references foundation.business (id),
  doc_type     text not null check (doc_type ~ '^[a-z][a-z0-9_]{0,30}$'),
  prefix       text not null,
  next_no      bigint not null check (next_no >= 1),
  primary key (business_id, doc_type)
);

create table kernel.document (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  doc_type          text not null,
  number            text not null,
  status            text not null check (status ~ '^[a-z][a-z0-9_]{0,30}$'),
  effective_at      timestamptz not null,
  created_event_id  uuid not null,
  primary key (business_id, id),
  unique (business_id, number),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id)
    deferrable initially deferred
);

-- The lines of a document of trade (a sale, an invoice: M8). A journal's lines are its entry's lines.
create table kernel.document_line (
  business_id   uuid not null,
  document_id   uuid not null,
  line_no       integer not null check (line_no > 0),
  variant_id    uuid,
  description   text,
  quantity      numeric(28, 4),
  unit_price_minor  bigint,
  total_minor   bigint,
  primary key (business_id, document_id, line_no),
  foreign key (business_id, document_id) references kernel.document (business_id, id),
  foreign key (business_id, variant_id) references kernel.item_variant (business_id, id)
);

create table kernel.document_status (
  business_id  uuid not null,
  document_id  uuid not null,
  seq          integer not null check (seq >= 1),
  status       text not null,
  event_id     uuid not null,
  at           timestamptz not null default clock_timestamp(),
  primary key (business_id, document_id, seq),
  foreign key (business_id, document_id) references kernel.document (business_id, id),
  foreign key (business_id, event_id) references kernel.event (business_id, id)
    deferrable initially deferred
);

-- The moves a document's status may make. Those that ship with the core are made by the kernel alone (a hold posted or
-- voided, a journal reversed); a move a business lists (by_kernel false) may be made with document.move.
create table kernel.workflow_move (
  business_id  uuid not null references foundation.business (id),
  doc_type     text not null,
  from_status  text not null,
  to_status    text not null,
  by_kernel    boolean not null default false,
  primary key (business_id, doc_type, from_status, to_status)
);

alter table kernel.entry add column document_id uuid,
  add foreign key (business_id, document_id) references kernel.document (business_id, id);

create function kernel.ship_documents() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into kernel.numbering (business_id, doc_type, prefix, next_no) values (new.id, 'journal', 'J-', 1)
    on conflict do nothing;
  insert into kernel.workflow_move (business_id, doc_type, from_status, to_status, by_kernel)
  values (new.id, 'journal', 'pending', 'posted', true), (new.id, 'journal', 'pending', 'voided', true),
         (new.id, 'journal', 'posted', 'reversed', true)
    on conflict do nothing;
  return new;
end;
$$;
create trigger business_ships_documents after insert on foundation.business
  for each row execute function kernel.ship_documents();
insert into kernel.numbering (business_id, doc_type, prefix, next_no)
  select id, 'journal', 'J-', 1 from foundation.business on conflict do nothing;
insert into kernel.workflow_move (business_id, doc_type, from_status, to_status, by_kernel)
  select b.id, m.doc_type, m.from_status, m.to_status, true from foundation.business b,
    (values ('journal', 'pending', 'posted'), ('journal', 'pending', 'voided'), ('journal', 'posted', 'reversed'))
      as m (doc_type, from_status, to_status)
  on conflict do nothing;

-- A new document: the next number, taken under the row lock of its counter, in the transaction of the command; a
-- command that is refused or previewed rolls the counter back, so numbers have no gaps (KER-011).
create function kernel.create_document(doc_type text, status text, effective timestamptz)
returns table (id uuid, number text)
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  counter kernel.numbering;
  doc_id uuid;
  doc_number text;
begin
  select * into counter from kernel.numbering n where n.business_id = b and n.doc_type = doc_type for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('documents of type %s have no numbering', doc_type));
  end if;
  doc_number := counter.prefix || pg_catalog.lpad(counter.next_no::text, 6, '0');
  update kernel.numbering n set next_no = n.next_no + 1 where n.business_id = b and n.doc_type = doc_type;
  insert into kernel.document (business_id, doc_type, number, status, effective_at, created_event_id)
  values (b, doc_type, doc_number, status, effective, ev)
  returning document.id into doc_id;
  insert into kernel.document_status (business_id, document_id, seq, status, event_id)
  values (b, doc_id, 1, status, ev);
  return query select doc_id, doc_number;
end;
$$;

-- Move a document's status, if the workflow lists the move: one the kernel makes, or (by_kernel false) one a person
-- may make. The move is kept in the document's history.
create function kernel.move_document(doc_id uuid, to_status text, by_kernel boolean) returns text
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  d kernel.document;
begin
  select * into d from kernel.document x where x.business_id = b and x.id = doc_id for update;
  if not exists (select 1 from kernel.workflow_move m
                  where m.business_id = b and m.doc_type = d.doc_type and m.from_status = d.status
                    and m.to_status = to_status and m.by_kernel = by_kernel) then
    perform kernel.refuse('document.move-listed',
      pg_catalog.jsonb_build_object('number', d.number, 'from', d.status, 'to', to_status),
      pg_catalog.format('the workflow of %s lists no move from %s to %s', d.doc_type, d.status, to_status));
  end if;
  update kernel.document x set status = to_status where x.business_id = b and x.id = doc_id;
  insert into kernel.document_status (business_id, document_id, seq, status, event_id)
  select b, doc_id, pg_catalog.max(s.seq) + 1, to_status, ev from kernel.document_status s
   where s.business_id = b and s.document_id = doc_id;
  return d.number;
end;
$$;

-- document.move: a move a person may make.
create function kernel.set_document_status(number text, to_status text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  doc_id uuid;
  from_status text;
begin
  select d.id, d.status into doc_id, from_status from kernel.document d where d.business_id = b and d.number = number;
  if doc_id is null then
    perform kernel.invalid(pg_catalog.format('there is no document %s', number));
  end if;
  perform kernel.move_document(doc_id, to_status, false);
  return pg_catalog.jsonb_build_object('document', number, 'from', from_status, 'to', to_status);
end;
$$;

grant execute on function kernel.set_document_status(text, text) to ledger_app;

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
    party_id uuid, party_code text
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
    -- the party the line is kept under: the sub-ledger (who owes, whose leave)
    if line ->> 'party' is not null then
      select p.id into pid from kernel.party p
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
    values (n, acc.id, acc.code, acc.allow_negative, vid, line ->> 'sku', q, m, cur, pid, line ->> 'party');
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

  -- every journal is a document: a new one takes the next number; the post of a hold belongs to the hold's document
  if resolves is null then
    select * into doc from kernel.create_document('journal', case when is_pending then 'pending' else 'posted' end, effective);
  else
    select d.id, d.number into doc from kernel.entry h join kernel.document d on d.business_id = h.business_id and d.id = h.document_id
     where h.business_id = b and h.id = resolves;
  end if;
  insert into kernel.entry (business_id, event_id, kind, phase, effective_at, resolves_entry_id, expires_at, document_id)
  values (b, ev, entry_kind, case when is_pending then 'pending' else 'posted' end, effective, resolves, expires, doc.id)
  returning id into entry_id;
  insert into kernel.entry_line (business_id, entry_id, line_no, account_id, variant_id, quantity, amount_minor, currency, party_id)
  select b, entry_id, l.line_no, l.account_id, l.variant_id, l.quantity, l.amount_minor, l.currency, l.party_id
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
        and k.variant_id is not distinct from bal.variant_id and k.currency is not distinct from bal.currency
        and k.party_id is not distinct from bal.party_id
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
       and k.variant_id is not distinct from bal.variant_id and k.currency is not distinct from bal.currency
       and k.party_id is not distinct from bal.party_id;
  end loop;

  return pg_catalog.jsonb_build_object('entry_id', entry_id, 'lines', n,
    'phase', case when is_pending then 'pending' else 'posted' end, 'document', doc.number);
end;
$$;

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
     and k.variant_id is not distinct from r.variant_id and k.currency is not distinct from r.currency
     and k.party_id is not distinct from r.party_id
     and (r.out_q > 0 or r.out_m > 0);

  if action = 'post' then
    posted := kernel.write_entry(pg_catalog.jsonb_build_object('kind', h.kind, 'lines', lines), h.id);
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
