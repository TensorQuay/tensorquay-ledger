//! The sales module (milestone M8, task 5; design `m8-shop-track.md`, sections 5 and 21): sales, their documents and
//! their payments. A module of the seam (task 2c, section 17): it uses the gate and nothing of the services, and
//! `ledgerd` alone wires it, behind the feature `mod-sales`.
//!
//! Task 5a: `sale.record`, a sale paid at once. The command is one call of the module's function in `mod_sales` (its
//! migrations), in the command's transaction; the arithmetic, the accounts (the settings) and every kernel table are
//! `kernel.record_sale`'s (core migration 0064). The module passes what was asked, amounts as written.

use ledger_api::{CommandInfo, InputKind, InputSpec};
use ledger_gate::module::{
    Boxed, Done, Handler, Module, ModuleMigrations, ReadSet, Step, database, kernel_call,
};
use serde_json::Value;

/// Its migrations, numbered from 0001 on their own, applied after the whole core.
static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Its registry version: changed whenever its commands or their inputs change (`tests/registry_version.rs`).
pub const VERSION: &str = "2";

/// The group a permission names: selling, at one's own shop.
pub const GROUP: &str = "sales";

/// The sales module.
pub struct Sales;

impl Module for Sales {
    fn name(&self) -> &'static str {
        "sales"
    }

    fn version(&self) -> &'static str {
        VERSION
    }

    fn commands(&self) -> Vec<Box<dyn Handler>> {
        vec![Box::new(Record)]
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

/// `sale.record`.
pub struct Record;

impl Handler for Record {
    fn info(&self) -> CommandInfo {
        info_record()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    /// The location's balances of the variants sold. The customers' boundary is a setting, read in the transaction,
    /// and takes any quantity: what it holds never changes a sale.
    fn reads(&self, inputs: &Value) -> ReadSet {
        let mut set = ReadSet::default();
        let skus: Vec<&str> = inputs["lines"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|line| line["sku"].as_str())
            .collect();
        if let Some(location) = inputs["location"].as_str() {
            for sku in &skus {
                set.balance(location, Some(sku), None, None);
            }
        }
        set
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let result =
                kernel_call(step.tx, "select mod_sales.record($1)", inputs.clone()).await?;
            Ok(Done::of(result))
        })
    }

    /// The location's unit, not the actor's.
    fn landing<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(async move {
            let units: Vec<String> = sqlx::query_scalar("select unnest(mod_sales.landing($1))")
                .bind(inputs)
                .fetch_all(&mut **step.tx)
                .await
                .map_err(database)?;
            Ok(units)
        })
    }
}

fn code(name: &str, required: bool, summary: &str) -> InputSpec {
    InputSpec::new(name, InputKind::Code, required, summary)
}

fn decimal(name: &str, required: bool, summary: &str) -> InputSpec {
    InputSpec::new(name, InputKind::Decimal, required, summary)
}

fn info_record() -> CommandInfo {
    CommandInfo {
        name: "sale.record".into(),
        summary: "Record a sale paid at once: its lines leave the location, its payments, sales and tax are written"
            .into(),
        inputs: vec![
            code("location", true, "Where the goods leave from"),
            InputSpec::new(
                "lines",
                InputKind::Records,
                true,
                "What was sold: each SKU, its quantity, its price with tax, its tax code and a discount",
            )
            .fields(vec![
                code("sku", true, "The variant"),
                decimal("quantity", true, "How many, above zero"),
                decimal("unit_price", true, "The price of one, tax included, in whole cents"),
                code("tax_code", true, "The tax code of the line, one of the business's for sales"),
                decimal("discount", false, "An amount off the line, in whole cents"),
            ]),
            decimal(
                "order_discount",
                false,
                "An amount off the whole order, spread over the lines by value",
            ),
            InputSpec::new(
                "payments",
                InputKind::Records,
                true,
                "How it was paid: each method and its amount; together the sale's total",
            )
            .fields(vec![
                code("method", true, "A way to pay of the business: cash, card, ..."),
                decimal("amount", true, "How much, in whole cents"),
            ]),
            code("party", false, "The customer; none for a walk-in sale"),
            InputSpec::new(
                "source",
                InputKind::Text,
                false,
                "The system an order came from, with its outside_ref",
            ),
            InputSpec::new(
                "outside_ref",
                InputKind::Text,
                false,
                "The order's reference there, recorded once",
            ),
        ],
    }
}
