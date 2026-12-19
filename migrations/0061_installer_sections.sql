-- 0061: the installer's five new sections (milestone M8, task 3; docs/design/m8-shop-track.md, section 20).
--
-- A pack names a business's document types, the links between them, its tax codes, the templates its documents are
-- printed by, and its settings. Each is one installer command, run as a step of the pack, and each has its retiring
-- command, run when the pack is removed or an upgrade drops the object. None of the installer's functions is granted
-- to the service (functions are not executable by public: 0001). The business's own: setting.set and the reads.
--
-- 1. numbering: kernel.define_doc_type writes a type's whole definition, its prefix, the status it starts in and its
--    moves. Its counter is never touched again: a document's number is stored whole when it is given (0055's
--    next_number), so a prefix changed by an upgrade applies to the documents numbered after it. The core's type is
--    the core's (rule doctype.core). kernel.retire_doc_type is refused while a document of the type exists.
-- 2. link_kinds: kernel.define_link_kind, a row of 0055's kernel.link_kind between two types that exist;
--    kernel.retire_link_kind is refused while a link of it exists.
-- 3. tax_codes: kernel.tax_code; kernel.tax_rate_on(code, date) reads its rate from its rate table on a date (0028),
--    so a rate is never kept on the code (SGP-010). kernel.retire_tax_code is refused while a line carries the code.
-- 4. templates: control.template, a template as data; the gate checks its names and its condition, and chooses one.
-- 5. settings: control.setting_def and the append-only control.setting_value; control.set_setting checks a value
--    against its shape and, for a setting that changes from a date, never backwards (SGP-007). The group settings is
--    the owner's (group:*) and the managers'. The settings epoch moves with every change of a setting or a value
--    (by setting.set and by the installer), so a cache of settings (stock's, task 4) knows when to read again.
-- 6. account.add's flag (task 2b's valuation, 0059): kernel.add_account.

-- ---------------------------------------------------------------- the tables

-- the status a new document of the type starts in
alter table kernel.numbering add column first_status text not null default 'posted'
  check (first_status ~ '^[a-z][a-z0-9_]{0,30}$');

create table kernel.tax_code (
  business_id  uuid not null references foundation.business (id),
  code         text not null check (code ~ '^[A-Z][A-Z0-9_-]{0,15}$'),
  name         text not null check (pg_catalog.length(name) between 1 and 200),
  applies_to   text not null check (applies_to in ('sale', 'purchase', 'both')),
  -- none: no tax (zero-rated, exempt, out of scope)
  rate_table   text,
  rate_keys    jsonb not null default '{}',
  rate_value   text not null default 'rate',
  -- purchases: the tax is input tax; false, it is part of the cost
  claimable    boolean not null default true,
  primary key (business_id, code)
);

create table control.template (
  business_id  uuid not null references foundation.business (id),
  code         text not null check (code ~ '^[a-z][a-z0-9_-]{0,40}$'),
  doc_types    text[] not null check (pg_catalog.cardinality(doc_types) > 0),
  condition    text not null,
  ord          integer not null,
  title        text not null check (pg_catalog.length(title) between 1 and 200),
  header       jsonb not null default '[]',
  columns      jsonb not null default '[]',
  totals       jsonb not null default '[]',
  lines_text   jsonb not null default '[]',
  primary key (business_id, code)
);

create table control.setting_def (
  business_id  uuid not null references foundation.business (id),
  code         text not null check (code ~ '^[a-z][a-z0-9_]{0,40}(\.[a-z][a-z0-9_]{0,40})?$'),
  label        text not null check (pg_catalog.length(label) between 1 and 200),
  shape        text not null,
  default_value text,
  from_a_date  boolean not null default false,
  primary key (business_id, code)
);

-- every value a business has set, never changed: the latest from a day on or before a date is the value on it
create table control.setting_value (
  business_id  uuid not null,
  code         text not null,
  seq          bigint generated always as identity,
  value        text not null,
  valid_from   date not null,
  event_id     uuid not null,
  primary key (business_id, code, seq),
  foreign key (business_id, code) references control.setting_def (business_id, code),
  foreign key (business_id, event_id) references kernel.event (business_id, id) deferrable initially deferred
);
create trigger setting_value_unchangeable before update or delete or truncate on control.setting_value
  for each statement execute function kernel.refuse_change();

