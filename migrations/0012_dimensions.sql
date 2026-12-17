-- 0012: dimensions (milestone M3, task 2; docs/design/m3-access-structure.md).
--
-- A dimension is a tag the business defines across its tree: a channel, a project, a cost centre. Its values may form
-- a tree and carry dates, the business's own days. An entry line (and, from M8, a document line) carries at most one
-- value of each dimension, open, inside its dates, of an active dimension that applies to it. The kernel checks this
-- when a line is first written; lines never change after, so the check holds for good. A reversal and the post of a
-- hold carry the dims of the lines they come from, whatever has closed since.

create table foundation.dimension (
  business_id       uuid not null references foundation.business (id),
  code              text not null check (code ~ '^[a-z][a-z0-9_-]{0,30}$'),
  name              text not null check (length(btrim(name)) > 0),
  applies_to        text not null default 'both' check (applies_to in ('documents', 'entries', 'both')),
  status            text not null default 'active' check (status in ('active', 'retired')),
  created_event_id  uuid not null,
  primary key (business_id, code)
);

create table foundation.dimension_value (
  business_id       uuid not null,
  dimension_code    text not null,
  -- a value's code never changes: lines carry it
  code              text not null check (code ~ '^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$'),
  name              text not null check (length(btrim(name)) > 0),
  parent_code       text,
  valid_from        date,
  valid_to          date,
  status            text not null default 'open' check (status in ('open', 'closed')),
  created_event_id  uuid not null,
  primary key (business_id, dimension_code, code),
  foreign key (business_id, dimension_code) references foundation.dimension (business_id, code),
  foreign key (business_id, dimension_code, parent_code) references foundation.dimension_value (business_id, dimension_code, code),
  check (valid_from is null or valid_to is null or valid_from <= valid_to)
);

alter table kernel.entry_line add column dims jsonb not null default '{}'::jsonb
  check (pg_catalog.jsonb_typeof(dims) = 'object');
alter table kernel.document_line add column dims jsonb not null default '{}'::jsonb
  check (pg_catalog.jsonb_typeof(dims) = 'object');

-- A line takes its entry's unit; a line of a reversal or of a hold's post takes the dims of the line it comes from
-- (both are built in the order of the lines they answer: reverse_event and resolve_hold, "order by line_no").
create or replace function kernel.line_takes_its_unit() returns trigger
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
declare
  e record;
begin
  select en.org_unit_id, coalesce(en.reverses_entry_id, en.resolves_entry_id) as source_id into e
    from kernel.entry en where en.business_id = new.business_id and en.id = new.entry_id;
  new.org_unit_id := e.org_unit_id;
  if e.source_id is not null then
    new.dims := coalesce((select o.dims from kernel.entry_line o
                           where o.business_id = new.business_id and o.entry_id = e.source_id and o.line_no = new.line_no),
                         '{}'::jsonb);
  end if;
  return new;
end;
$$;

-- The dims of a new document's lines, on the day the entry takes effect (the business's own day). Reads the lines
-- write_entry has checked, in pg_temp.entry_lines_m2.
create function kernel.check_dims(effective timestamptz) returns void
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  day date;
  l record;
  pair record;
  dim record;
  val record;
  word text;
