//! The sales module (milestone M8, task 5): sales: orders, invoices and their documents. A module of the seam (task 2c, section 17): it uses the gate
//! and nothing of the services, and `ledgerd` alone wires it, behind the feature `mod-sales`.
//!
//! A shell in task 2c: its name, its migrations (the schema `mod_sales`), its domain pack and its version. Task 5 fills it.

use ledger_gate::module::{Module, ModuleMigrations};

/// Its migrations, numbered from 0001 on their own, applied after the whole core.
static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Its registry version: changed whenever its commands or their inputs change (`tests/registry_version.rs`).
pub const VERSION: &str = "1";

/// The sales module.
pub struct Sales;

impl Module for Sales {
    fn name(&self) -> &'static str {
        "sales"
    }

    fn version(&self) -> &'static str {
        VERSION
    }

    fn migrations(&self) -> Option<ModuleMigrations> {
        Some(ModuleMigrations {
            module: "sales",
            migrator: &MIGRATIONS,
        })
    }

    fn domain_pack(&self) -> &'static str {
        include_str!("../../../packs/domain/sales-1.0.toml")
    }
}
