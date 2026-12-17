-- 0015: scope (milestone M3, task 5; docs/design/m3-access-structure.md, sections 5.3 and 6.1).
--
-- Row-level security on the record: the service role sees a document, its entries and lines, and a location's
-- balances only in the units of the session, or, where a role is scoped so, the records its own actor made. The
-- session is set by the gate for one transaction (business, actor, scope, units, own); the policies read only the
-- session, never `control`, so the kernel stays below the rules of who may (DEPENDENCIES.md, section 3). With no
-- session set, nothing is seen. The kernel functions run as the tables' owner and see everything: an invariant is
-- judged on the whole truth. What row-level security is for, and what not: design, section 5.3.

-- The session, read without ever failing: an unset value sees nothing.
create function foundation.session_business_is(b uuid) returns boolean
language sql stable
set search_path = pg_catalog, pg_temp
as $$ select coalesce(pg_catalog.current_setting('ledger.business_id', true), '') = b::text $$;

create function foundation.sees_unit(unit uuid) returns boolean
language sql stable
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.current_setting('ledger.scope', true), '') = 'all'
      or unit::text = any(pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.units', true), ''), ','))
$$;

-- whether the session may see what this event's actor made, because it is its own
create function foundation.sees_own_event(b uuid, event uuid) returns boolean
language sql stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.current_setting('ledger.own', true), '') = 'yes'
     and exists (select 1 from kernel.event e
                  where e.business_id = b and e.id = event
                    and e.actor_id::text = coalesce(pg_catalog.current_setting('ledger.actor_id', true), ''))
$$;

alter table kernel.document enable row level security;
alter table kernel.entry enable row level security;
alter table kernel.entry_line enable row level security;
alter table kernel.document_line enable row level security;
alter table kernel.document_status enable row level security;
alter table kernel.balance enable row level security;

create policy document_in_scope on kernel.document for select to ledger_app
  using (foundation.session_business_is(business_id)
         and (foundation.sees_unit(org_unit_id) or foundation.sees_own_event(business_id, created_event_id)));
create policy entry_in_scope on kernel.entry for select to ledger_app
  using (foundation.session_business_is(business_id)
         and (foundation.sees_unit(org_unit_id) or foundation.sees_own_event(business_id, event_id)));
create policy entry_line_in_scope on kernel.entry_line for select to ledger_app
  using (foundation.session_business_is(business_id)
         and exists (select 1 from kernel.entry e where e.business_id = entry_line.business_id and e.id = entry_line.entry_id));
create policy document_line_in_scope on kernel.document_line for select to ledger_app
  using (foundation.session_business_is(business_id)
         and exists (select 1 from kernel.document d where d.business_id = document_line.business_id and d.id = document_line.document_id));
create policy document_status_in_scope on kernel.document_status for select to ledger_app
  using (foundation.session_business_is(business_id)
         and exists (select 1 from kernel.document d where d.business_id = document_status.business_id and d.id = document_status.document_id));
-- a location's balance follows its unit; money and boundary accounts belong to the whole business
create policy balance_in_scope on kernel.balance for select to ledger_app
  using (foundation.session_business_is(business_id)
         and exists (select 1 from kernel.account a
                      where a.business_id = balance.business_id and a.id = balance.account_id
                        and (a.org_unit_id is null or foundation.sees_unit(a.org_unit_id))));

-- The units this transaction's command wrote to: the documents of its entries and of its status moves. The gate asks
-- before the commit whether the actor's grants reach them (section 6.1, step 7). Run as the owner: it must see what
-- was written even where the session may not.
create function kernel.units_written() returns text[]
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.array_agg(distinct x.unit::text), '{}') from (
    select e.org_unit_id as unit from kernel.entry e
     where e.business_id = foundation.current_business() and e.event_id = kernel.current_event_id()
    union all
    select d.org_unit_id from kernel.document_status s
      join kernel.document d on d.business_id = s.business_id and d.id = s.document_id
     where s.business_id = foundation.current_business() and s.event_id = kernel.current_event_id()
  ) x
$$;

grant execute on function kernel.units_written() to ledger_app;

-- the policies run as the service role, so it runs the three readers of the session (they read the session only)
grant execute on function foundation.session_business_is(uuid) to ledger_app;
grant execute on function foundation.sees_unit(uuid) to ledger_app;
grant execute on function foundation.sees_own_event(uuid, uuid) to ledger_app;
