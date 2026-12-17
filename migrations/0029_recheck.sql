-- M5, task 9: values over a period in parts, the recheck, explain and task.close (design
-- m5-dictionary-rules-calculations.md, sections 6.6, 8.4 and "Task 9 in detail").

-- A derivation over a period reads each version of the party it used: the version is part of what it read.
alter table control.derivation_read drop constraint derivation_read_pkey;
create unique index derivation_read_once on control.derivation_read
  (business_id, derivation_id, source_kind, source_id, coalesce(source_version, 0));

-- What `calculation.post` and `calculation.recheck` read for one party as of a day: the version of the calculation in
-- force then; the party's version in force then; the period that holds the day; and the period cut into parts by each
-- day inside it on which an effective input changes (a party version taking effect, a row of a declared table
-- beginning, or the day after one ends). Each part has the party's version in force on its first day, the record's
-- values (an effective field from that version, a fact field from the latest), and the rows in force that day. A part
-- before the party's first version is left out: it counts for nothing.
create or replace function control.calculation_context(d jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  as_of date := (d ->> 'as_of')::date;
  zone text;
  c control.calculation;
  party_id uuid;
  party_code text;
  then_version integer;
  latest_version integer;
  latest_custom jsonb;
  first_day date;
  last_day date;
  cuts date[];
  i integer;
  part_from date;
  part_to date;
  part_version integer;
  part_custom jsonb;
  record_ jsonb;
  parts jsonb := '[]'::jsonb;
  f record;
begin
  select z.time_zone into zone from foundation.business z where z.id = b;
  select x.* into c from control.calculation x
   where x.business_id = b and x.code = d ->> 'calculation' and x.valid_from <= as_of
     and (x.valid_to is null or x.valid_to >= as_of);
  if not found then
    perform kernel.invalid(pg_catalog.format('no version of %s is in force on %s', d ->> 'calculation', as_of));
  end if;
  select p.id, p.code into party_id, party_code from kernel.party p
   where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(d ->> 'for');
  if party_id is null then
    perform kernel.invalid(pg_catalog.format('there is no party %s', d ->> 'for'));
  end if;
  -- in force on a day: at its start, in the business's time (a version never takes effect before the one it
  -- follows, so the latest of those is the one)
  select pg_catalog.max(v.version) into then_version from kernel.party_version v
   where v.business_id = b and v.party_id = party_id
     and v.valid_from <= (as_of::timestamp at time zone zone);
  if then_version is null then
    perform kernel.invalid(pg_catalog.format('the party %s did not exist yet on %s', d ->> 'for', as_of));
  end if;
  select pg_catalog.max(v.version) into latest_version from kernel.party_version v
   where v.business_id = b and v.party_id = party_id;
  select r.custom into latest_custom from kernel.record_custom r
   where r.business_id = b and r.kind = 'party' and r.record_id = party_id
   order by r.version desc limit 1;

  -- the period: a year (the only period in M5)
  first_day := pg_catalog.make_date(pg_catalog.date_part('year', as_of)::integer, 1, 1);
  last_day := pg_catalog.make_date(pg_catalog.date_part('year', as_of)::integer, 12, 31);
  -- the days inside it on which an effective input changes: a version in force from the start of a day changes that
  -- day, one from later in a day the next
  select pg_catalog.array_agg(x.cut order by x.cut) into cuts from (
    select case when (v.valid_from at time zone zone)::time = time '00:00' then (v.valid_from at time zone zone)::date
                else (v.valid_from at time zone zone)::date + 1 end as cut
      from kernel.party_version v where v.business_id = b and v.party_id = party_id
    union
    select r.valid_from from control.rate_row r
     where r.business_id = b and r.table_code in (select pg_catalog.jsonb_array_elements_text(c.tables))
    union
    select r.valid_to + 1 from control.rate_row r
     where r.business_id = b and r.table_code in (select pg_catalog.jsonb_array_elements_text(c.tables))
       and r.valid_to is not null) x
   where x.cut > first_day and x.cut <= last_day;
  cuts := array[first_day] || coalesce(cuts, '{}'::date[]);

  for i in 1 .. pg_catalog.array_length(cuts, 1) loop
    part_from := cuts[i];
    part_to := coalesce(cuts[i + 1] - 1, last_day);
    select pg_catalog.max(v.version) into part_version from kernel.party_version v
     where v.business_id = b and v.party_id = party_id
       and v.valid_from <= (part_from::timestamp at time zone zone);
    continue when part_version is null;
    select r.custom into part_custom from kernel.record_custom r
     where r.business_id = b and r.kind = 'party' and r.record_id = party_id and r.version <= part_version
     order by r.version desc limit 1;
    record_ := '{}'::jsonb;
    for f in select x.name, x.slot, x.time_kind from foundation.field_def x
              where x.business_id = b and x.record_type = 'party' and x.origin <> 'core'
                and x.name in (select pg_catalog.jsonb_array_elements_text(c.fields)) loop
      if f.time_kind = 'fact' then
        if latest_custom ? f.slot then
          record_ := record_ || pg_catalog.jsonb_build_object(f.name, latest_custom -> f.slot);
        end if;
      elsif part_custom ? f.slot then
        record_ := record_ || pg_catalog.jsonb_build_object(f.name, part_custom -> f.slot);
      end if;
    end loop;
    parts := parts || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
      'from', part_from, 'to', part_to, 'days', part_to - part_from + 1, 'version', part_version, 'record', record_,
      'rows', coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('id', r.id, 'table', r.table_code,
                                                    'keys', r.keys, 'values', r."values", 'valid_from', r.valid_from)
                                                    order by r.table_code, r.valid_from)
                          from control.rate_row r
                         where r.business_id = b and r.table_code in (select pg_catalog.jsonb_array_elements_text(c.tables))
                           and r.valid_from <= part_from and (r.valid_to is null or r.valid_to >= part_from)), '[]'::jsonb)));
  end loop;

  return pg_catalog.jsonb_build_object(
    'calculation', pg_catalog.jsonb_build_object('code', c.code, 'version', c.version, 'formula', c.formula,
                                                 'fields', c.fields, 'tables', c.tables, 'period', c.period,
                                                 'output_scale', c.output_scale, 'on_input_change', c.on_input_change),
    'as_of', as_of,
    'party', pg_catalog.jsonb_build_object('id', party_id, 'code', party_code, 'version_then', then_version,
                                           'latest_version', latest_version),
    'period', pg_catalog.jsonb_build_object('start', first_day, 'end', last_day, 'days', last_day - first_day + 1),
    'parts', parts,
    'schema', control.calculation_schema(pg_catalog.jsonb_build_object('record_type', c.record_type, 'fields', c.fields,
                                                                        'tables', c.tables)),
    -- the start of that day in the business's time, as an instant in UTC
    'effective_at', pg_catalog.to_char((as_of::timestamp at time zone zone) at time zone 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'));
end;
$$;

-- The derivation of a value just posted, in this event, as task 8 kept it, and for an adjustment the value it adjusts
-- and the event that caused it.
create or replace function control.record_derivation(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  new_id uuid;
  source jsonb;
begin
  insert into control.derivation (business_id, calculation_code, version, party_id, as_of, value, posting, inputs,
                                  adjusts_id, cause_event_id, created_event_id)
  values (b, d ->> 'calculation', (d ->> 'version')::integer, (d ->> 'party_id')::uuid, (d ->> 'as_of')::date,
          d ->> 'value', d -> 'posting', d -> 'inputs', (d ->> 'adjusts')::uuid, (d ->> 'cause')::uuid, ev)
  returning id into new_id;
  for source in select * from pg_catalog.jsonb_array_elements(coalesce(d -> 'reads', '[]'::jsonb)) loop
    insert into control.derivation_read (business_id, derivation_id, source_kind, source_id, source_version)
    values (b, new_id, source ->> 'kind', (source ->> 'id')::uuid, (source ->> 'version')::integer);
  end loop;
  return pg_catalog.jsonb_build_object('derivation', new_id);
end;
$$;

-- A recheck due: one follow-up of the job for this event, however many inputs it changed (CAL-012).
create function control.add_recheck(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.follow_up (business_id, rule_code, cause_event_id, command, inputs, key)
  values (b, 'calculation.recheck', kernel.current_event_id(), 'calculation.recheck',
          pg_catalog.jsonb_build_object('cause', kernel.current_event_id()), 'recheck:' || kernel.current_event_id())
  on conflict (business_id, key) do nothing
$$;

-- A new version of a party that a value was derived for
create function control.party_version_recheck() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  if exists (select 1 from control.derivation x where x.business_id = new.business_id and x.party_id = new.party_id) then
    perform control.add_recheck(new.business_id);
  end if;
  return null;
end;
$$;
create trigger party_version_recheck after insert on kernel.party_version
  for each row execute function control.party_version_recheck();

-- A row closing, of a table a value's calculation reads
create function control.rate_row_recheck() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  if old.valid_to is null and new.valid_to is not null
     and exists (select 1 from control.derivation x
                   join control.calculation c on c.business_id = x.business_id and c.code = x.calculation_code
                                             and c.version = x.version
                  where x.business_id = new.business_id and c.tables ? new.table_code) then
    perform control.add_recheck(new.business_id);
  end if;
  return null;
end;
$$;
create trigger rate_row_recheck after update on control.rate_row
  for each row execute function control.rate_row_recheck();

-- What a recheck rechecks: each value (a first derivation, with every value posted for it so far) of the parties a
-- cause changed or the tables it closed a row of, or of the party or calculation named, or every value. Each with its
-- policy, what it posted, and its cause: the one given, or else the latest event that superseded a version, or closed
-- a row, that the value read.
create function control.recheck_values(d jsonb) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with b as (select foundation.current_business() as id),
  firsts as (
    select x.* from control.derivation x, b
     where x.business_id = b.id and x.adjusts_id is null
       and (d ->> 'party' is null or x.party_id = (select p.id from kernel.party p
                                                     where p.business_id = b.id and pg_catalog.upper(p.code) = pg_catalog.upper(d ->> 'party')))
       and (d ->> 'calculation' is null or x.calculation_code = d ->> 'calculation')
       and (d ->> 'cause' is null
            or x.party_id in (select v.party_id from kernel.party_version v
                               where v.business_id = b.id and v.created_event_id = (d ->> 'cause')::uuid)
            or exists (select 1 from control.rate_row r
                         join control.calculation c on c.business_id = x.business_id and c.code = x.calculation_code
                                                   and c.version = x.version
                        where r.business_id = b.id and r.closed_event_id = (d ->> 'cause')::uuid
                          and c.tables ? r.table_code))
  )
  select pg_catalog.jsonb_build_object('values', coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
           'first', f.id,
           'calculation', f.calculation_code,
           'party', (select p.code from kernel.party p where p.business_id = f.business_id and p.id = f.party_id),
           'as_of', f.as_of,
           'posting', f.posting,
           'policy', (select c.on_input_change from control.calculation c
                       where c.business_id = f.business_id and c.code = f.calculation_code and c.version = f.version),
           'posted', (select pg_catalog.jsonb_agg(a.value order by a.created_event_id) from control.derivation a
                       where a.business_id = f.business_id and (a.id = f.id or a.adjusts_id = f.id)),
           'cause', coalesce(d ->> 'cause', (
             select e.id::text from kernel.event e
              where e.business_id = f.business_id and e.id in (
                select v.created_event_id from control.derivation a
                  join control.derivation_read s on s.business_id = a.business_id and s.derivation_id = a.id
                  join kernel.party_version v on v.business_id = s.business_id and v.party_id = s.source_id
                                             and v.version > s.source_version
                 where s.source_kind = 'party_version' and a.business_id = f.business_id
                   and (a.id = f.id or a.adjusts_id = f.id)
                union
                select r.closed_event_id from control.derivation a
                  join control.derivation_read s on s.business_id = a.business_id and s.derivation_id = a.id
                  join control.rate_row r on r.business_id = s.business_id and r.id = s.source_id
                 where s.source_kind = 'rate_row' and r.closed_event_id is not null and a.business_id = f.business_id
                   and (a.id = f.id or a.adjusts_id = f.id))
              order by e.seq desc limit 1))
         ) order by f.id), '[]'::jsonb))
    from firsts f
$$;

-- `flag`: one open task for a value whose inputs changed, naming the value posted and the value now; none more while
-- one is open (CAL-006).
create function control.flag_value(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  open_id uuid;
begin
  select t.id into open_id from control.task t
   where t.business_id = b and t.kind = 'flag' and t.status = 'open' and t.subject ->> 'derivation' = d ->> 'derivation';
  if open_id is not null then
    return pg_catalog.jsonb_build_object('task', open_id, 'opened', false);
  end if;
  insert into control.task (business_id, kind, subject, sentence, created_event_id)
  values (b, 'flag',
          pg_catalog.jsonb_build_object('derivation', d ->> 'derivation', 'calculation', d ->> 'calculation',
                                        'party', d ->> 'party', 'as_of', d ->> 'as_of', 'posted', d ->> 'posted',
                                        'now', d ->> 'now'),
          pg_catalog.format('The value of %s for %s as of %s was posted as %s; computed again it is %s. Nothing was changed: a person decides.',
                            d ->> 'calculation', d ->> 'party', d ->> 'as_of', d ->> 'posted', d ->> 'now'),
          ev)
  returning id into open_id;
  return pg_catalog.jsonb_build_object('task', open_id, 'opened', true);
end;
$$;

-- `task.close`: an open task closed, with a note, by this event.
create function control.close_task(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  t control.task;
begin
  select x.* into t from control.task x where x.business_id = b and x.id::text = d ->> 'task' for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('there is no task %s', d ->> 'task'));
  end if;
  if t.status <> 'open' then
    perform kernel.invalid(pg_catalog.format('the task %s is closed already', t.id));
  end if;
  update control.task x set status = 'closed', closed_event_id = ev, note = d ->> 'note'
   where x.business_id = b and x.id = t.id;
  return pg_catalog.jsonb_build_object('task', t.id, 'status', 'closed');
end;
$$;

-- One value explained: its calculation and the version that made it, the formula, what that version declares (for
-- its words), the value, the day, the values it read, and its cause (the command and its day), none for a first value.
create function control.explained(b uuid, x control.derivation) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.jsonb_build_object(
    'id', x.id, 'calculation', x.calculation_code, 'version', x.version, 'formula', c.formula,
    'fields', c.fields, 'tables', c.tables,
    'schema', control.calculation_schema(pg_catalog.jsonb_build_object('record_type', c.record_type,
                                                                        'fields', c.fields, 'tables', c.tables)),
    'value', x.value, 'as_of', x.as_of, 'inputs', x.inputs, 'adjusts', x.adjusts_id,
    'cause', (select pg_catalog.jsonb_build_object('event', e.id, 'command', e.command,
                                                   'at', pg_catalog.to_char(e.recorded_at at time zone z.time_zone, 'YYYY-MM-DD'))
                from kernel.event e join foundation.business z on z.id = e.business_id
               where e.business_id = b and e.id = x.cause_event_id))
    from control.calculation c
   where c.business_id = b and c.code = x.calculation_code and c.version = x.version
$$;

-- `calculation.explain`: one value by its derivation, or the chain of values behind a balance (an account, a party
-- and a variant), oldest first, with its total.
create function control.explain(d jsonb) returns jsonb
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  b uuid := foundation.current_business();
  x control.derivation;
  chain jsonb := '[]'::jsonb;
  the_party uuid;
begin
  if d ? 'derivation' then
    select y.* into x from control.derivation y where y.business_id = b and y.id::text = d ->> 'derivation';
    if not found then
      perform kernel.invalid(pg_catalog.format('there is no derivation %s', d ->> 'derivation'));
    end if;
    return pg_catalog.jsonb_build_object('one', control.explained(b, x));
  end if;
  if d ->> 'account' is null or d ->> 'party' is null then
    perform kernel.invalid('explain takes a derivation, or an account and a party (and a variant)');
  end if;
  select p.id into the_party from kernel.party p
   where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(d ->> 'party');
  if the_party is null then
    perform kernel.invalid(pg_catalog.format('there is no party %s', d ->> 'party'));
  end if;
  for x in select y.* from control.derivation y
            where y.business_id = b and y.party_id = the_party
              and pg_catalog.upper(y.posting ->> 'to') = pg_catalog.upper(d ->> 'account')
              and (d ->> 'sku' is null or pg_catalog.upper(y.posting ->> 'sku') = pg_catalog.upper(d ->> 'sku'))
            order by y.created_event_id, y.id loop
    chain := chain || pg_catalog.jsonb_build_array(control.explained(b, x));
  end loop;
  return pg_catalog.jsonb_build_object('chain', chain,
    'total', (select coalesce(pg_catalog.sum((c ->> 'value')::numeric), 0)::text
                from pg_catalog.jsonb_array_elements(chain) c));
end;
$$;

grant execute on function control.recheck_values(jsonb) to ledger_app;
grant execute on function control.flag_value(jsonb) to ledger_app;
grant execute on function control.close_task(jsonb) to ledger_app;
grant execute on function control.explain(jsonb) to ledger_app;
