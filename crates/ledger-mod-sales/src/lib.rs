//! The sales module (milestone M8, task 5; design `m8-shop-track.md`, sections 5 and 21): sales, their documents and
//! their payments. A module of the seam (task 2c, section 17): it uses the gate and nothing of the services, and
//! `ledgerd` alone wires it, behind the feature `mod-sales`.
//!
//! Task 5a: `sale.record`, a sale paid at once. The command is one call of the module's function in `mod_sales` (its
//! migrations), in the command's transaction; the arithmetic, the accounts (the settings) and every kernel table are
//! `kernel.record_sale`'s (core migration 0064). The module passes what was asked, amounts as written.
//!
//! Task 5b (section 22): `invoice.issue`, `payment.record`, `payment.reverse`, `invoice.void`, `quote.create` and
//! `quote.accept`, each one call of its function in `mod_sales` (migration 0003), over the kernel's functions of core
//! migration 0065. The module keeps an invoice's due day and a quote's last day.
//!
//! Task 5c (section 23): `refund.record`, `exchange.record` and `refund.reverse`, each one call of its function in
//! `mod_sales` (migration 0004), over the kernel's functions of core migration 0066; `sale.record` takes an
//! `effective_at` (a back-dated sale, held for staff by the pack's rule `sale-back-dated`).
//!
//! Task 8b-4 (section 25.2.2): `exchange.record` checks the window and the same item (migration 0006), dated settings
//! read on the exchange's day before the kernel is called, so a refusal writes nothing and takes no number.

mod cells;
mod orders;
mod payouts;
mod products;
mod refunds;

use ledger_api::{CommandInfo, ErrorBody, InputKind, InputSpec};
use ledger_gate::module::cells::money;
use ledger_gate::module::{
    Boxed, COST, Classed, Dates, Done, Fact, Handler, ImportColumns, ImportKind, Module,
    ModuleMigrations, Moves, Printed, ReadSet, Step, database, kernel_call,
};
use serde_json::{Value, json};

/// Its migrations, numbered from 0001 on their own, applied after the whole core.
static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Its registry version: changed whenever its commands or their inputs change (`tests/registry_version.rs`).
pub const VERSION: &str = "10";

/// The group a permission names: selling, at one's own shop.
pub const GROUP: &str = "sales";

/// The group of a platform's payouts: the money of every shop, granted to managers.
pub const PAYOUTS: &str = "payouts";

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
        vec![
            Box::new(Record),
            Box::new(Call {
                info: info_invoice_issue,
                sql: "select mod_sales.issue($1)",
                moves: Moves::Document,
                sold_at_location: true,
                group: GROUP,
            }),
            Box::new(Call {
                info: info_payment_record,
                sql: "select mod_sales.pay($1)",
                moves: Moves::Document,
                sold_at_location: false,
                group: GROUP,
            }),
            Box::new(Call {
                info: info_payment_reverse,
                sql: "select mod_sales.unpay($1)",
                moves: Moves::Written,
                sold_at_location: false,
                group: GROUP,
            }),
            Box::new(Call {
                info: info_invoice_void,
                sql: "select mod_sales.void($1)",
                moves: Moves::Written,
                sold_at_location: false,
                group: GROUP,
            }),
            Box::new(Call {
                info: info_quote_create,
                sql: "select mod_sales.quote($1)",
                moves: Moves::Document,
                sold_at_location: false,
                group: GROUP,
            }),
            Box::new(Call {
                info: info_quote_accept,
                sql: "select mod_sales.accept($1)",
                moves: Moves::Document,
                sold_at_location: true,
                group: GROUP,
            }),
            Box::new(Call {
                info: info_refund_record,
                sql: "select mod_sales.refund($1)",
                moves: Moves::Document,
                sold_at_location: false,
                group: GROUP,
            }),
            Box::new(Call {
                info: info_exchange_record,
                sql: "select mod_sales.exchange($1)",
                moves: Moves::Document,
                sold_at_location: true,
                group: GROUP,
            }),
            Box::new(Call {
                info: info_refund_reverse,
                sql: "select mod_sales.unrefund($1)",
                moves: Moves::Written,
                sold_at_location: false,
                group: GROUP,
            }),
            Box::new(Call {
                info: info_payout_record,
                sql: "select mod_sales.payout($1)",
                moves: Moves::Answer("gross_minor"),
                sold_at_location: false,
                group: PAYOUTS,
            }),
        ]
    }

    fn migrations(&self) -> Option<ModuleMigrations> {
        Some(ModuleMigrations {
            module: "sales",
            migrator: &MIGRATIONS,
        })
    }

    fn import_kinds(&self) -> Vec<ImportKind> {
        vec![orders::KIND, payouts::KIND, refunds::KIND, products::KIND]
    }

    fn import_columns(&self, kind: &str) -> Option<&dyn ImportColumns> {
        match kind {
            "orders" => Some(&orders::Orders),
            "payout_transactions" => Some(&payouts::Payouts),
            "refunds" => Some(&refunds::Refunds),
            "products" => Some(&products::Products),
            _ => None,
        }
    }

    fn printed(&self) -> Option<Printed> {
        Some(Printed {
            fields: &[("sales.due_on", "Due")],
            amounts: &[("sales.paid", "Paid")],
            sql: "select mod_sales.printed($1)",
        })
    }

    fn domain_pack(&self) -> &'static str {
        include_str!("../../../packs/domain/sales-1.5.toml")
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

    fn dates(&self) -> Option<Dates> {
        Some(Dates::Entry)
    }

    fn papers(&self) -> &'static [&'static str] {
        &["document"]
    }

    /// The sale's total, with its tax.
    fn moves(&self) -> Moves {
        Moves::Document
    }

    fn classed(&self) -> Vec<Classed> {
        costs("sale.record")
    }

    fn facts(&self) -> Vec<Fact> {
        facts("sale.record")
    }

    fn known<'a>(
        &'a self,
        step: Step<'a>,
        _inputs: &'a Value,
        result: &'a Value,
    ) -> Boxed<'a, Value> {
        Box::pin(known(step, "sale.record", result))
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
            sold(step, result).await
        })
    }

    /// The location's unit, not the actor's.
    fn landing<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(at_location(step, inputs))
    }

    fn lands_first<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(at_location(step, inputs))
    }
}

