-- A tax return as data (milestone M8, task 7a; design m8-shop-track.md, section 26): a country's pack says which boxes the authority's form
-- has, which codes of the tax lines stand in each, and which stand in none on purpose. The core knows no box and no country.
-- And two columns more on reporting.tax_line. Nothing is recorded here: a return is worked out each time it is asked.

create table control.tax_return (
  business_id  uuid not null references foundation.business (id),
  code         text not null check (code ~ '^[a-z][a-z0-9_-]{0,40}$'),
  -- the definition as it was given, checked by the gate: its name, currency, lines and words
  definition   jsonb not null check (jsonb_typeof(definition -> 'lines') = 'array'),
  primary key (business_id, code)
);
alter table control.tax_return enable row level security;
create policy tax_return_of_business on control.tax_return for select to ledger_app
  using (foundation.session_business_is(business_id));

-- taxreturn.define: a pack's return, or its next version. A code it names is a code of the business.
create function control.define_tax_return(d jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  code text := d ->> 'code';
  missing text;
begin
  select pg_catalog.string_agg(distinct x.named, ', ' order by x.named) into missing
    from (select pg_catalog.jsonb_array_elements_text(line -> 'codes') as named from pg_catalog.jsonb_array_elements(d -> 'lines') line
          union all
          select pg_catalog.jsonb_array_elements_text(d -> 'left_out')) x
   where not exists (select 1 from kernel.tax_code t where t.business_id = b and t.code = x.named);
  if missing is not null then
    perform kernel.invalid(pg_catalog.format('tax return %s: %s is no tax code of the business', code, missing));
  end if;
  insert into control.tax_return as x (business_id, code, definition) values (b, code, d)
  on conflict on constraint tax_return_pkey do update set definition = excluded.definition;
  return pg_catalog.jsonb_build_object('code', code);
end;
$$;
revoke all on function control.define_tax_return(jsonb) from public;

create function control.retire_tax_return(d jsonb) returns jsonb
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  delete from control.tax_return x where x.business_id = foundation.current_business() and x.code = d ->> 'code';
  select pg_catalog.jsonb_build_object('code', d ->> 'code', 'retired', true);
$$;
revoke all on function control.retire_tax_return(jsonb) from public;

-- 0098's, with whether the business was registered on the paper's day, and the row's place among the events.
create or replace view reporting.tax_line with (security_barrier) as
  with unit_codes as materialized (
    select o.business_id, o.id,
           array(select up.code from foundation.org_unit up
                  where up.business_id = o.business_id and o.path like up.path || '%'
                  order by length(up.path)) as codes
      from foundation.org_unit o)
  select d.business_id,
         d.id as document_id,
         l.line_no,
         (e.effective_at at time zone b.time_zone)::date as day,
         -- the day of the paper itself, also where the row undoes it
         (first.effective_at at time zone b.time_zone)::date as document_day,
         case when e.reverses_entry_id is null then 'no' else 'yes' end as undone,
         d.number as document,
         d.doc_type as doc_type,
         -- each kind of paper by its name: a new one has no side until somebody gives it one, and stands in no box by accident
         case when d.doc_type in ('sale', 'invoice', 'refund') then 'sale'
              when d.doc_type in ('payout', 'stock_receipt') then 'purchase' end as tax_side,
         l.tax_code,
         -- of what is bought: whether its tax is claimed
         case when d.doc_type in ('sale', 'invoice', 'refund') then null when t.claimable
                    -- as record_payout books it: who wasn't registered that day claims nothing back
                    and control.setting_on('tax.registered', (first.effective_at at time zone b.time_zone)::date) ->> 'value'
                        is distinct from 'false' then 'yes' else 'no' end as claimable,
         p.code as party,
         v.sku as item,
         i.code as item_code,
         u.codes as units,
         l.dims,
         d.currency,
         turned.sign * (l.total_minor - coalesce(l.tax_minor, 0)) as value_minor,
         turned.sign * coalesce(l.tax_minor, 0) as tax_minor,
         turned.sign * l.total_minor as gross_minor,
         d.party_id,
         v.item_id,
         l.variant_id,
         e.effective_at as at,
         -- whether the business was registered for tax on the paper's own day: 'unsaid' where nobody has said it of that day
         case control.setting_on('tax.registered', (first.effective_at at time zone b.time_zone)::date) ->> 'value'
              when 'true' then 'yes' when 'false' then 'no' else 'unsaid' end as registered,
         -- the row's place in the business's events: what was recorded after a return was filed has a later one
         ev.seq as event_seq
    from kernel.entry e
    join kernel.entry first on first.business_id = e.business_id and first.id = coalesce(e.reverses_entry_id, e.id)
    join kernel.document d on d.business_id = first.business_id and d.id = first.document_id
    join kernel.document_line l on l.business_id = d.business_id and l.document_id = d.id and l.tax_code is not null
    join foundation.business b on b.id = e.business_id
    join unit_codes u on u.business_id = e.business_id and u.id = e.org_unit_id
    cross join lateral (select case when d.doc_type = 'refund' then -1 else 1 end
                               * case when e.reverses_entry_id is null then 1 else -1 end as sign) turned
    left join kernel.event ev on ev.business_id = e.business_id and ev.id = e.event_id
    left join kernel.tax_code t on t.business_id = l.business_id and t.code = l.tax_code
    left join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
    left join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
    left join kernel.party p on p.business_id = d.business_id and p.id = d.party_id
   where e.phase = 'posted' and e.kind = 'money'
     -- the scope of the entries' own policy, once for an entry, as in journal_line
     and e.business_id::text = (select coalesce(pg_catalog.current_setting('ledger.business_id', true), ''))
     and ((select coalesce(pg_catalog.current_setting('ledger.scope', true), '')) = 'all'
          or e.org_unit_id::text = any ((select pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.units', true), ''), ','))::text[])
          or ((select coalesce(pg_catalog.current_setting('ledger.own', true), '')) = 'yes'
              and foundation.sees_own_event(e.business_id, e.event_id)));
