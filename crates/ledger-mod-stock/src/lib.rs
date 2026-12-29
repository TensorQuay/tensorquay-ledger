//! The stock module (milestone M8, task 4; design `m8-shop-track.md`, section 18): locations and their kinds, receipts,
//! moves and transfers through transit, adjustments, counts, reorder points and their tasks. A module of the seam (task
//! 2c, section 17): it uses the gate and nothing of the services, and `ledgerd` alone wires it, behind the feature
//! `mod-stock`.
//!
//! Each command is one call of the module's own function in `mod_stock` (its migrations), in the command's transaction:
//! the function locks the module's row first (step 0 of the lock order, section 18.2.9), reads the stock pack's settings
//! for the accounts, and leaves every kernel table to `kernel.record_stock` (core migration 0063). No figure is cached:
//! the settings are read in the transaction, and on hand and the average under the kernel's locks.

use ledger_api::{CommandInfo, ErrorBody, InputKind, InputSpec};
use ledger_gate::module::{
    Boxed, COST, Classed, Dates, Done, Fact, FeedJob, Handler, ImportColumns, ImportKind, Job,
    Module, ModuleMigrations, Moves, ReadHandler, ReadSet, Step, database, kernel_call,
};
use ledger_gate::packs::{CORE_UNITS, Part, Reference, SectionDef};
use ledger_gate::{Gate, Principal};
use serde_json::{Map, Value, json};

mod files;
pub mod late;
pub mod low;
pub mod shelf;
pub mod uncosted;

/// Its migrations, numbered from 0001 on their own, applied after the whole core.
static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Its registry version: changed whenever its commands or their inputs change (`tests/registry_version.rs`).
pub const VERSION: &str = "10";

/// The groups a permission names: the day's stock work (staff, at their own location), what staff may only propose
/// (the stock pack's rule `stock-needs-approval` holds it), the set-up of locations and reorder points, and the job's.
pub const GROUP: &str = "stock";
pub const GROUP_LOSSES: &str = "stock-losses";
pub const GROUP_ADMIN: &str = "stock-admin";
pub const GROUP_JOB: &str = "stock-job";

/// The stock module.
pub struct Stock;

/// The business's locations: these, or all that have said what they are.
async fn locations(gate: &Gate, codes: Option<&[String]>) -> Result<Vec<Value>, ErrorBody> {
    let mut tx = gate.session(&Principal::built_in("job")).await?;
    let found: Value = sqlx::query_scalar("select mod_stock.locations($1)")
        .bind(codes)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
    tx.rollback().await.map_err(database)?;
    Ok(found.as_array().cloned().unwrap_or_default())
}

