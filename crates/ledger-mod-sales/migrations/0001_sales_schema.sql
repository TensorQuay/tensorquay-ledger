-- The sales module's first migration (milestone M8, task 2c; design `m8-shop-track.md`, section 17.2.5): its schema.
-- Applied after the whole core, recorded in _ledger_module_migrations. The service reads what the module's tables will
-- hold; it writes them only through the module's functions, as the kernel's own.
create schema mod_sales;
grant usage on schema mod_sales to ledger_app;
alter default privileges in schema mod_sales grant select on tables to ledger_app;