/// What the paper has given back in all, credited or paid.
const GIVEN_BACK: Fact = Fact {
    name: "given_back",
    is: "What this sale or invoice has given back in all, with this one: credited or paid, its exchanges too",
    says: "this paper has given back {} in all",
    warns: None,
    class: None,
};

/// Money given back by a way it did not come by.
const OTHER_WAY: Fact = Fact {
    name: "other_way",
    is: "How much of what this sale or invoice gave back went by another way than it was paid",
    says: "{} goes back by another way than it was paid",
    warns: Some((
        "{} goes back by another way than it was paid",
        "money goes back by another way than it was paid",
    )),
    class: None,
};

/// Money or credit given for goods the customer keeps, or that were thrown away.
const GOODS_NOT_BACK: Fact = Fact {
    name: "goods_not_back",
    is: "What this sale or invoice has given back in all for goods that did not return to the shelf",
    says: "{} was given back in all for goods that did not return to the shelf",
    warns: None,
    class: None,
};

/// Goods sold for less than they cost.
const UNDER_COST: Fact = Fact {
    name: "under_cost",
    is: "How much less than their cost the lines that lose were sold for, tax left out",
    says: "sold for {} less than it cost",
    warns: Some((
        "sold for {} less than it cost",
        "sold for less than it cost",
    )),
    class: Some(COST),
};

/// Less tax than the tax codes give: what a platform states its customer was told, what a person types at the counter nobody was.
const TAX_SHORT: Fact = Fact {
    name: "tax_short",
    is: "How much less tax was stated for an order than its tax codes give, where it is more than a cent",
    says: "{} less tax is stated than its tax codes give",
    warns: Some((
        "{} less tax is stated than its tax codes give",
        "less tax is stated than its tax codes give",
    )),
    class: None,
};

/// What a command knows once it has run (`mod_sales.known`, migration 0008).
fn facts(command: &str) -> Vec<Fact> {
    match command {
        "refund.record" => vec![GIVEN_BACK, OTHER_WAY, GOODS_NOT_BACK],
        "exchange.record" => vec![GIVEN_BACK, OTHER_WAY, UNDER_COST],
        "invoice.void" => vec![GIVEN_BACK],
        "sale.record" => vec![UNDER_COST, TAX_SHORT],
        "invoice.issue" | "quote.accept" => vec![UNDER_COST],
        _ => Vec::new(),
    }
}