impl Module for Stock {
    fn name(&self) -> &'static str {
        "stock"
    }

    fn version(&self) -> &'static str {
        VERSION
    }

    fn commands(&self) -> Vec<Box<dyn Handler>> {
        commands()
            .into_iter()
            .map(|command| Box::new(command) as Box<dyn Handler>)
            .collect()
    }

    fn reads(&self) -> Vec<Box<dyn ReadHandler>> {
        vec![
            Box::new(LowRead),
            Box::new(uncosted::Uncosted),
            Box::new(shelf::Shelf),
            Box::new(late::Late),
        ]
    }

    fn migrations(&self) -> Option<ModuleMigrations> {
        Some(ModuleMigrations {
            module: "stock",
            migrator: &MIGRATIONS,
        })
    }

    fn domain_pack(&self) -> &'static str {
        include_str!("../../../packs/domain/stock-1.1.toml")
    }

    fn import_kinds(&self) -> Vec<ImportKind> {
        vec![files::LEVELS, files::COSTS]
    }

    fn import_columns(&self, kind: &str) -> Option<&dyn ImportColumns> {
        match kind {
            "stock_levels" => Some(&files::Levels),
            "stock_costs" => Some(&files::Costs),
            _ => None,
        }
    }

    fn task_kinds(&self) -> Vec<&'static str> {
        vec!["no-cost", "reorder", "transfer-late"]
    }

    fn jobs(&self) -> Vec<Box<dyn Job>> {
        vec![
            Box::new(FeedJob(low::Consumer)),
            Box::new(FeedJob(uncosted::Consumer)),
            Box::new(low::Nightly),
        ]
    }

    /// A profile's locations: made by `location.add`, so that a shop's stockroom is one in the next business too.
    fn sections(&self) -> Vec<SectionDef> {
        vec![SectionDef {
            name: "locations",
            kind: "location",
            command: "",
            checked_as: "",
            business: "location.add",
            identity: &[Part::Input("code")],
            references: &[Reference {
                input: "unit",
                kind: "unit",
                core: CORE_UNITS,
            }],
            expressions: &[],
            groupings: false,
        }]
    }

    fn there<'a>(
        &'a self,
        gate: &'a Gate,
        kind: &'a str,
        codes: &'a [String],
    ) -> Boxed<'a, Vec<Value>> {
        Box::pin(async move {
            if kind != "location" {
                return Ok(Vec::new());
            }
            Ok(locations(gate, Some(codes))
                .await?
                .into_iter()
                .map(|place| {
                    json!({"kind": "location", "code": place["code"], "must": {"kind": place["kind"]},
                           "own": {"name": place["name"], "unit": place["unit"],
                                   "back_orders": place["back_orders"] == true}})
                })
                .collect())
        })
    }

    fn profiled<'a>(&'a self, gate: &'a Gate) -> Boxed<'a, Vec<(&'static str, Vec<Value>)>> {
        Box::pin(async move {
            let mut places = locations(gate, None).await?;
            for place in &mut places {
                place.as_object_mut().map(|place| place.remove("said"));
            }
            Ok(vec![("locations", places)])
        })
    }

    fn held<'a>(&'a self, gate: &'a Gate) -> Boxed<'a, Vec<String>> {
        Box::pin(async move {
            let mut tx = gate.session(&Principal::built_in("job")).await?;
            let held: Vec<String> = sqlx::query_scalar("select unnest(mod_stock.held())")
                .fetch_all(&mut *tx)
                .await
                .map_err(database)?;
            tx.rollback().await.map_err(database)?;
            Ok(held)
        })
    }
}

/// Opening stock names a location on each line, not one for the whole.
const OPEN: &str = "stock.open";
/// The supplier's tax invoice of a receipt, said after the goods came.
const INVOICE: &str = "stock.invoice";

/// How far a cost somebody typed is from what the goods cost until now (`mod_stock.known`, migration 0007). Only a receipt and an
/// opening bring one in: whatever else moves goods takes the cost they have. It warns by a pack's rule, so that
/// the bound stands in one place. With the cost typed it tells the other: of the class `cost`.
const COST_MOVED: Fact = Fact {
    name: "cost_moved",
    is: "How many times over or under what the goods cost until now the farthest line came in: 1 at the least, 0 for goods without a cost yet",
    says: "received at {} times over or under what the goods cost until now",
    warns: None,
    class: Some(COST),
};

/// Goods whose first cost this receipt would give, though they moved before.
const FIRST_COST: Fact = Fact {
    name: "first_cost",
    is: "How many of the goods moved before and never had a cost: this receipt gives them their first. Goods new to the ledger are none",
    says: "{} of the goods moved before and never had a cost",
    warns: None,
    class: None,
};

/// Every unit whose location a line names.
async fn lines_land(step: Step<'_>, inputs: &Value) -> Result<Vec<String>, ErrorBody> {
    sqlx::query_scalar("select unnest(mod_stock.lines_land($1))")
        .bind(inputs)
        .fetch_all(&mut **step.tx)
        .await
        .map_err(database)
}

/// A command of the module: its definition, its group, its function in `mod_stock`.
pub struct Command {
    info: fn() -> CommandInfo,
    group: &'static str,
    sql: &'static str,
    job_only: bool,
}

impl Handler for Command {
    fn info(&self) -> CommandInfo {
        (self.info)()
    }

