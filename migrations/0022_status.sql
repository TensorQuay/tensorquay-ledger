-- M4, task 8: the schema version for status.get (design: docs/design/m4-gate-tql.md, section 9, "Task 8 in detail").
-- The service role may not read the migrations' own table; this door gives it the one number it needs.

create function foundation.schema_version() returns bigint
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(max(m.version), 0) from public._sqlx_migrations m where m.success
$$;

revoke all on function foundation.schema_version() from public;
grant execute on function foundation.schema_version() to ledger_app;