async fn known(step: Step<'_>, command: &str, result: &Value) -> Result<Value, ErrorBody> {
    let mut known: Value = sqlx::query_scalar("select mod_sales.known($1, $2)")
        .bind(command)
        .bind(result)
        .fetch_one(&mut **step.tx)
        .await
        .map_err(database)?;
    if command == "sale.record" {
        // a cent is the platform's rounding
        let short = result["tax_differs_minor"].as_i64().map_or(0, |by| -by);
        known["tax_short"] = json!(money(if short > 1 { short } else { 0 }));
    }
    Ok(known)
}

/// What a command's answer tells of what the goods cost: of each line sold or given back, and their value in stock.
fn costs(command: &str) -> Vec<Classed> {
    let paths: &[&'static str] = match command {
        "sale.record" | "invoice.issue" | "quote.accept" | "refund.record" => &["lines.cost_minor"],
        "exchange.record" => &["lines.cost_minor", "returns.cost_minor"],
        _ => &[],
    };
    paths
        .iter()
        .map(|path| Classed { class: COST, path })
        .collect()
}

/// A sale's answer, with a warning for each variant that never had a cost: it is recorded all the same, as no sale stops at
/// the counter, and its cost of goods is 0 (M8).
async fn sold(step: Step<'_>, result: Value) -> Result<Done, ErrorBody> {
    let skus: Vec<&str> = result["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|line| line["sku"].as_str())
        .collect();
    let without: Vec<String> = sqlx::query_scalar("select unnest(kernel.never_costed($1))")
        .bind(&skus)
        .fetch_all(&mut **step.tx)
        .await
        .map_err(database)?;
    let warnings = without
        .iter()
        .map(|sku| {
            json!({"warning": "stock.no-cost-yet", "sku": sku,
                   "message": format!("{sku} has no cost yet, so this sale books none and the profit says too much: give it one \
                                       with tql stock open")})
        })
        .collect();
    let mut done = Done::of(result);
    done.warnings = warnings;
    Ok(done)
}

/// The unit of the location the inputs name, and nothing of a document they name.
async fn at_location(step: Step<'_>, inputs: &Value) -> Result<Vec<String>, ErrorBody> {
    sqlx::query_scalar("select unnest(mod_sales.landing($1))")
        .bind(inputs)
        .fetch_all(&mut **step.tx)
        .await
        .map_err(database)
}

/// The location's balances of the variants a command sells (a sale's reads, 21.2.1).
fn sold_reads(inputs: &Value) -> ReadSet {
    let mut set = ReadSet::default();
    if let Some(location) = inputs["location"].as_str() {
        for line in inputs["lines"].as_array().into_iter().flatten() {
            if let Some(sku) = line["sku"].as_str() {
                set.balance(location, Some(sku), None, None);
            }
        }
    }
    set
}

/// A command of invoices, payments, quotes, refunds or payouts: one call of its module function, in its group, landing
/// where `mod_sales.lands` says (its location's unit, the unit of the document it acts on, or the root for a payout).
pub struct Call {
    info: fn() -> CommandInfo,
    sql: &'static str,
    moves: Moves,
    sold_at_location: bool,
    group: &'static str,
}

impl Handler for Call {
    fn info(&self) -> CommandInfo {
        (self.info)()
    }

    fn group(&self) -> &'static str {
        self.group
    }

    /// A line given back is goods, by their SKU, or a charge, by its number: neither is required by itself, and the example shows
    /// the goods.
    fn shown_too(&self) -> &'static [&'static str] {
        match (self.info)().name.as_str() {
            "refund.record" => &["lines.sku", "lines.quantity"],
            _ => &[],
        }
    }

    fn papers(&self) -> &'static [&'static str] {
        match (self.info)().name.as_str() {
            "invoice.issue" | "quote.accept" | "refund.record" => &["document"],
            "exchange.record" => &["refund", "sale"],
            _ => &[],
        }
    }

    /// The two that take a day: given back, or exchanged, on it.
    fn dates(&self) -> Option<Dates> {
        matches!(
            (self.info)().name.as_str(),
            "refund.record" | "exchange.record"
        )
        .then_some(Dates::Entry)
    }

    fn moves(&self) -> Moves {
        self.moves
    }

    fn classed(&self) -> Vec<Classed> {
        costs(&(self.info)().name)
    }

    fn facts(&self) -> Vec<Fact> {
        facts(&(self.info)().name)
    }

    fn known<'a>(
        &'a self,
        step: Step<'a>,
        _inputs: &'a Value,
        result: &'a Value,
    ) -> Boxed<'a, Value> {
        Box::pin(async move { known(step, &(self.info)().name, result).await })
    }

    /// An invoice's reads are a sale's (the location's balances of what it sells); a quote's acceptance names its
    /// lines only through the quote, and the others move money only.
    fn reads(&self, inputs: &Value) -> ReadSet {
        if self.sold_at_location {
            sold_reads(inputs)
        } else {
            ReadSet::default()
        }
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let result = kernel_call(step.tx, self.sql, inputs.clone()).await?;
            if self.sold_at_location {
                return sold(step, result).await;
            }
            Ok(Done::of(result))
        })
    }

    fn landing<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(async move {
            let units: Vec<String> = sqlx::query_scalar("select unnest(mod_sales.lands($1, $2))")
                .bind((self.info)().name)
                .bind(inputs)
                .fetch_all(&mut **step.tx)
                .await
                .map_err(database)?;
            Ok(units)
        })
    }

    /// The location only, never the sale, the invoice or the quote named (`mod_sales.lands` gives its unit too): asked
    /// first, another shop's would be told from one that does not exist, which its lookup answers alike.
    fn lands_first<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(at_location(step, inputs))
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
                code("tax_code", false, "The tax code of the line, one of the business's for sales; left out while it isn't registered for tax"),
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
            InputSpec::new("order_name", InputKind::Text, false, "The name people call the order by there, such as #1042"),
            again("The sale of that order that was reversed, to record it once more"),
            decimal("shipping", false, "What the customer paid for shipping, its tax included"),
            code("shipping_tax_code", false, "The tax code of the shipping"),
            decimal("tax_stated", false, "The tax the platform states for the whole order: it is booked, and a difference of more than a cent asks a person"),
            effective_at("When it was sold, if not now: never in the future (staff's back-dated sale waits for approval)"),
        ],
    }
}