    fn group(&self) -> &'static str {
        self.group
    }

    fn dates(&self) -> Option<Dates> {
        matches!(
            (self.info)().name.as_str(),
            OPEN | "stock.receive" | "stock.adjust"
        )
        .then_some(Dates::Entry)
    }

    /// What comes in at its cost, and what goes to stock losses or comes back from them; a move between locations is worth
    /// nothing in money.
    fn moves(&self) -> Moves {
        match (self.info)().name.as_str() {
            "stock.receive" | "stock.open" | "stock.adjust" | "stockcount.post" => Moves::Written,
            _ => Moves::Nothing,
        }
    }

    fn classed_inputs(&self) -> Vec<Classed> {
        match (self.info)().name.as_str() {
            "stock.receive" | OPEN => vec![Classed {
                class: COST,
                path: "lines.unit_cost",
            }],
            _ => Vec::new(),
        }
    }

    /// What goods cost: as they came in, on average since, and in all.
    fn classed(&self) -> Vec<Classed> {
        let paths: &[&'static str] = match (self.info)().name.as_str() {
            "stock.receive" => &[
                "lines.unit_cost_minor",
                "lines.value_minor",
                "lines.average_minor",
                "lines.tax_minor",
                "owed_minor",
                "sold_since.cost_minor",
                "settled_minor",
            ],
            "stock.adjust" => &["lines.value_minor", "lines.average_minor"],
            "stockcount.post" => &["lines.value_minor"],
            OPEN => &["amount_minor", "sold_at_no_cost.missing_minor"],
            _ => &[],
        };
        paths
            .iter()
            .map(|path| Classed { class: COST, path })
            .collect()
    }

    fn facts(&self) -> Vec<Fact> {
        match (self.info)().name.as_str() {
            // an opening is there to give goods their first cost
            OPEN => vec![COST_MOVED],
            "stock.receive" => vec![COST_MOVED, FIRST_COST],
            _ => Vec::new(),
        }
    }

    fn known<'a>(
        &'a self,
        step: Step<'a>,
        inputs: &'a Value,
        _result: &'a Value,
    ) -> Boxed<'a, Value> {
        Box::pin(async move {
            sqlx::query_scalar("select mod_stock.known($1)")
                .bind(inputs)
                .fetch_one(&mut **step.tx)
                .await
                .map_err(database)
        })
    }

    fn job_only(&self) -> bool {
        self.job_only
    }

    fn check(&self, request: &ledger_api::CommandRequest) -> Result<(), String> {
        priced(&Value::Object(request.inputs.clone())).map(|_| ())
    }

    /// The balances it touches, by location and variant, and the count or transfer it names.
    fn reads(&self, inputs: &Value) -> ReadSet {
        let mut set = ReadSet::default();
        let skus: Vec<&str> = inputs["lines"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|line| line["sku"].as_str())
            .chain(inputs["sku"].as_str())
            .collect();
        for name in ["location", "from", "to"] {
            if let Some(location) = inputs[name].as_str() {
                for sku in &skus {
                    set.balance(location, Some(sku), None, None);
                }
            }
        }
        for line in inputs["lines"].as_array().into_iter().flatten() {
            if let (Some(location), Some(sku)) = (line["location"].as_str(), line["sku"].as_str()) {
                set.balance(location, Some(sku), None, None);
            }
        }
        for name in ["count", "of", "receipt"] {
            if let Some(document) = inputs[name].as_str() {
                set.document(document);
            }
        }
        set
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let asked = priced(inputs)
                .map_err(|why| ErrorBody::new(ledger_api::ErrorCode::Invalid, why))?;
            let mut result = kernel_call(step.tx, self.sql, asked).await?;
            // an opening of goods that were sold before it: what is missing is said, and is the owner's to post
            let mut warnings: Vec<Value> = result["sold_at_no_cost"]
                .as_array()
                .into_iter()
                .flatten()
                .map(uncosted::missing)
                .collect();
            // what there is to look at about a supplier's tax invoice, in the database's words
            if let Some(Value::Array(told)) =
                result.as_object_mut().and_then(|all| all.remove("told"))
            {
                warnings.extend(told);
            }
            let mut done = Done::of(result);
            done.warnings = warnings;
            Ok(done)
        })
    }

    /// Where the stock is, not where the kernel's lines are: a sending lands where it leaves, an arrival where it
    /// arrives; the transit location's unit never counts (task 4, answer 3).
    fn landing<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(async move {
            let name = (self.info)().name;
            if name == OPEN {
                return lines_land(step, inputs).await;
            }
            if name == INVOICE {
                return sqlx::query_scalar("select unnest(mod_stock.receipt_lands($1))")
                    .bind(inputs)
                    .fetch_all(&mut **step.tx)
                    .await
                    .map_err(database);
            }
            let units: Vec<String> = sqlx::query_scalar("select unnest(mod_stock.landing($1, $2))")
                .bind(name)
                .bind(inputs)
                .fetch_all(&mut **step.tx)
                .await
                .map_err(database)?;
            Ok(units)
        })
    }

    /// The same rule, given only the location the inputs name. A transfer or a count named is left to its lookup, and
    /// a new location (`location.add`) holds nothing yet.
    fn lands_first<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(async move {
            if (self.info)().name == OPEN {
                return lines_land(step, inputs).await;
            }
            let mut named = Map::new();
            if inputs["of"].is_null() && inputs["count"].is_null() {
                for name in ["location", "from"] {
                    if let Some(location) = inputs[name].as_str() {
                        named.insert(name.into(), json!(location));
                    }
                }
            }
            // a transfer taken in somewhere else: the place that takes it, before the transfer is looked for
            if (self.info)().name == "stock.move"
                && !inputs["of"].is_null()
                && let Some(place) = inputs["to"].as_str()
            {
                named.insert("from".into(), json!(place));
            }
            if named.is_empty() {
                return Ok(Vec::new());
            }
            let units: Vec<String> = sqlx::query_scalar("select unnest(mod_stock.landing($1, $2))")
                .bind((self.info)().name)
                .bind(Value::Object(named))
                .fetch_all(&mut **step.tx)
                .await
                .map_err(database)?;
            Ok(units)
        })
    }
}

