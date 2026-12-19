-- no-transaction
-- A test module's migration marked to run outside a transaction (M8, task 2c, crates/ledger-kernel/tests/module_seam.rs):
-- the module runner refuses it before anything runs, as it keeps every migration and its record in one transaction.
create schema mod_gamma;
