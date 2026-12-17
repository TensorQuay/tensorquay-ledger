-- M7, task 5: the reporting model (design m7-shared-services.md, "Task 5 in detail"; decision 0013).
--
-- - The model: control.report_subject, control.report_measure, control.report_grouping. Words, never SQL: a base
--   measure is an aggregate, a column and a sign. Every name is a plain word, checked here; the builder quotes it.
-- - The schema reporting: views only (DEPENDENCIES.md, section 7).
-- - reporting.journal_line: one row for each line of a posted entry, of the units the session reaches: the view
--   states the scope of the entries' own policy, once for an entry.
-- - The core's subject, measures and groupings come with a business.
-- The service's role reads the model and writes none of it.

create table control.report_subject (
  business_id  uuid not null references foundation.business (id),
  code         text not null check (code ~ '^[a-z][a-z0-9_]{0,62}$'),
  -- a view of the schema reporting
  view_name    text not null check (view_name ~ '^[a-z][a-z0-9_]{0,62}$'),
  -- the day of a row, on the business's own calendar
  day_column   text not null check (day_column ~ '^[a-z][a-z0-9_]{0,62}$'),
  -- the codes of the units from the root down to the row's own: a roll-up and a filter read it
  unit_column  text not null check (unit_column ~ '^[a-z][a-z0-9_]{0,62}$'),
  -- the row's dimensions, one value for each
  dims_column  text check (dims_column ~ '^[a-z][a-z0-9_]{0,62}$'),
  -- the group of the read that may ask it
  read_group   text not null check (read_group ~ '^[a-z][a-z-]{0,40}$'),
  origin       text not null check (origin in ('core', 'pack')),
  primary key (business_id, code)
);

create table control.report_measure (
  business_id       uuid not null,
  subject_code      text not null,
  code              text not null check (code ~ '^[a-z][a-z0-9_]{0,62}$'),
  version           integer not null default 1 check (version >= 1),
  kind              text not null check (kind in ('base', 'business')),
  -- a base measure: an aggregate over a column, of the values of one sign
  aggregate         text check (aggregate in ('sum', 'count', 'min', 'max', 'avg')),
  column_name       text check (column_name ~ '^[a-z][a-z0-9_]{0,62}$'),
  sign              text not null default 'any' check (sign in ('any', 'positive', 'negative')),
  value_kind        text not null check (value_kind in ('money', 'quantity', 'number')),
  -- a business measure: arithmetic over measures (task 5b)
  expression        text,
  origin            text not null check (origin in ('core', 'pack', 'business')),
  created_event_id  uuid,
  retired_event_id  uuid,
  primary key (business_id, subject_code, code, version),
  foreign key (business_id, subject_code) references control.report_subject (business_id, code),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id) deferrable initially deferred,
  foreign key (business_id, retired_event_id) references kernel.event (business_id, id) deferrable initially deferred,
  check ((kind = 'base') = (aggregate is not null)),
  check ((kind = 'business') = (expression is not null)),
  check (kind = 'business' or aggregate = 'count' or column_name is not null)
);
-- a question finds its subject by its measures: one live measure of a code in a business
create unique index report_measure_one_live on control.report_measure (business_id, code) where retired_event_id is null;

create table control.report_grouping (
  business_id   uuid not null,
  subject_code  text not null,
  code          text not null check (code ~ '^[a-z][a-z0-9_]{0,62}$'),
  -- a column's own value; a unit (rolled up, filtered with all under it); a day, or its month or year
  kind          text not null check (kind in ('column', 'unit', 'day', 'month', 'year')),
  column_name   text not null check (column_name ~ '^[a-z][a-z0-9_]{0,62}$'),
  origin        text not null check (origin in ('core', 'pack')),
  primary key (business_id, subject_code, code),
  foreign key (business_id, subject_code) references control.report_subject (business_id, code)
);

create schema reporting;
grant usage on schema reporting to ledger_app;
alter default privileges for role ledger_owner in schema reporting grant select on tables to ledger_app;

