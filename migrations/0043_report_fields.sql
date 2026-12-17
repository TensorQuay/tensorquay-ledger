-- M7, task 5c: a record's fields as groupings (design m7-shared-services.md, "Task 5c in detail").
--
-- - A subject names the columns that hold the id of a row's party and of its item; the journal's view gains them.
-- - control.record_fields_on(kind, day): each party's (or item's) fields by name as they stand on a day, only those of
--   the classes the session holds. A report joins it once for a question.

alter table control.report_subject
  add column party_column text check (party_column ~ '^[a-z][a-z0-9_]{0,62}$'),
  add column item_column text check (item_column ~ '^[a-z][a-z0-9_]{0,62}$');
update control.report_subject set party_column = 'party_id', item_column = 'item_id'
 where code = 'journal_line' and origin = 'core';

-- The journal's view as migration 0041 made it, with the two ids at its end. The scope it states is unchanged.
create or replace view reporting.journal_line with (security_barrier) as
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
         d.number as document,
         -- the ids of the line's party and item: a record's fields are joined on them (task 5c)
         l.party_id,
         v.item_id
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

-- The core's subject as 0041 ships it, with the two columns, for a business made from now on.
create or replace function control.ship_report_model(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.report_subject (business_id, code, view_name, day_column, unit_column, dims_column, read_group, origin,
                                      party_column, item_column)
  values (b, 'journal_line', 'journal_line', 'day', 'units', 'dims', 'journal-read', 'core', 'party_id', 'item_id')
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

-- Each party's, or each item's, fields by name as they stand on a day: the business's today when the day is empty.
-- - An effective field is of the version in force by the end of that day, in the business's time; a fact is the
--   latest known (as control.calculation_context reads them, which reads a day at its first moment).
-- - A record that did not exist yet on that day has no row.
-- - Only the fields of the classes the session holds. A personal value is not kept with these (migration 0025 keeps
--   it apart, read through a log), so it is never among them.
create function control.record_fields_on(kind text, day text) returns table (record_id uuid, fields jsonb)
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  zone text;
  on_day date;
  until timestamptz;
begin
  if kind is null or kind not in ('party', 'item') then
    perform kernel.invalid('fields are read of a party or of an item');
  end if;
  select z.time_zone into zone from foundation.business z where z.id = b;
  on_day := case when coalesce(day, '') = '' then (pg_catalog.now() at time zone zone)::date else day::date end;
  until := ((on_day + 1)::timestamp at time zone zone);
  return query
  with versions as (
    select v.party_id as id,
           pg_catalog.max(v.version) filter (where v.valid_from < until) as then_version
      from kernel.party_version v
     where v.business_id = b and kind = 'party'
     group by v.party_id
    union all
    select v.item_id,
           pg_catalog.max(v.version) filter (where v.valid_from < until)
      from kernel.item_version v
     where v.business_id = b and kind = 'item'
     group by v.item_id),
  customs as (
    select x.id,
           (select r.custom from kernel.record_custom r
             where r.business_id = b and r.kind = kind and r.record_id = x.id and r.version <= x.then_version
             order by r.version desc limit 1) as then_custom,
           (select r.custom from kernel.record_custom r
             where r.business_id = b and r.kind = kind and r.record_id = x.id
             order by r.version desc limit 1) as latest_custom
      from versions x
     where x.then_version is not null)
  select c.id,
         coalesce((select pg_catalog.jsonb_object_agg(
                            f.name, case when f.time_kind = 'fact' then c.latest_custom -> f.slot else c.then_custom -> f.slot end)
                     from foundation.field_def f
                    where f.business_id = b and f.record_type = kind and f.origin <> 'core'
                      and f.slot is not null and foundation.holds_class(f.field_class)
                      and case when f.time_kind = 'fact' then c.latest_custom ? f.slot else c.then_custom ? f.slot end),
                  '{}'::jsonb)
    from customs c;
end;
$$;

grant execute on function control.record_fields_on(text, text) to ledger_app;