begin
  select (effective at time zone x.time_zone)::date into day from foundation.business x where x.id = b;
  for l in select t.line_no, t.dims from pg_temp.entry_lines_m2 t where t.dims <> '{}'::jsonb order by t.line_no loop
    for pair in select * from pg_catalog.jsonb_each(l.dims) loop
      select d.* into dim from foundation.dimension d where d.business_id = b and d.code = pair.key;
      if not found then
        perform kernel.invalid(pg_catalog.format('line %s: there is no dimension %s', l.line_no, pair.key));
      end if;
      if dim.status = 'retired' then
        perform kernel.invalid(pg_catalog.format('line %s: the dimension %s is retired: no new line may use it', l.line_no, pair.key));
      end if;
      if dim.applies_to = 'documents' then
        perform kernel.invalid(pg_catalog.format('line %s: the dimension %s tags documents, not entry lines', l.line_no, pair.key));
      end if;
      if pg_catalog.jsonb_typeof(pair.value) <> 'string' then
        perform kernel.invalid(pg_catalog.format('line %s: a line has one value for the dimension %s', l.line_no, pair.key));
      end if;
      word := pair.value #>> '{}';
      select v.* into val from foundation.dimension_value v
       where v.business_id = b and v.dimension_code = pair.key and v.code = word;
      if not found then
        perform kernel.invalid(pg_catalog.format('line %s: %s is not a value of the dimension %s', l.line_no, word, pair.key));
      end if;
      if val.status = 'closed' then
        perform kernel.invalid(pg_catalog.format('line %s: the value %s of %s is closed', l.line_no, word, pair.key));
      end if;
      if (val.valid_from is not null and day < val.valid_from) or (val.valid_to is not null and day > val.valid_to) then
        perform kernel.invalid(pg_catalog.format('line %s: the value %s of %s holds from %s to %s, not on %s',
          l.line_no, word, pair.key, coalesce(val.valid_from::text, 'always'), coalesce(val.valid_to::text, 'always'), day));
      end if;
    end loop;
  end loop;
end;
$$;

create function kernel.define_dimension(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := d ->> 'code';
begin
  if code is null or d ->> 'name' is null then
    perform kernel.invalid('a dimension needs a code and a name');
  end if;
  if exists (select 1 from foundation.dimension x where x.business_id = b and x.code = pg_catalog.lower(code)) then
    perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'dimension', 'code', code),
      pg_catalog.format('the code %s is already used by a dimension', code));
  end if;
  begin
    insert into foundation.dimension (business_id, code, name, applies_to, created_event_id)
    values (b, code, d ->> 'name', coalesce(d ->> 'applies_to', 'both'), ev);
  exception when check_violation then
    perform kernel.invalid(pg_catalog.format(
      'dimension %s is not well formed: a code is lower-case letters, digits, dash or underscore; it applies to documents, entries or both', code));
  end;
  return pg_catalog.jsonb_build_object('kind', 'dimension', 'code', code);
end;
$$;

create function kernel.retire_dimension(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
begin
  update foundation.dimension x set status = 'retired' where x.business_id = b and x.code = d ->> 'dimension';
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no dimension %s', d ->> 'dimension'));
  end if;
  return pg_catalog.jsonb_build_object('kind', 'dimension', 'code', d ->> 'dimension', 'status', 'retired');
end;
$$;

-- A date given as text, or the reason it is not one.
create function kernel.date_of(v jsonb, field text, what text) returns date
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  return (v ->> field)::date;
exception when others then
  perform kernel.invalid(pg_catalog.format('%s: %s %s is not a date', what, field, v ->> field));
  return null;
end;
$$;

create function kernel.add_dimension_value(v jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := v ->> 'code';
  dim record;
  vfrom date;
  vto date;
begin
  if code is null or v ->> 'name' is null then
    perform kernel.invalid('a value needs a code and a name');
  end if;
  select x.* into dim from foundation.dimension x where x.business_id = b and x.code = v ->> 'dimension' for share;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no dimension %s', v ->> 'dimension'));
  end if;
  if dim.status = 'retired' then
    perform kernel.invalid(pg_catalog.format('the dimension %s is retired: it takes no new value', dim.code));
  end if;
  if exists (select 1 from foundation.dimension_value y where y.business_id = b and y.dimension_code = dim.code and y.code = code) then
    perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'dimension value', 'dimension', dim.code, 'code', code),
      pg_catalog.format('the code %s is already a value of %s', code, dim.code));
  end if;
  if v ->> 'under' is not null and not exists (select 1 from foundation.dimension_value y
       where y.business_id = b and y.dimension_code = dim.code and y.code = v ->> 'under') then
    perform kernel.invalid(pg_catalog.format('value %s: %s is not a value of %s', code, v ->> 'under', dim.code));
  end if;
  vfrom := kernel.date_of(v, 'valid_from', 'value ' || code);
  vto := kernel.date_of(v, 'valid_to', 'value ' || code);
  begin
    insert into foundation.dimension_value (business_id, dimension_code, code, name, parent_code, valid_from, valid_to, created_event_id)
    values (b, dim.code, code, v ->> 'name', v ->> 'under', vfrom, vto, ev);
  exception when check_violation then
    perform kernel.invalid(pg_catalog.format(
      'value %s is not well formed: a code is letters, digits, dot, dash or underscore; it holds from a day to the same day or later', code));
  end;
  return pg_catalog.jsonb_build_object('kind', 'dimension value', 'dimension', dim.code, 'code', code);
