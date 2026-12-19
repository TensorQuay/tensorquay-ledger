-- The customers module's first migration (milestone M8, task 2c; design `m8-shop-track.md`, section 17.2.5): its schema.
-- Applied after the whole core, recorded in _ledger_module_migrations. The service reads what the module's tables will
-- hold; it writes them only through the module's functions, as the kernel's own.
create schema mod_customers;
grant usage on schema mod_customers to ledger_app;
alter default privileges in schema mod_customers grant select on tables to ledger_app;

-- The kinds of task it opens (section 17.2.3), for every business, and for a business made later as 0004 ships the
-- party roles.
insert into control.task_kind (business_id, kind, owner)
  select b.id, 'contact', 'customers' from foundation.business b;

create function mod_customers.ship_kinds() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into control.task_kind (business_id, kind, owner) values (new.id, 'contact', 'customers') on conflict do nothing;
  return new;
end;
$$;

create trigger business_ships_customers_kinds after insert on foundation.business
  for each row execute function mod_customers.ship_kinds();

