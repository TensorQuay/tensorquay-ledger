-- A report of one day costs what that day's entries cost (milestone M8; found by a busy shop's 130 days, `ledger-sim run-world`).
--
-- A row's day is its moment in the business's time zone, worked out for each row: no index has it, so a question for one day read
-- every entry since the beginning. Five seconds at 70,000 sales, and at twice that the ten a statement may take. The views give
-- the moment itself now, `at`, and the question sets a bound on it beside the days it asks for, two days wider at each end: more
-- than any two time zones lie apart, so the days still decide, and the bound only spares the reading.
--
-- **The bound must be a comparison of two `timestamptz`.** The views are security barriers: a condition goes below one only if
-- its operator is known to leak nothing. `timestamptz >= timestamptz` is, `timestamptz >= date` is not, and reads everything.

--
-- **`at` is a promise:** the moment a row's `day` is worked out from. The question looks for a column of that name and kind in the
-- view itself, each time; a view that means something else by it would lose rows without a word.

create index entry_effective_key on kernel.entry (business_id, effective_at);
create index document_effective_key on kernel.document (business_id, effective_at);

-- 0085's, with `at`.
create or replace view reporting.journal_line with (security_barrier) as
  -- each unit with the codes from the root down to it: worked out once for a question, not for every line
  with unit_codes as materialized (
    select o.business_id, o.id,
           array(select up.code from foundation.org_unit up
                  where up.business_id = o.business_id and o.path like up.path || '%'
                  order by length(up.path)) as codes
      from foundation.org_unit o),
  -- the lines a session sees, in two halves, each found by what decides it: one question over both reads every entry of the
  -- business to find a small shop's goods
  lines as not materialized (
      -- money and the boundaries, by their entry
      select l.business_id, l.entry_id, l.line_no, l.party_id, l.variant_id, l.currency, l.amount_minor, l.quantity, l.dims,
             e.effective_at, e.document_id, a.code, a.kind, l.org_unit_id as unit_id
        from kernel.entry e
        join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
        join kernel.account a on a.business_id = l.business_id and a.id = l.account_id and a.org_unit_id is null
       where e.phase = 'posted'
         and e.business_id::text = (select coalesce(pg_catalog.current_setting('ledger.business_id', true), ''))
         and ((select coalesce(pg_catalog.current_setting('ledger.scope', true), '')) = 'all'
              or e.org_unit_id::text = any ((select pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.units', true), ''), ','))::text[])
              or ((select coalesce(pg_catalog.current_setting('ledger.own', true), '')) = 'yes'
                  and foundation.sees_own_event(e.business_id, e.event_id)))
      union all
      -- goods, by their place
      select g.business_id, g.entry_id, g.line_no, g.party_id, g.variant_id, g.currency, g.amount_minor, g.quantity, g.dims,
             m.effective_at, m.document_id, p.code, p.kind, p.org_unit_id
        from kernel.account p
        join kernel.entry_line g on g.business_id = p.business_id and g.account_id = p.id
        join kernel.entry m on m.business_id = g.business_id and m.id = g.entry_id
       where p.org_unit_id is not null
         and m.phase = 'posted'
         and p.business_id::text = (select coalesce(pg_catalog.current_setting('ledger.business_id', true), ''))
         and ((select coalesce(pg_catalog.current_setting('ledger.scope', true), '')) = 'all'
              or p.org_unit_id::text = any ((select pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.units', true), ''), ','))::text[])
              or ((select coalesce(pg_catalog.current_setting('ledger.own', true), '')) = 'yes'
                  and foundation.sees_own_event(m.business_id, m.event_id))))
  select l.business_id,
         l.entry_id,
         l.line_no,
         (l.effective_at at time zone b.time_zone)::date as day,
         l.code as account,
         l.kind as account_kind,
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
         v.item_id,
         -- the line's own fields by slot, only those of the classes the session holds (task 5e)
         kernel.custom_seen(l.business_id, 'line', coalesce(c.custom, '{}'::jsonb)) as line_fields,
         -- the line's variant, whose fields are joined on it, and the code of its item (task 8b-3, M8)
         l.variant_id,
         i.code as item_code,
         -- when it takes effect, for the bound a question sets beside its days (above)
         l.effective_at as at
    from lines l
    join foundation.business b on b.id = l.business_id
    join unit_codes u on u.business_id = l.business_id and u.id = l.unit_id
    left join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
    left join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
    left join kernel.party p on p.business_id = l.business_id and p.id = l.party_id
    left join kernel.document d on d.business_id = l.business_id and d.id = l.document_id
    left join kernel.line_custom c on c.business_id = l.business_id and c.entry_id = l.entry_id and c.line_no = l.line_no;