/// The document undone whose outside reference is taken once more.
fn again(summary: &str) -> InputSpec {
    InputSpec::new("again", InputKind::Text, false, summary)
}

fn effective_at(summary: &str) -> InputSpec {
    InputSpec::new("effective_at", InputKind::Time, false, summary)
}

/// The sale or invoice a refund or an exchange gives back.
fn of_input() -> InputSpec {
    InputSpec::new(
        "of",
        InputKind::Text,
        true,
        "The sale or invoice given back, by its number or by the key of the command that made it",
    )
}

/// One way to pay and its amount.
fn payment_fields(amount: &str) -> Vec<InputSpec> {
    vec![
        code(
            "method",
            true,
            "A way to pay of the business: cash, card, ...",
        ),
        decimal("amount", true, amount),
    ]
}

fn info_payout_record() -> CommandInfo {
    CommandInfo {
        name: "payout.record".into(),
        summary: "Record what a platform paid out: its clearing account cleared by the gross, the net to the bank, its fee and the fee's GST booked; each row kept and its order looked up"
            .into(),
        inputs: vec![
            InputSpec::new(
                "reference",
                InputKind::Text,
                true,
                "The platform's payout id: taken once (per source)",
            ),
            InputSpec::new(
                "paid_on",
                InputKind::Date,
                true,
                "The day it was paid: never in the future",
            ),
            InputSpec::new(
                "transactions",
                InputKind::Records,
                true,
                "The platform's rows: each charge, refund or adjustment, its order, amount, fee and net",
            )
            .fields(vec![
                InputSpec::new("kind", InputKind::Choice, true, "What the row is")
                    .choices(&["charge", "refund", "adjustment"]),
                InputSpec::new(
                    "order",
                    InputKind::Text,
                    false,
                    "The order it names: the platform's order id or a sale's or invoice's number",
                ),
                decimal("amount", true, "Its amount, signed (a refund below zero), in whole cents"),
                decimal("fee", true, "The platform's fee on it, in whole cents"),
                decimal("net", false, "Its net, as a check: its amount less its fee"),
                InputSpec::new("platform_type", InputKind::Text, false, "The platform's own word for it, such as chargeback: kept with the row"),
                InputSpec::new("happened_at", InputKind::Time, false, "When it happened there: a row from before the first day comes out of what the platform owed on that morning"),
            ]),
            decimal("net", true, "What reached the bank: the rows' net together"),
            InputSpec::new(
                "source",
                InputKind::Text,
                false,
                "The platform, as its sales name their source; at most 23 characters",
            ),
            code("currency", false, "The business's currency, as a check"),
            again("The payout of that reference that was reversed, to record it once more"),
        ],
    }
}