end;
$$;

create function kernel.update_dimension_value(v jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := v ->> 'code';
  old record;
begin
  select y.* into old from foundation.dimension_value y
   where y.business_id = b and y.dimension_code = v ->> 'dimension' and y.code = code for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('%s is not a value of the dimension %s', code, v ->> 'dimension'));
  end if;
  begin
    update foundation.dimension_value y
       set name = coalesce(v ->> 'name', y.name),
           valid_from = case when v ? 'valid_from' then kernel.date_of(v, 'valid_from', 'value ' || code) else y.valid_from end,
           valid_to = case when v ? 'valid_to' then kernel.date_of(v, 'valid_to', 'value ' || code) else y.valid_to end
     where y.business_id = b and y.dimension_code = old.dimension_code and y.code = code;
  exception when check_violation then
    perform kernel.invalid(pg_catalog.format('value %s: a name is not empty; it holds from a day to the same day or later', code));
  end;
  return pg_catalog.jsonb_build_object('kind', 'dimension value', 'dimension', old.dimension_code, 'code', code);
end;
$$;

create function kernel.close_dimension_value(v jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
begin
  update foundation.dimension_value y set status = 'closed'
   where y.business_id = b and y.dimension_code = v ->> 'dimension' and y.code = v ->> 'code';
  if not found then
    perform kernel.invalid(pg_catalog.format('%s is not a value of the dimension %s', v ->> 'code', v ->> 'dimension'));
  end if;
  return pg_catalog.jsonb_build_object('kind', 'dimension value', 'dimension', v ->> 'dimension', 'code', v ->> 'code',
    'status', 'closed');
end;
$$;

-- A new journal's lines carry their dims (write_entry of 0011, with the dims).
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

  -- every journal is a document: a new one takes the next number; the post of a hold belongs to the hold's document
  if entry ? 'reverses_entry_id' then
    -- a reversal: under the document of the entry it reverses (only kernel.reverse_event sets this; post_entry strips it)
    select d.id, d.number into doc from kernel.entry o join kernel.document d on d.business_id = o.business_id and d.id = o.document_id
     where o.business_id = b and o.id = (entry ->> 'reverses_entry_id')::uuid;
  elsif resolves is null then
    perform kernel.check_dims(effective);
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

  select u.code into unit_code from kernel.document d join foundation.org_unit u on u.business_id = d.business_id and u.id = d.org_unit_id
   where d.business_id = b and d.id = doc.id;
  return pg_catalog.jsonb_build_object('entry_id', entry_id, 'lines', n,
    'phase', case when is_pending then 'pending' else 'posted' end, 'document', doc.number, 'unit', unit_code);
end;
$$;

grant execute on function kernel.define_dimension(jsonb) to ledger_app;
grant execute on function kernel.retire_dimension(jsonb) to ledger_app;
grant execute on function kernel.add_dimension_value(jsonb) to ledger_app;
grant execute on function kernel.update_dimension_value(jsonb) to ledger_app;
grant execute on function kernel.close_dimension_value(jsonb) to ledger_app;
