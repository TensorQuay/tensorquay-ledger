//! The customers module (milestone M8, task 6 (design `m8-shop-track.md`, section 19)): customers: who buys, how they are reached, and why. A module of the seam (task 2c, section 17): it uses the gate
//! and nothing of the services, and `ledgerd` alone wires it, behind the feature `mod-customers`.
//!
//! A shell in task 2c: its name, its migrations (the schema `mod_customers`), its domain pack and its version. Task 6 fills it.

use ledger_gate::module::{Module, ModuleMigrations};

/// Its migrations, numbered from 0001 on their own, applied after the whole core.
static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Its registry version: changed whenever its commands or their inputs change (`tests/registry_version.rs`).
pub const VERSION: &str = "1";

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

    fn task_kinds(&self) -> Vec<&'static str> {
        vec!["contact"]
    }
}