fn info_refund_record() -> CommandInfo {
    CommandInfo {
        name: "refund.record".into(),
        summary: "Give back lines of a sale or an invoice at their own figures: the money paid back (an invoice's first settles what it owes), the goods restocked or not"
            .into(),
        inputs: vec![
            of_input(),
            InputSpec::new(
                "lines",
                InputKind::Records,
                true,
                "What is given back: each SKU and its units, or a charge such as shipping by its line alone; its price and tax code, if given, must be the line's",
            )
            .fields(vec![
                code("sku", false, "The variant; none for a charge"),
                decimal("quantity", false, "How many, above zero, at most what is left of the line; a charge goes back whole"),
                decimal("unit_price", false, "The line's price, as a check"),
                code("tax_code", false, "The line's tax code, as a check"),
                InputSpec::new(
                    "line",
                    InputKind::Integer,
                    false,
                    "The line's number: of a charge, or when the document has the SKU twice",
                ),
            ]),
            InputSpec::new(
                "restock",
                InputKind::Flag,
                true,
                "Whether the goods go back on the shelf at the cost they left at (false: kept or damaged)",
            ),
            code(
                "location",
                false,
                "Where restocked goods go, if not where they left from",
            ),
            InputSpec::new(
                "payments",
                InputKind::Records,
                false,
                "How the money is paid back: each way and its amount; together what is paid back",
            )
            .fields(payment_fields("How much, in whole cents")),
            effective_at("When it was given back, if not now: never in the future"),
            InputSpec::new("source", InputKind::Text, false, "The platform it was given back on, with its outside_ref"),
            InputSpec::new("outside_ref", InputKind::Text, false, "The refund's own id there, recorded once"),
            again("The refund of that reference that was reversed, to record it once more"),
        ],
    }
}

fn info_exchange_record() -> CommandInfo {
    CommandInfo {
        name: "exchange.record".into(),
        summary: "Exchange goods of a sale for others: a refund of the returns, restocked, and a sale of the new lines in one event; the payment is the difference. Refused after the window (sales.exchange_window_days) or for another item (sales.exchange_same_item), each read on the exchange's day, when set"
            .into(),
        inputs: vec![
            of_input(),
            InputSpec::new(
                "returns",
                InputKind::Records,
                true,
                "What is given back: each SKU and its units, at its line's figures",
            )
            .fields(vec![
                code("sku", true, "The variant"),
                decimal("quantity", true, "How many, above zero"),
                InputSpec::new(
                    "line",
                    InputKind::Integer,
                    false,
                    "The line's number, when the sale has the SKU twice",
                ),
            ]),
            lines_input(
                "What is taken instead: each SKU, its quantity, its price with tax and its tax code",
                "The price of one, tax included, in whole cents",
            ),
            code(
                "location",
                false,
                "Where the returns go back and the new goods leave, if not the sale's location",
            ),
            InputSpec::new(
                "payments",
                InputKind::Records,
                true,
                "The difference, one way and its amount: below zero the shop pays back, 0.00 when even",
            )
            .fields(payment_fields("How much, in whole cents, signed")),
            effective_at("When it was exchanged, if not now: never in the future"),
        ],
    }
}

fn info_refund_reverse() -> CommandInfo {
    CommandInfo {
        name: "refund.reverse".into(),
        summary: "Undo a refund: its entries reversed exactly (an exchange's sale with it), what is left of its document back"
            .into(),
        inputs: vec![code("refund", true, "The refund undone (R-...)")],
    }
}

