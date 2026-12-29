-- What there was before a period, from the balances (milestone M8). "Stock on hand" read every line since the shop's first day, and after a
-- year of 500 sales a day it ran into the time limit. A balance is the sum of its lines, so what stood on the evening before a day is the
-- balance less every line from that day on: for today, only what is dated ahead.

-- Whether a day is nearer to the last entry than to the first: then the way back from the balances is the shorter one, else the way from the
-- beginning. What is dated ahead doesn't count: one entry of the year 2099 would make every day an old one.
create function kernel.nearer_now(day date) returns boolean
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(least(pg_catalog.now(), (select pg_catalog.max(e.effective_at) from kernel.entry e where e.business_id = b.id)) - $1::timestamptz
                  <= $1::timestamptz - (select pg_catalog.min(e.effective_at) from kernel.entry e where e.business_id = b.id), true)
    from (select foundation.current_business() as id) b
$$;
revoke all on function kernel.nearer_now(date) from public;
grant execute on function kernel.nearer_now(date) to ledger_app;

-- What stood when the day `first` began, as rows of reporting.journal_line on the day '-infinity', for a question that asks what was there before:
-- summed up for each account, article, party and currency, from the balances and the lines since, or from the lines before, whichever is shorter.
-- It has no column a balance can't tell: no document, no dimension, no field of a line. `kinds`: the kinds of account asked for, all when null.
-- `by_unit`: the question names units.
-- **The reader sees what the view shows them, and no more:** an account is summed up only where they see every line of it; the others' lines are
-- read one by one, through the view.
create function reporting.journal_line_standing(first date, kinds text[], by_unit boolean)
returns table (business_id uuid, day date, account text, account_kind text, item text, party text, units text[], currency text,
               amount_minor bigint, quantity numeric, party_id uuid, item_id uuid, variant_id uuid, item_code text, at timestamptz)
language plpgsql
stable
security definer
set search_path = pg_catalog, pg_temp
-- planned for the day asked, each time: a plan for any day would read the shop's whole past for tomorrow
set plan_cache_mode = force_custom_plan
as $$
#variable_conflict use_column
declare
  b uuid := foundation.current_business();
  zone text := (select f.time_zone from foundation.business f where f.id = b);
  seen text[] := pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.units', true), ''), ',');
  own boolean := coalesce(pg_catalog.current_setting('ledger.own', true), '') = 'yes';
  whole boolean := coalesce(pg_catalog.current_setting('ledger.scope', true), '') = 'all';
  -- the reader sees every line of these: of a place by its unit, of any other account by the units of all its entries
  held uuid[] := array(select a.id from kernel.account a
                        where a.business_id = b and (kinds is null or a.kind = any (kinds))
                          and case when a.org_unit_id is not null then whole or a.org_unit_id::text = any (seen) else whole and not by_unit end);
  back boolean := kernel.nearer_now(first);
begin
  return query
    with moved as (
      select k.account_id, k.variant_id, k.currency, k.party_id, k.quantity_posted as q, k.amount_posted_minor::numeric as m
        from kernel.balance k where back and k.business_id = b and k.account_id = any (held)
      union all
      -- less what came after
      select l.account_id, l.variant_id, l.currency, l.party_id, -pg_catalog.sum(l.quantity), -pg_catalog.sum(l.amount_minor)
        from kernel.entry e join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
       where back and e.business_id = b and e.phase = 'posted' and l.account_id = any (held)
         and e.effective_at >= (first - 2)::timestamptz and (e.effective_at at time zone zone)::date >= first
       group by 1, 2, 3, 4
      union all
      select l.account_id, l.variant_id, l.currency, l.party_id, pg_catalog.sum(l.quantity), pg_catalog.sum(l.amount_minor)
        from kernel.entry e join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id
       where not back and e.business_id = b and e.phase = 'posted' and l.account_id = any (held)
         and e.effective_at < (first + 3)::timestamptz and (e.effective_at at time zone zone)::date < first
       group by 1, 2, 3, 4
    ), stood as (
      select m.account_id, m.variant_id, m.currency, m.party_id, pg_catalog.sum(m.q) as q, pg_catalog.sum(m.m) as m
        from moved m group by 1, 2, 3, 4 having pg_catalog.sum(m.q) <> 0 or pg_catalog.sum(m.m) <> 0
    )
    select b, '-infinity'::date, a.code, a.kind, v.sku, p.code,
           (select pg_catalog.array_agg(up.code order by pg_catalog.length(up.path)) from foundation.org_unit o
              join foundation.org_unit up on up.business_id = o.business_id and o.path like up.path || '%'
             where o.business_id = b and o.id = a.org_unit_id),
           s.currency, case when s.currency is not null then s.m::bigint end, case when s.variant_id is not null then s.q end,
           s.party_id, v.item_id, s.variant_id, i.code, '-infinity'::timestamptz
      from stood s
      join kernel.account a on a.business_id = b and a.id = s.account_id
      left join kernel.item_variant v on v.business_id = b and v.id = s.variant_id
      left join kernel.item i on i.business_id = b and i.id = v.item_id
      left join kernel.party p on p.business_id = b and p.id = s.party_id;
  -- the accounts of which the reader sees a part. A place of another shop has none for who doesn't see their own events there
  if exists (select 1 from kernel.account a where a.business_id = b and (kinds is null or a.kind = any (kinds)) and not a.id = any (held)
                and (a.org_unit_id is null or own)) then
    return query
      select l.business_id, '-infinity'::date, l.account, l.account_kind, l.item, l.party, l.units, l.currency, l.amount_minor, l.quantity,
             l.party_id, l.item_id, l.variant_id, l.item_code, '-infinity'::timestamptz
        from reporting.journal_line l
       where l.day < first and l.at < (first + 3)::timestamptz
         and l.account = any (array(select a.code from kernel.account a where a.business_id = b and (kinds is null or a.kind = any (kinds))
                                                                          and not a.id = any (held)));
  end if;
end;
$$;
revoke all on function reporting.journal_line_standing(date, text[], boolean) from public;
grant execute on function reporting.journal_line_standing(date, text[], boolean) to ledger_app;

-- What the last nightly comparison of balances and lines leaves open, for a figure made from balances: nothing (null) when it ended and found
-- no difference, or when the shop is too young to have had one; else the day it began on, and what it `found`, or that it didn't end.
create function control.balances_in_doubt() returns jsonb
language sql
volatile
security definer
set search_path = pg_catalog, pg_temp
as $$
  select case when r.status = 'done' and coalesce((r.outcome ->> 'count')::bigint, 0) = 0 then null
              else pg_catalog.jsonb_build_object('day', (r.started_at at time zone z.time_zone)::date::text,
                                                 'found', case when r.status = 'done' then (r.outcome ->> 'count')::bigint end) end
    from foundation.business z
   cross join lateral (select x.* from control.job_run x
                        where x.business_id = z.id and x.kind = 'reconcile'
                          -- one that runs now has said nothing yet; one that began and that nobody runs was cut off
                          and not (x.status = 'running' and control.job_is_held(z.id, 'reconcile'))
                        order by x.started_at desc limit 1) r
   where z.id = foundation.current_business()
$$;
revoke all on function control.balances_in_doubt() from public;
grant execute on function control.balances_in_doubt() to ledger_app;