/// The inputs as the module's functions take them: a receipt line's unit cost in minor units. A cost that is not an
/// amount is invalid input; one below zero is the kernel's refusal (`stock.unit-cost`).
fn priced(inputs: &Value) -> Result<Value, String> {
    let mut asked = inputs.clone();
    if let Some(lines) = asked.get_mut("lines").and_then(Value::as_array_mut) {
        for line in lines {
            if let Some(cost) = line.get("unit_cost").and_then(Value::as_str) {
                let sku = line["sku"].as_str().unwrap_or("a line").to_string();
                let minor = minor(cost).map_err(|why| format!("{sku}: unit_cost {why}"))?;
                line["unit_cost_minor"] = json!(minor);
            }
        }
    }
    Ok(asked)
}

/// A decimal amount ("26.00", "26", "-1.5") in minor units: at most two places.
pub fn minor(text: &str) -> Result<i64, String> {
    let (negative, digits) = match text.trim().strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.trim()),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    if whole.is_empty()
        || part.len() > 2
        || !whole
            .chars()
            .chain(part.chars())
            .all(|c| c.is_ascii_digit())
    {
        return Err(format!("{text:?} is not an amount with up to two places"));
    }
    let value: i64 = format!("{whole}{part:0<2}")
        .parse()
        .map_err(|_| format!("{text:?} is too large"))?;
    Ok(if negative { -value } else { value })
}

fn code(name: &str, required: bool, summary: &str) -> InputSpec {
    InputSpec::new(name, InputKind::Code, required, summary)
}

fn decimal(name: &str, required: bool, summary: &str) -> InputSpec {
    InputSpec::new(name, InputKind::Decimal, required, summary)
}

fn lines(required: bool, summary: &str, fields: Vec<InputSpec>) -> InputSpec {
    InputSpec::new("lines", InputKind::Records, required, summary).fields(fields)
}

fn command(info: fn() -> CommandInfo, group: &'static str, sql: &'static str) -> Command {
    Command {
        info,
        group,
        sql,
        job_only: false,
    }
}