-- One row for each line of a posted entry. A hold is not posted; a void is nothing.
--
-- The view states the session's scope itself, once for an entry, in the words of the entries' own policy
-- (entry_in_scope, migration 0015): the session's business; every unit, or the units the session reaches, or the
-- entries its own actor made. Read as its caller instead, row-level security would be asked twice for every line (the
-- line's policy asks the entry's again): measured, three and a half times slower. A test holds the two equal, for
-- every kind of session. The settings are read once for a question, not once for a row.
create view reporting.journal_line with (security_barrier) as
  -- each unit with the codes from the root down to it: worked out once for a question, not for every line
  with unit_codes as materialized (
    select o.business_id, o.id,
           array(select up.code from foundation.org_unit up
                  where up.business_id = o.business_id and o.path like up.path || '%'
                  order by length(up.path)) as codes
      from foundation.org_unit o)
  select l.business_id,
         l.entry_id,
         l.line_no,
         (e.effective_at at time zone b.time_zone)::date as day,
         a.code as account,
         a.kind as account_kind,
         v.sku as item,
         p.code as party,
         u.codes as units,
         l.currency,
         l.amount_minor,
         l.quantity,
         l.dims,
         d.number as document
    from kernel.entry e
    join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
    join foundation.business b on b.id = e.business_id
    join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
    join unit_codes u on u.business_id = l.business_id and u.id = l.org_unit_id
    left join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
    left join kernel.party p on p.business_id = l.business_id and p.id = l.party_id
    left join kernel.document d on d.business_id = e.business_id and d.id = e.document_id
   where e.phase = 'posted'
     and e.business_id::text = (select coalesce(pg_catalog.current_setting('ledger.business_id', true), ''))
     and ((select coalesce(pg_catalog.current_setting('ledger.scope', true), '')) = 'all'
          or e.org_unit_id::text = any ((select pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.units', true), ''), ','))::text[])
          or ((select coalesce(pg_catalog.current_setting('ledger.own', true), '')) = 'yes'
              and foundation.sees_own_event(e.business_id, e.event_id)));

-- The core's subject, measures and groupings, for one business.
create function control.ship_report_model(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.report_subject (business_id, code, view_name, day_column, unit_column, dims_column, read_group, origin)
  values (b, 'journal_line', 'journal_line', 'day', 'units', 'dims', 'journal-read', 'core')
  on conflict do nothing;
  insert into control.report_measure (business_id, subject_code, code, kind, aggregate, column_name, sign, value_kind, origin)
  values (b, 'journal_line', 'amount_total', 'base', 'sum', 'amount_minor', 'any', 'money', 'core'),
         (b, 'journal_line', 'amount_in', 'base', 'sum', 'amount_minor', 'positive', 'money', 'core'),
         (b, 'journal_line', 'amount_out', 'base', 'sum', 'amount_minor', 'negative', 'money', 'core'),
         (b, 'journal_line', 'quantity_total', 'base', 'sum', 'quantity', 'any', 'quantity', 'core'),
         (b, 'journal_line', 'quantity_in', 'base', 'sum', 'quantity', 'positive', 'quantity', 'core'),
         (b, 'journal_line', 'quantity_out', 'base', 'sum', 'quantity', 'negative', 'quantity', 'core'),
         (b, 'journal_line', 'line_count', 'base', 'count', null, 'any', 'number', 'core')
  on conflict do nothing;
  insert into control.report_grouping (business_id, subject_code, code, kind, column_name, origin)
  values (b, 'journal_line', 'account', 'column', 'account', 'core'),
         (b, 'journal_line', 'account_kind', 'column', 'account_kind', 'core'),
         (b, 'journal_line', 'item', 'column', 'item', 'core'),
         (b, 'journal_line', 'party', 'column', 'party', 'core'),
         (b, 'journal_line', 'currency', 'column', 'currency', 'core'),
         (b, 'journal_line', 'document', 'column', 'document', 'core'),
         (b, 'journal_line', 'unit', 'unit', 'units', 'core'),
         (b, 'journal_line', 'day', 'day', 'day', 'core'),
         (b, 'journal_line', 'month', 'month', 'day', 'core'),
         (b, 'journal_line', 'year', 'year', 'day', 'core')
  on conflict do nothing;
$$;

create function control.business_gets_report_model() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  perform control.ship_report_model(new.id);
  return null;
end;
$$;
create trigger business_ships_report_model after insert on foundation.business
  for each row execute function control.business_gets_report_model();

select control.ship_report_model(b.id) from foundation.business b;
