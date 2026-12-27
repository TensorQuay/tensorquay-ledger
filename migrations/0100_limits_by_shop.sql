-- How often somebody ran some commands today, counted where a limit holds (milestone M8). A number a day is of a role, and a role
-- reaches some units: what the same person did in a shop where another role of theirs has no limit doesn't use it up.

-- Today's events of the holder, and of agents for them, of these commands, that touched one of these units, or none at all (0083's
-- kernel.event_units: its entries, its papers, the locations its goods moved at; never the transit location).
create function kernel.done_today_at(holder text, commands text[], units text[]) returns bigint
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select count(*)
    from kernel.event e
    join foundation.business z on z.id = e.business_id
    join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id
    left join foundation.actor o on o.business_id = e.business_id and o.id = e.on_behalf_of
    cross join lateral (select coalesce(pg_catalog.array_agg(u::text), '{}') as touched from kernel.event_units(e.id) u) place
   where e.business_id = foundation.current_business() and e.command = any ($2) and (a.code = $1 or o.code = $1)
     and e.recorded_at >= (pg_catalog.date_trunc('day', pg_catalog.clock_timestamp() at time zone z.time_zone) at time zone z.time_zone)
     and (place.touched = '{}' or place.touched && $3)
$$;
revoke all on function kernel.done_today_at(text, text[], text[]) from public;
grant execute on function kernel.done_today_at(text, text[], text[]) to ledger_app;