/// The module's commands, in the order the contract lists them.
pub fn commands() -> Vec<Command> {
    vec![
        command(
            info_location_add,
            GROUP_ADMIN,
            "select mod_stock.add_location($1)",
        ),
        command(
            info_location_set,
            GROUP_ADMIN,
            "select mod_stock.set_location($1)",
        ),
        command(info_receive, GROUP, "select mod_stock.receive_invoiced($1)"),
        command(info_invoice, GROUP, "select mod_stock.invoice($1)"),
        command(info_open, GROUP_ADMIN, "select mod_stock.open($1)"),
        command(info_move, GROUP, "select mod_stock.move($1)"),
        command(info_adjust, GROUP_LOSSES, "select mod_stock.adjust($1)"),
        command(info_count_open, GROUP, "select mod_stock.count_open($1)"),
        command(
            info_count_record,
            GROUP,
            "select mod_stock.count_record($1)",
        ),
        command(
            info_count_post,
            GROUP_LOSSES,
            "select mod_stock.count_post($1)",
        ),
        command(
            info_count_cancel,
            GROUP,
            "select mod_stock.count_cancel($1)",
        ),
        command(
            info_reorder_set,
            GROUP_ADMIN,
            "select mod_stock.reorder_set($1)",
        ),
        Command {
            info: info_reorder_flag,
            group: GROUP_JOB,
            sql: "select mod_stock.reorder_flag($1)",
            job_only: true,
        },
        Command {
            info: info_uncosted_flag,
            group: GROUP_JOB,
            sql: "select mod_stock.flag_uncosted($1)",
            job_only: true,
        },
        Command {
            info: info_transfer_flag,
            group: GROUP_JOB,
            sql: "select mod_stock.flag_late($1)",
            job_only: true,
        },
    ]
}

fn info_location_add() -> CommandInfo {
    CommandInfo {
        name: "location.add".into(),
        summary: "Add a location: a shop, a stockroom or the in-transit location".into(),
        inputs: vec![
            code("code", true, "The location's code, an account's"),
            InputSpec::new("name", InputKind::Text, true, "Its name"),
            InputSpec::new("kind", InputKind::Choice, true, "What kind of location").choices(&[
                "shop",
                "stockroom",
                "in-transit",
            ]),
            code(
                "unit",
                false,
                "The organisation unit it belongs to; the root when not given",
            ),
            InputSpec::new(
                "back_orders",
                InputKind::Flag,
                false,
                "Whether a sale may take it below zero; off by default",
            ),
        ],
    }
}

fn info_location_set() -> CommandInfo {
    CommandInfo {
        name: "location.set".into(),
        summary: "Switch a location's back-orders on or off, or say what kind of location it is".into(),
        inputs: vec![
            code("location", true, "The location"),
            InputSpec::new(
                "back_orders",
                InputKind::Flag,
                false,
                "On or off; off is refused while it is below zero",
            ),
            InputSpec::new(
                "kind",
                InputKind::Choice,
                false,
                "What it is: a location made before the stock pack is a shop until it says otherwise",
            )
            .choices(&["shop", "stockroom"]),
        ],
    }
}

fn info_open() -> CommandInfo {
    CommandInfo {
        name: "stock.open".into(),
        summary: "Bring in the stock on the shelves on the first day, with its cost: once for each variant at each location; \
                  for goods counted before stock had a cost, the cost of what is there"
            .into(),
        inputs: vec![
            lines(
                true,
                "What is there: each location and SKU once",
                vec![
                    code("location", true, "Where it is"),
                    code("sku", true, "The variant"),
                    decimal("quantity", true, "How many"),
                    decimal("unit_cost", false, "What one cost, above zero; none with cost_later"),
                ],
            ),
            InputSpec::new(
                "cost_later",
                InputKind::Flag,
                false,
                "The cost is not known yet: the goods come in worth nothing, and are listed until they are given one",
            ),
            InputSpec::new(
                "effective_at",
                InputKind::Time,
                false,
                "When it was there, if not now, such as the start of the first day: never in the future",
            ),
        ],
    }
}

fn effective_at(summary: &str) -> InputSpec {
    InputSpec::new("effective_at", InputKind::Time, false, summary)
}