-- the settings epoch: one number a business's, raised by every change of a setting or of a value (the dictionary's way)
create table control.setting_epoch (
  business_id  uuid primary key references foundation.business (id),
  value        bigint not null default 0
);

alter table kernel.tax_code enable row level security;
alter table control.template enable row level security;
alter table control.setting_def enable row level security;
alter table control.setting_value enable row level security;
create policy tax_code_of_business on kernel.tax_code for select to ledger_app
  using (foundation.session_business_is(business_id));
create policy template_of_business on control.template for select to ledger_app
  using (foundation.session_business_is(business_id));
create policy setting_def_of_business on control.setting_def for select to ledger_app
  using (foundation.session_business_is(business_id));
create policy setting_value_of_business on control.setting_value for select to ledger_app
  using (foundation.session_business_is(business_id));
alter table control.setting_epoch enable row level security;
create policy setting_epoch_of_business on control.setting_epoch for select to ledger_app
  using (foundation.session_business_is(business_id));

-- ---------------------------------------------------------------- numbering

-- the core's own document types: a pack can't define them
create function kernel.core_doc_types() returns text[]
language sql
immutable
set search_path = pg_catalog, pg_temp
as $$ select array['journal'] $$;

create function kernel.define_doc_type(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  doc_type text := d ->> 'doc_type';
  prefix text := d ->> 'prefix';
  first_status text := coalesce(d ->> 'first', 'posted');
  moves jsonb := coalesce(d -> 'moves', '[]'::jsonb);
  move jsonb;
  gone record;
  n bigint;
begin
  if doc_type = any (kernel.core_doc_types()) then
    perform kernel.refuse('doctype.core', pg_catalog.jsonb_build_object('doc_type', doc_type),
      pg_catalog.format('%s is the core''s document type: a pack defines a type of its own', doc_type));
  end if;
  if coalesce(doc_type, '') !~ '^[a-z][a-z0-9_]{0,30}$' then
    perform kernel.invalid('a document type is lower-case letters, digits and underscores');
  end if;
  if coalesce(prefix, '') !~ '^[A-Z][A-Z0-9]{0,7}-?$' then
    perform kernel.invalid(pg_catalog.format('%s: a prefix is up to eight capitals and digits, such as GR-', doc_type));
  end if;
  if pg_catalog.jsonb_typeof(moves) is distinct from 'array' then
    perform kernel.invalid(pg_catalog.format('%s: its moves are a list', doc_type));
  end if;
  -- the counter goes on: an upgrade changes the prefix and the first status, never next_no
  insert into kernel.numbering as x (business_id, doc_type, prefix, next_no, first_status)
  values (b, doc_type, prefix, 1, first_status)
  on conflict on constraint numbering_pkey do update set prefix = excluded.prefix, first_status = excluded.first_status;
  -- a move no longer named goes, unless a document of the type is in its from status
  for gone in
    select m.from_status, m.to_status from kernel.workflow_move m
     where m.business_id = b and m.doc_type = doc_type
       and not exists (select 1 from pg_catalog.jsonb_array_elements(moves) g
                        where g ->> 'from' = m.from_status and g ->> 'to' = m.to_status)
  loop
    select pg_catalog.count(*) into n from kernel.document x
     where x.business_id = b and x.doc_type = doc_type and x.status = gone.from_status;
    if n > 0 then
      perform kernel.refuse('doctype.move-in-use',
        pg_catalog.jsonb_build_object('doc_type', doc_type, 'from', gone.from_status, 'to', gone.to_status, 'documents', n),
        pg_catalog.format('%s: the move from %s to %s can''t go while %s document%s %s %s',
          doc_type, gone.from_status, gone.to_status, n, case when n = 1 then '' else 's' end,
          case when n = 1 then 'is' else 'are' end, gone.from_status));
    end if;
    delete from kernel.workflow_move m
     where m.business_id = b and m.doc_type = doc_type and m.from_status = gone.from_status and m.to_status = gone.to_status;
  end loop;
  for move in select * from pg_catalog.jsonb_array_elements(moves) loop
    if coalesce(move ->> 'from', '') !~ '^[a-z][a-z0-9_]{0,30}$' or coalesce(move ->> 'to', '') !~ '^[a-z][a-z0-9_]{0,30}$' then
      perform kernel.invalid(pg_catalog.format('%s: a move is from a status to a status', doc_type));
    end if;
    insert into kernel.workflow_move (business_id, doc_type, from_status, to_status, by_kernel)
    values (b, doc_type, move ->> 'from', move ->> 'to', coalesce((move ->> 'by_kernel')::boolean, false))
    on conflict on constraint workflow_move_pkey do update set by_kernel = excluded.by_kernel;
  end loop;
  return pg_catalog.jsonb_build_object('doc_type', doc_type, 'prefix', prefix);
end;
$$;

create function kernel.retire_doc_type(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  doc_type text := d ->> 'doc_type';
  n bigint;
begin
  select pg_catalog.count(*) into n from kernel.document x where x.business_id = b and x.doc_type = doc_type;
  if n > 0 then
    perform kernel.refuse('doctype.in-use', pg_catalog.jsonb_build_object('doc_type', doc_type, 'documents', n),
      pg_catalog.format('the document type %s has %s document%s: it stays', doc_type, n, case when n = 1 then '' else 's' end));
  end if;
  delete from kernel.link_kind k where k.business_id = b and (k.from_doc_type = doc_type or k.to_doc_type = doc_type);
  delete from kernel.workflow_move m where m.business_id = b and m.doc_type = doc_type;
  delete from kernel.numbering x where x.business_id = b and x.doc_type = doc_type;
  return pg_catalog.jsonb_build_object('doc_type', doc_type, 'retired', true);
end;
$$;

-- ---------------------------------------------------------------- link kinds

create function kernel.define_link_kind(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  kind text := d ->> 'kind';
  from_type text := d ->> 'from';
  to_type text := d ->> 'to';
begin
  if coalesce(kind, '') !~ '^[a-z][a-z0-9_]{0,30}$' then
    perform kernel.invalid('a link kind is lower-case letters, digits and underscores');
  end if;
  if not exists (select 1 from kernel.numbering x where x.business_id = b and x.doc_type = from_type)
     or not exists (select 1 from kernel.numbering x where x.business_id = b and x.doc_type = to_type) then
    perform kernel.invalid(pg_catalog.format('link kind %s: both %s and %s must be document types of the business',
      kind, coalesce(from_type, '(none)'), coalesce(to_type, '(none)')));
  end if;
  insert into kernel.link_kind (business_id, kind, from_doc_type, to_doc_type)
  values (b, kind, from_type, to_type)
  on conflict do nothing;
  return pg_catalog.jsonb_build_object('kind', kind, 'from', from_type, 'to', to_type);
end;
$$;

create function kernel.retire_link_kind(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  kind text := d ->> 'kind';
  n bigint;
begin
  select pg_catalog.count(*) into n from kernel.document_link l
    join kernel.document f on f.business_id = l.business_id and f.id = l.from_document_id
    join kernel.document t on t.business_id = l.business_id and t.id = l.to_document_id
   where l.business_id = b and l.kind = kind and f.doc_type = d ->> 'from' and t.doc_type = d ->> 'to';
  if n > 0 then
    perform kernel.refuse('linkkind.in-use', pg_catalog.jsonb_build_object('kind', kind, 'links', n),
      pg_catalog.format('the link kind %s has %s link%s: it stays', kind, n, case when n = 1 then '' else 's' end));
  end if;
  delete from kernel.link_kind k
   where k.business_id = b and k.kind = kind and k.from_doc_type = d ->> 'from' and k.to_doc_type = d ->> 'to';
  return pg_catalog.jsonb_build_object('kind', kind, 'retired', true);
end;
$$;

-- ---------------------------------------------------------------- tax codes

create function kernel.define_tax_code(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := d ->> 'code';
  rate_table text := d ->> 'rate_table';
begin
  if coalesce(code, '') !~ '^[A-Z][A-Z0-9_-]{0,15}$' then
    perform kernel.invalid('a tax code is up to sixteen capitals, digits, dashes and underscores, such as SR');
  end if;
  if coalesce(d ->> 'applies_to', 'sale') not in ('sale', 'purchase', 'both') then
    perform kernel.invalid(pg_catalog.format('tax code %s applies to sale, purchase or both', code));
  end if;
  if rate_table is not null
     and not exists (select 1 from control.rate_table t where t.business_id = b and t.code = rate_table) then
    perform kernel.invalid(pg_catalog.format('tax code %s: there is no rate table %s', code, rate_table));
  end if;
  insert into kernel.tax_code (business_id, code, name, applies_to, rate_table, rate_keys, rate_value, claimable)
  values (b, code, coalesce(d ->> 'name', code), coalesce(d ->> 'applies_to', 'sale'), rate_table,
          coalesce(d -> 'rate_keys', '{}'::jsonb), coalesce(d ->> 'rate_value', 'rate'),
          coalesce((d ->> 'claimable')::boolean, true))
  on conflict on constraint tax_code_pkey do update
    set name = excluded.name, applies_to = excluded.applies_to, rate_table = excluded.rate_table,
        rate_keys = excluded.rate_keys, rate_value = excluded.rate_value, claimable = excluded.claimable;
  return pg_catalog.jsonb_build_object('code', code);
end;
$$;

-- a tax code's rate on a day, from its table, as calculations read a table: never kept on the code (SGP-010)
create function kernel.tax_rate_on(code text, on_day date) returns numeric
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  t kernel.tax_code;
  row jsonb;
begin
  select * into t from kernel.tax_code x where x.business_id = b and x.code = code;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no tax code %s', code));
  end if;
  if t.rate_table is null then
    return 0;
  end if;
  row := control.find_rate_row(pg_catalog.jsonb_build_object('table', t.rate_table, 'keys', t.rate_keys, 'on', on_day));
  if row = 'null'::jsonb or row -> 'values' ->> t.rate_value is null then
    perform kernel.invalid(pg_catalog.format('tax code %s has no rate on %s', code, on_day));
  end if;
  return (row -> 'values' ->> t.rate_value)::numeric;
end;
$$;

create function kernel.retire_tax_code(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := d ->> 'code';
  n bigint;
begin
  select pg_catalog.count(*) into n from kernel.document_line l where l.tax_code = code and l.business_id = b;
  if n > 0 then
    perform kernel.refuse('taxcode.in-use', pg_catalog.jsonb_build_object('code', code, 'lines', n),
      pg_catalog.format('the tax code %s is on %s line%s: it stays', code, n, case when n = 1 then '' else 's' end));
  end if;
  delete from kernel.tax_code x where x.business_id = b and x.code = code;
  return pg_catalog.jsonb_build_object('code', code, 'retired', true);
end;
$$;

-- ---------------------------------------------------------------- templates

-- a template as the gate checked it (its names from the core's list, its condition an expression over a document)
create function control.define_template(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := d ->> 'code';
  doc_types text[];
  missing text;
begin
  select pg_catalog.array_agg(t) into doc_types from pg_catalog.jsonb_array_elements_text(d -> 'doc_types') t;
  select pg_catalog.string_agg(t, ', ') into missing from pg_catalog.unnest(doc_types) t
   where not exists (select 1 from kernel.numbering x where x.business_id = b and x.doc_type = t);
  if missing is not null then
    perform kernel.invalid(pg_catalog.format('template %s: %s is not a document type of the business', code, missing));
  end if;
  insert into control.template (business_id, code, doc_types, condition, ord, title, header, columns, totals, lines_text)
  values (b, code, doc_types, coalesce(d ->> 'condition', 'true'), coalesce((d ->> 'order')::integer, 1), d ->> 'title',
          coalesce(d -> 'header', '[]'), coalesce(d -> 'columns', '[]'), coalesce(d -> 'totals', '[]'),
          coalesce(d -> 'text', '[]'))
  on conflict on constraint template_pkey do update
    set doc_types = excluded.doc_types, condition = excluded.condition, ord = excluded.ord, title = excluded.title,
        header = excluded.header, columns = excluded.columns, totals = excluded.totals, lines_text = excluded.lines_text;
  return pg_catalog.jsonb_build_object('code', code);
end;
$$;

create function control.retire_template(d jsonb) returns jsonb
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  delete from control.template x where x.business_id = foundation.current_business() and x.code = d ->> 'code';
  select pg_catalog.jsonb_build_object('code', d ->> 'code', 'retired', true);
$$;

-- ---------------------------------------------------------------- settings

create function control.raise_settings_epoch() returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.setting_epoch as x (business_id, value) values (foundation.current_business(), 1)
  on conflict on constraint setting_epoch_pkey do update set value = x.value + 1;
$$;

create function control.define_setting(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := d ->> 'code';
  shape text := d ->> 'shape';
  held control.setting_def;
begin
  if coalesce(shape, '') !~ '^(text|flag|date|amount|location|choice:[a-z0-9_]+(\|[a-z0-9_]+)*|account:(money|quantity|boundary))$' then
    perform kernel.invalid(pg_catalog.format(
      'setting %s: a shape is text, flag, date, amount, location, choice:<a|b> or account:<kind>, not %s',
      code, coalesce(shape, '(none)')));
  end if;
  select * into held from control.setting_def x where x.business_id = b and x.code = code for update;
  -- a pack can't make a business's answer wrong
  if found and held.shape <> shape
     and exists (select 1 from control.setting_value v where v.business_id = b and v.code = code) then
    perform kernel.refuse('setting.shape-in-use', pg_catalog.jsonb_build_object('code', code),
      pg_catalog.format('setting %s has a value of the business: its shape stays %s', code, held.shape));
  end if;
  insert into control.setting_def (business_id, code, label, shape, default_value, from_a_date)
  values (b, code, d ->> 'label', shape, d ->> 'default', coalesce((d ->> 'from_a_date')::boolean, false))
  on conflict on constraint setting_def_pkey do update
    set label = excluded.label, shape = excluded.shape, default_value = excluded.default_value,
        from_a_date = excluded.from_a_date;
  perform control.raise_settings_epoch(); -- a setting defined
  return pg_catalog.jsonb_build_object('code', code);
end;
$$;

-- the value of a setting on a day: the latest the business set from that day or before, or the default
create function control.setting_on(code text, on_day date) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.jsonb_build_object('code', s.code, 'label', s.label, 'shape', s.shape,
           'value', coalesce(v.value, s.default_value), 'valid_from', v.valid_from, 'default', v.value is null)
    from control.setting_def s
    left join lateral (select x.value, x.valid_from from control.setting_value x
                        where x.business_id = s.business_id and x.code = s.code and x.valid_from <= on_day
                        order by x.valid_from desc, x.seq desc limit 1) v on true
   where s.business_id = foundation.current_business() and s.code = setting_on.code
$$;

create function control.set_setting(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  code text := d ->> 'code';
  value text := d ->> 'value';
  s control.setting_def;
  today date;
  from_day date;
  kind text;
begin
  select * into s from control.setting_def x where x.business_id = b and x.code = code;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no setting %s', coalesce(code, '(none)')));
  end if;
  if value is null then
    perform kernel.invalid(pg_catalog.format('setting %s: a value is required', code));
  end if;
  select (pg_catalog.now() at time zone x.time_zone)::date into today from foundation.business x where x.id = b;
  begin
    from_day := (d ->> 'valid_from')::date;
  exception when others then
    perform kernel.invalid(pg_catalog.format('setting %s: valid_from is a date', code));
  end;
  if s.from_a_date then
    if from_day is null then
      perform kernel.invalid(pg_catalog.format('setting %s changes from a date: valid_from is required', code));
    end if;
    -- never backwards (SGP-007)
    if from_day < today then
      perform kernel.refuse('setting.backdated', pg_catalog.jsonb_build_object('code', code, 'valid_from', from_day, 'today', today),
        pg_catalog.format('setting %s changes from a date, never backwards: %s is before today, %s', code, from_day, today));
    end if;
  else
    from_day := coalesce(from_day, today);
  end if;
  -- the value is what the shape says
  if s.shape like 'account:%' then
    select a.kind into kind from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(value);
    if kind is distinct from pg_catalog.split_part(s.shape, ':', 2) then
      perform kernel.invalid(pg_catalog.format('setting %s takes a %s account: %s is %s', code,
        pg_catalog.split_part(s.shape, ':', 2), value,
        case when kind is null then 'not an account' else pg_catalog.format('a %s account', kind) end));
    end if;
  elsif s.shape = 'location' then
    if not exists (select 1 from kernel.account a where a.business_id = b and a.kind = 'quantity'
                                                     and pg_catalog.upper(a.code) = pg_catalog.upper(value)) then
      perform kernel.invalid(pg_catalog.format('setting %s takes a location: %s is not one', code, value));
    end if;
  elsif s.shape like 'choice:%' then
    if not value = any (pg_catalog.string_to_array(pg_catalog.substr(s.shape, 8), '|')) then
      perform kernel.invalid(pg_catalog.format('setting %s is one of %s: %s is not one of them', code,
        pg_catalog.replace(pg_catalog.substr(s.shape, 8), '|', ', '), value));
    end if;
  elsif s.shape = 'flag' then
    if value not in ('true', 'false') then
      perform kernel.invalid(pg_catalog.format('setting %s is true or false, not %s', code, value));
    end if;
  elsif s.shape = 'date' then
    begin
      perform value::date;
    exception when others then
      perform kernel.invalid(pg_catalog.format('setting %s is a date, not %s', code, value));
    end;
  elsif s.shape = 'amount' then
    if value !~ '^-?[0-9]+(\.[0-9]+)?$' then
      perform kernel.invalid(pg_catalog.format('setting %s is an amount, not %s', code, value));
    end if;
  end if;
  insert into control.setting_value (business_id, code, value, valid_from, event_id)
  values (b, code, value, from_day, ev);
  perform control.raise_settings_epoch(); -- a value set
  return pg_catalog.jsonb_build_object('code', code, 'value', value, 'valid_from', from_day);
end;
$$;

create function control.retire_setting(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := d ->> 'code';
  n bigint;
begin
  select pg_catalog.count(*) into n from control.setting_value v where v.code = code and v.business_id = b;
  if n > 0 then
    perform kernel.refuse('setting.in-use', pg_catalog.jsonb_build_object('code', code, 'values', n),
      pg_catalog.format('the business has set setting %s: it stays', code));
  end if;
  delete from control.setting_def x where x.business_id = b and x.code = code;
  perform control.raise_settings_epoch(); -- a setting retired
  return pg_catalog.jsonb_build_object('code', code, 'retired', true);
end;
$$;

-- the group settings: the owner has it (group:*); the managers by default, grantable like every group
create function control.business_ships_settings_group() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into control.permission (business_id, role_code, resource, scope_kind, allowed_inputs)
  values (new.id, 'manager', 'group:settings', 'all', null);
  return null;
end;
$$;
-- after business_ships_access_roles (triggers fire in the order of their names): the role is there
create trigger business_ships_settings_group after insert on foundation.business
  for each row execute function control.business_ships_settings_group();
insert into control.permission (business_id, role_code, resource, scope_kind, allowed_inputs)
select r.business_id, 'manager', 'group:settings', 'all', null from control.role r
 where r.code = 'manager'
   and not exists (select 1 from control.permission p where p.business_id = r.business_id and p.role_code = 'manager'
                                                       and p.resource = 'group:settings');

-- ---------------------------------------------------------------- the pack's objects in use

-- what holds a pack's object back from removal (0058's, as it was): and the five new kinds
create or replace function control.pack_object_use(kind text, code text) returns text
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  n bigint;
  f foundation.field_def;
  readers text;
begin
  if kind = 'account' then
    select pg_catalog.count(*) into n from kernel.entry_line l
      join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
     where a.business_id = b and a.code = code;
    return case when n > 0 then pg_catalog.format('it has %s entry line%s', n, case when n = 1 then '' else 's' end) end;
  elsif kind = 'field' then
    f := kernel.field_named(b, pg_catalog.split_part(code, '.', 1), pg_catalog.substr(code, pg_catalog.strpos(code, '.') + 1));
    if f.id is null then
      return null;
    end if;
    -- a field of a variant holds its values in the variants' attributes, by its name (task 8b-2)
    if f.record_type = 'variant' then
      select pg_catalog.count(*) into n from kernel.item_variant v where v.business_id = b and v.attributes ? f.name;
      return case when n > 0 then pg_catalog.format('it holds values in %s variant%s', n, case when n = 1 then '' else 's' end) end;
    end if;
    -- a field of a line holds its values on the lines (task 5e)
    if f.record_type = 'line' then
      select pg_catalog.count(*) into n from kernel.line_custom c where c.business_id = b and c.custom ? f.slot;
      return case when n > 0 then pg_catalog.format('it holds values on %s line%s', n, case when n = 1 then '' else 's' end) end;
    end if;
    select pg_catalog.count(distinct r.record_id) into n from kernel.record_custom r
     where r.business_id = b and r.custom ? f.slot;
    return case when n > 0 then pg_catalog.format('it holds values in %s record%s', n, case when n = 1 then '' else 's' end) end;
  elsif kind = 'role' then
    select pg_catalog.count(*) into n from control.role_grant g
     where g.business_id = b and g.role_code = code and g.revoked_at is null;
    return case when n > 0 then pg_catalog.format('it is granted %s time%s', n, case when n = 1 then '' else 's' end) end;
  elsif kind = 'calculation' then
    select pg_catalog.count(*) into n from control.derivation d where d.business_id = b and d.calculation_code = code;
    return case when n > 0 then pg_catalog.format('it has %s value%s posted', n, case when n = 1 then '' else 's' end) end;
  elsif kind = 'measure' then
    -- a measure of the business's own that reads it would stop checking (task 5e); a pack's own go first (task 8b-1)
    select pg_catalog.string_agg(m.code, ', ' order by m.code) into readers from control.report_measure m
     where m.business_id = b and m.kind = 'business' and m.origin = 'business' and m.retired_event_id is null
       and m.expression ~ ('\m' || code || '\M');
    return case when readers is not null then pg_catalog.format('the business''s measure %s reads it', readers) end;
  elsif kind = 'doc_type' then
    select pg_catalog.count(*) into n from kernel.document x where x.business_id = b and x.doc_type = code;
    return case when n > 0 then pg_catalog.format('it has %s document%s', n, case when n = 1 then '' else 's' end) end;
  elsif kind = 'link_kind' then
    -- not f: f is this function's field
    select pg_catalog.count(*) into n from kernel.document_link l
      join kernel.document fd on fd.business_id = l.business_id and fd.id = l.from_document_id
      join kernel.document td on td.business_id = l.business_id and td.id = l.to_document_id
     where l.business_id = b and l.kind || '/' || fd.doc_type || '/' || td.doc_type = code;
    return case when n > 0 then pg_catalog.format('it has %s link%s', n, case when n = 1 then '' else 's' end) end;
  elsif kind = 'tax_code' then
    select pg_catalog.count(*) into n from kernel.document_line l where l.business_id = b and l.tax_code = code;
    return case when n > 0 then pg_catalog.format('it is on %s line%s', n, case when n = 1 then '' else 's' end) end;
  elsif kind = 'setting' then
    select pg_catalog.count(*) into n from control.setting_value v where v.business_id = b and v.code = code;
    return case when n > 0 then 'the business has set its own value' end;
  end if;
  return null;
end;
$$;

-- ---------------------------------------------------------------- account.add's flag (task 2b's valuation)

-- an account, as kernel.add_record makes it; then, when asked, the flag that it values stock, by variant, against
-- its cost account (0059's columns, its check: a money account, with a cost account)
create function kernel.add_account(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  added jsonb;
  values_stock boolean := coalesce((d ->> 'values_stock')::boolean, false);
  cost uuid;
  cost_kind text;
begin
  if values_stock and coalesce(d ->> 'kind', '') <> 'money' then
    perform kernel.invalid(pg_catalog.format('account %s: only a money account values stock', d ->> 'code'));
  end if;
  if (d ->> 'cost_account' is not null) and not values_stock then
    perform kernel.invalid(pg_catalog.format('account %s: a cost account goes with values_stock', d ->> 'code'));
  end if;
  if values_stock then
    select a.id, a.kind into cost, cost_kind from kernel.account a
     where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(d ->> 'cost_account');
    if cost is null or cost_kind <> 'money' then
      perform kernel.invalid(pg_catalog.format('account %s values stock against a money cost account: %s is not one',
        d ->> 'code', coalesce(d ->> 'cost_account', '(none)')));
    end if;
  end if;
  added := kernel.add_record('account', d - 'values_stock' - 'cost_account');
  if values_stock then
    update kernel.account a set valued_by_variant = true, cost_account_id = cost
     where a.business_id = b and a.id = (added ->> 'id')::uuid;
  end if;
  return added;
end;
$$;

grant execute on function kernel.add_account(jsonb) to ledger_app;
grant execute on function control.set_setting(jsonb) to ledger_app;
grant execute on function control.setting_on(text, date) to ledger_app;
