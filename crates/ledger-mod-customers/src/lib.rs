//! Customer consent, notes and planned contacts (M8, task 6a, section 19).
//! The gate owns the transaction and the module owns the records it adds to a party.

mod cache;
mod commands;
mod import;
mod installer;
mod reads;

use ledger_gate::module::{
    Boxed, Gate, Handler, ImportColumns, ImportKind, Module, ModuleMigrations, ReadHandler,
    packs::SectionDef,
};

/// Its migrations, numbered from 0001 on their own, applied after the whole core.
static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Its registry version: changed whenever its commands or their inputs change (`tests/registry_version.rs`).
pub const VERSION: &str = "3";

/// The customers module.
pub struct Customers;

impl Module for Customers {
    fn name(&self) -> &'static str {
        "customers"
    }

    fn version(&self) -> &'static str {
        VERSION
    }

    fn migrations(&self) -> Option<ModuleMigrations> {
        Some(ModuleMigrations {
            module: "customers",
            migrator: &MIGRATIONS,
        })
    }

    fn domain_pack(&self) -> &'static str {
        include_str!("../../../packs/domain/customers-1.0.toml")
    }

    fn commands(&self) -> Vec<Box<dyn Handler>> {
        let mut all = commands::handlers();
        all.extend(installer::commands());
        all
    }

    fn reads(&self) -> Vec<Box<dyn ReadHandler>> {
        vec![Box::new(reads::CustomerGet)]
    }

    fn held<'a>(&'a self, gate: &'a Gate) -> Boxed<'a, Vec<String>> {
        reads::held(gate)
    }

    fn sections(&self) -> Vec<SectionDef> {
        installer::sections()
    }

    fn import_kinds(&self) -> Vec<ImportKind> {
        vec![import::KIND]
    }

    fn import_columns(&self, kind: &str) -> Option<&dyn ImportColumns> {
        (kind == import::KIND.kind).then_some(self)
    }

    fn task_kinds(&self) -> Vec<&'static str> {
        vec!["contact"]
    }
}
