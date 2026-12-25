-- A place's stock in a report is the place's (milestone M8, after 0084). The journal's view gave each line the unit of its
-- whole entry. Goods moved from one shop to another, or opened for two shops in one command, are one entry: it stands in the
-- shop that sent them, or in the unit above both. So the manager of one shop had a wrong stock report, -5 pairs where 5 stood on
-- the shelf, or none; and a report by unit put what arrived in the shop it came from. `balance list` was right for everybody.
--
-- A line of a place (a location, an account that belongs to a unit) is that unit's: who sees the place sees the line, also of an
-- entry they don't see, and nobody sees another place's line because the entry is theirs. Every other line (money, and the
-- boundaries, which belong to the whole business) is its entry's unit's, as before; and who sees only what they made sees
-- all of that, as before. So a report of stock has what `balance list` has, for each reader (0015's policy of a balance).
--
-- 0069's view, with the same columns: the lines a session sees are found in two halves now, money by its entry as before and
-- goods by their place.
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
         i.code as item_code
    from lines l
    join foundation.business b on b.id = l.business_id
    join unit_codes u on u.business_id = l.business_id and u.id = l.unit_id
    left join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id
    left join kernel.item i on i.business_id = v.business_id and i.id = v.item_id
    left join kernel.party p on p.business_id = l.business_id and p.id = l.party_id
    left join kernel.document d on d.business_id = l.business_id and d.id = l.document_id
    left join kernel.line_custom c on c.business_id = l.business_id and c.entry_id = l.entry_id and c.line_no = l.line_no;