fn info_receive() -> CommandInfo {
    CommandInfo {
        name: "stock.receive".into(),
        summary: "Receive stock from a supplier at a location, valued at the cost given".into(),
        inputs: vec![
            code("location", true, "Where it arrives"),
            code("supplier", true, "The supplier, a party"),
            lines(
                true,
                "What arrived: each SKU, its quantity, its unit cost, and the tax code of what the supplier charged",
                vec![
                    code("sku", true, "The variant"),
                    decimal("quantity", true, "How many"),
                    decimal(
                        "unit_cost",
                        true,
                        "The cost of one, above zero; before tax where the line names a tax code",
                    ),
                    code(
                        "tax_code",
                        false,
                        "The tax code of the purchase, when you hold the supplier's tax invoice: its tax comes on top, claimed back where it may be, else part of the cost",
                    ),
                ],
            ),
            InputSpec::new(
                "delivery_ref",
                InputKind::Text,
                false,
                "The supplier's delivery note, taken once per supplier",
            ),
            InputSpec::new(
                "again",
                InputKind::Text,
                false,
                "The receipt of that note that was reversed, to receive it once more",
            ),
            effective_at(
                "When it arrived, if not now: never in the future (an earlier day by staff waits for approval)",
            ),
            the_invoice(false),
            invoiced_on(false),
        ],
    }
}

/// The number on the supplier's tax invoice.
fn the_invoice(required: bool) -> InputSpec {
    InputSpec::new(
        "invoice",
        InputKind::Text,
        required,
        "The number on the supplier's tax invoice; with invoiced_on",
    )
}

/// Its day: the one a tax return claims by.
fn invoiced_on(required: bool) -> InputSpec {
    InputSpec::new(
        "invoiced_on",
        InputKind::Date,
        required,
        "The day on the supplier's tax invoice, never one to come: its tax is claimed in the return of that day",
    )
}

fn info_invoice() -> CommandInfo {
    CommandInfo {
        name: INVOICE.into(),
        summary: "Say which tax invoice a receipt of goods belongs to, when it comes later or was wrong: no money moves".into(),
        inputs: vec![
            code("receipt", true, "The receipt, by its number"),
            the_invoice(true),
            invoiced_on(true),
        ],
    }
}

fn info_move() -> CommandInfo {
    CommandInfo {
        name: "stock.move".into(),
        summary: "Move stock between locations, through transit, or record a transfer's arrival"
            .into(),
        inputs: vec![
            code("from", false, "Where it leaves"),
            code(
                "to",
                false,
                "Where it goes; with of, where it is taken in when that isn't where it was sent",
            ),
            InputSpec::new(
                "by_transit",
                InputKind::Flag,
                false,
                "A transfer that takes days: through the in-transit location",
            ),
            InputSpec::new(
                "of",
                InputKind::Text,
                false,
                "For an arrival: the transfer, by its number or its key",
            ),
            lines(
                false,
                "What moves: each SKU and its quantity (an arrival: all that is left, by default)",
                vec![
                    code("sku", true, "The variant"),
                    decimal("quantity", true, "How many"),
                ],
            ),
        ],
    }
}

fn info_adjust() -> CommandInfo {
    CommandInfo {
        name: "stock.adjust".into(),
        summary: "Write stock off (damaged, lost) or back on (found), valued at the average, to stock losses".into(),
        inputs: vec![
            code("location", true, "Where"),
            InputSpec::new("reason", InputKind::Choice, true, "Why").choices(&["damaged", "lost", "found"]),
            lines(
                true,
                "Each SKU and how many",
                vec![code("sku", true, "The variant"), decimal("quantity", true, "How many")],
            ),
            InputSpec::new("of", InputKind::Text, false, "For a loss in transit: the transfer, by its number or its key"),
            effective_at("When it happened, if not now: never in the future, and on the way not before it was sent"),
        ],
    }
}

fn info_count_open() -> CommandInfo {
    CommandInfo {
        name: "stockcount.open".into(),
        summary: "Open a count of a location: one open count per location".into(),
        inputs: vec![code("location", true, "The location counted")],
    }
}

