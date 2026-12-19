//! The stock module (milestone M8, task 4 (design `m8-shop-track.md`, section 18)): stock: locations, counts, transfers and reorder points. A module of the seam (task 2c, section 17): it uses the gate
//! and nothing of the services, and `ledgerd` alone wires it, behind the feature `mod-stock`.
//!
//! A shell in task 2c: its name, its migrations (the schema `mod_stock`), its domain pack and its version. Task 4 fills it.

use ledger_gate::module::{Module, ModuleMigrations};

/// Its migrations, numbered from 0001 on their own, applied after the whole core.
static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Its registry version: changed whenever its commands or their inputs change (`tests/registry_version.rs`).
pub const VERSION: &str = "1";

/// The stock module.
pub struct Stock;

impl Module for Stock {
    fn name(&self) -> &'static str {
        "stock"
    }

    fn version(&self) -> &'static str {
        VERSION
    }

    fn migrations(&self) -> Option<ModuleMigrations> {
        Some(ModuleMigrations {
            module: "stock",
            migrator: &MIGRATIONS,
        })
    }

    fn domain_pack(&self) -> &'static str {
        include_str!("../../../packs/domain/stock-1.0.toml")
    }

    fn task_kinds(&self) -> Vec<&'static str> {
        vec!["reorder"]
    }
}
