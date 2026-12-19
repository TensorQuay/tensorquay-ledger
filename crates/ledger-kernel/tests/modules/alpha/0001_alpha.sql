-- A test module's first migration (M8, task 2c, crates/ledger-kernel/tests/module_seam.rs): its schema, a table of
-- its own, and a task kind it registers for every business, as a domain module does. It reads 0060's registry, so it
-- applies only after the whole core.
create schema mod_alpha;
grant usage on schema mod_alpha to ledger_app;
create table mod_alpha.thing (
  business_id  uuid not null references foundation.business (id),
  code         text not null,
  primary key (business_id, code)
);
insert into control.task_kind (business_id, kind, owner) select b.id, 'alpha.check', 'alpha' from foundation.business b;
create function mod_alpha.ship_kinds() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  insert into control.task_kind (business_id, kind, owner) values (new.id, 'alpha.check', 'alpha') on conflict do nothing;
  return new;
end;
$$;
create trigger business_ships_alpha_kinds after insert on foundation.business
  for each row execute function mod_alpha.ship_kinds();