fn the_count() -> InputSpec {
    InputSpec::new(
        "count",
        InputKind::Text,
        true,
        "The count, by its number or by the key of the command that opened it",
    )
}

fn info_count_record() -> CommandInfo {
    CommandInfo {
        name: "stockcount.record".into(),
        summary: "Record what was counted, with what was on hand at that moment; the latest record of a SKU wins".into(),
        inputs: vec![
            the_count(),
            lines(
                true,
                "Each SKU and how many were counted",
                vec![code("sku", true, "The variant"), decimal("counted", true, "How many were counted")],
            ),
        ],
    }
}

fn info_count_post() -> CommandInfo {
    CommandInfo {
        name: "stockcount.post".into(),
        summary: "Post a count: each difference written off or back at the average of the moment"
            .into(),
        inputs: vec![the_count()],
    }
}

fn info_count_cancel() -> CommandInfo {
    CommandInfo {
        name: "stockcount.cancel".into(),
        summary: "Cancel an open count".into(),
        inputs: vec![the_count()],
    }
}

fn info_reorder_set() -> CommandInfo {
    CommandInfo {
        name: "reorder.set".into(),
        summary: "Set a variant's reorder point at a location; no min_qty removes it".into(),
        inputs: vec![
            code("sku", true, "The variant"),
            code("location", true, "The location"),
            decimal("min_qty", false, "Below this, a reorder task opens"),
            decimal(
                "target_qty",
                false,
                "What an order brings it back to; at least min_qty",
            ),
        ],
    }
}

fn info_uncosted_flag() -> CommandInfo {
    CommandInfo {
        name: "uncosted.flag".into(),
        summary: "Open the task of a variant sold at no cost, or the one that lists what is on hand without a cost (the job's)"
            .into(),
        inputs: vec![code("sku", false, "The variant sold; the list when not given")],
    }
}

fn info_transfer_flag() -> CommandInfo {
    CommandInfo {
        name: "transfer.flag".into(),
        summary:
            "Open the task of a transfer that is late, or the one of a place that many are late for (the job's)"
                .into(),
        inputs: vec![
            code("transfer", false, "The transfer's number"),
            code("to", false, "Or the place that many are late for"),
        ],
    }
}

fn info_reorder_flag() -> CommandInfo {
    CommandInfo {
        name: "reorder.flag".into(),
        summary:
            "Open the reorder task of a variant at a location, or answer the one open (the job's)"
                .into(),
        inputs: vec![
            code("sku", true, "The variant"),
            code("location", true, "The location"),
        ],
    }
}

/// The read `stock.low`: the reorder points below their minimum (or all), with on hand, the minimum, the target and
/// what is in transit to the location, as the reader may see them.
pub struct LowRead;

impl ReadHandler for LowRead {
    fn info(&self) -> CommandInfo {
        CommandInfo {
            name: "stock.low".into(),
            summary: "Variants below their reorder point: on hand, minimum, target, in transit"
                .into(),
            inputs: vec![
                code(
                    "location",
                    false,
                    "One location; every one the reader sees when not given",
                ),
                InputSpec::new(
                    "all",
                    InputKind::Flag,
                    false,
                    "Every reorder point, not only those below",
                ),
                InputSpec::new(
                    "event",
                    InputKind::Integer,
                    false,
                    "Only the pairs this event moved (the job's)",
                ),
            ],
        }
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn run<'a>(
        &'a self,
        gate: &'a Gate,
        principal: &'a Principal,
        inputs: &'a Map<String, Value>,
    ) -> Boxed<'a, Value> {
        Box::pin(async move {
            let mut tx = gate.session(principal).await?;
            let rows: Value = sqlx::query_scalar("select mod_stock.low($1, $2, $3)")
                .bind(inputs.get("location").and_then(Value::as_str))
                .bind(inputs.get("all").and_then(Value::as_bool).unwrap_or(false))
                .bind(inputs.get("event").and_then(Value::as_i64))
                .fetch_one(&mut *tx)
                .await
                .map_err(database)?;
            tx.rollback().await.map_err(database)?;
            Ok(json!({"rows": rows}))
        })
    }
}