/// A document's lines, as a sale's, with the words for their price.
fn lines_input(summary: &str, price: &str) -> InputSpec {
    InputSpec::new("lines", InputKind::Records, true, summary).fields(vec![
        code("sku", true, "The variant"),
        decimal("quantity", true, "How many, above zero"),
        decimal("unit_price", true, price),
        code(
            "tax_code",
            false,
            "The tax code of the line, one of the business's for sales; left out while it isn't registered for tax",
        ),
        decimal("discount", false, "An amount off the line, in whole cents"),
    ])
}

fn order_discount() -> InputSpec {
    decimal(
        "order_discount",
        false,
        "An amount off the whole order, spread over the lines by value",
    )
}

fn prices_include_tax() -> InputSpec {
    InputSpec::new(
        "prices_include_tax",
        InputKind::Flag,
        false,
        "Whether the prices include tax (true when not given); before tax, the tax is added to each line",
    )
}

fn date(name: &str, required: bool, summary: &str) -> InputSpec {
    InputSpec::new(name, InputKind::Date, required, summary)
}

const PRICE: &str =
    "The price of one, in whole cents: with tax, unless prices_include_tax is false";

fn info_invoice_issue() -> CommandInfo {
    CommandInfo {
        name: "invoice.issue".into(),
        summary: "Issue an invoice: its lines leave the location, what the party owes, sales and tax are written"
            .into(),
        inputs: vec![
            code("party", true, "Who owes: the customer"),
            code("location", true, "Where the goods leave from"),
            lines_input("What was sold: each SKU, its quantity, price, tax code and a discount", PRICE),
            order_discount(),
            prices_include_tax(),
            date(
                "due_on",
                false,
                "When it is due, on or after today; without it, today and the business's terms, if set",
            ),
        ],
    }
}

fn info_payment_record() -> CommandInfo {
    CommandInfo {
        name: "payment.record".into(),
        summary: "Record a payment of one invoice, by one way to pay, up to what it still owes"
            .into(),
        inputs: vec![
            code("invoice", true, "The invoice paid (I-...)"),
            code(
                "method",
                true,
                "A way to pay of the business: cash, card, bank, ...",
            ),
            decimal(
                "amount",
                true,
                "How much, in whole cents, at most what the invoice owes",
            ),
        ],
    }
}

fn info_payment_reverse() -> CommandInfo {
    CommandInfo {
        name: "payment.reverse".into(),
        summary: "Undo a payment: its entries reversed exactly, its invoice owing it again".into(),
        inputs: vec![code("payment", true, "The payment undone (P-...)")],
    }
}

fn info_invoice_void() -> CommandInfo {
    CommandInfo {
        name: "invoice.void".into(),
        summary: "Void an invoice with nothing paid: its entries reversed exactly, its goods back at the location"
            .into(),
        inputs: vec![code("invoice", true, "The invoice voided (I-...)")],
    }
}

fn info_quote_create() -> CommandInfo {
    CommandInfo {
        name: "quote.create".into(),
        summary: "Give a quote: its lines, prices and tax at today's rate; no stock or money moves"
            .into(),
        inputs: vec![
            lines_input(
                "What is offered: each SKU, its quantity, price, tax code and a discount",
                PRICE,
            ),
            order_discount(),
            prices_include_tax(),
            code("party", false, "To whom; none for a walk-in"),
            date(
                "valid_until",
                true,
                "The last day it may be accepted, today or later",
            ),
            code(
                "location",
                false,
                "The shop that offers it (the quote's unit); none for the business as a whole",
            ),
        ],
    }
}

fn info_quote_accept() -> CommandInfo {
    CommandInfo {
        name: "quote.accept".into(),
        summary: "Accept a quote as a sale or an invoice: its prices hold, its tax is today's"
            .into(),
        inputs: vec![
            code("quote", true, "The quote accepted (Q-...)"),
            InputSpec::new("as", InputKind::Choice, true, "What it becomes")
                .choices(&["sale", "invoice"]),
            code("location", true, "Where the goods leave from"),
            InputSpec::new(
                "payments",
                InputKind::Records,
                false,
                "For a sale: how it was paid, each method and its amount; together its total",
            )
            .fields(vec![
                code(
                    "method",
                    true,
                    "A way to pay of the business: cash, card, ...",
                ),
                decimal("amount", true, "How much, in whole cents"),
            ]),
            code(
                "party",
                false,
                "For an invoice of a quote with no party: who owes",
            ),
            date(
                "due_on",
                false,
                "For an invoice: when it is due, on or after today",
            ),
        ],
    }
}
