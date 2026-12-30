//! A platform's orders by file (milestone M8, task 9a; design `m8-shop-track.md`, section 27, with its corrections): cases
//! IMP-015 to IMP-019, SIM-022 and SGP-008, through the gate and the services, on the reference packs.
//!
//! A file is built from rows as the platform writes them: only an order's first row carries its id, its totals and its status.
//! Prices have their tax in them, at 9%: 109.00 holds 9.00.
#![cfg(all(feature = "mod-sales", feature = "mod-stock"))]

mod support;

use ledger_api::{CommandRequest, ErrorBody, ErrorCode, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;

/// `tql`, built beside `ledgerd`.
fn program(name: &str) -> std::path::PathBuf {
    let path = std::path::PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(path.exists(), "{} is not built", path.display());
    path
}

const STOCK_COUNTRY: &str = "reference/ref-stock-country-1.0.toml";
const SALES_COUNTRY: &str = "reference/ref-sales-country-1.0.toml";
const SINGAPORE: &str = "country/sg-1.1.toml";
const STOCK: &str = "domain/stock-1.1.toml";
const SALES: &str = "domain/sales-1.5.toml";

fn pack_text(path: &str) -> String {
    std::fs::read_to_string(format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn modules() -> Arc<Modules> {
    Arc::new(
        Modules::new(vec![
            Box::new(ledger_mod_stock::Stock),
            Box::new(ledger_mod_sales::Sales),
        ])
        .unwrap(),
    )
}

struct Shop {
    db: TestDb,
    g: Gate,
}

fn request(inputs: Value) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    }
}

fn who(actor: &str) -> Principal {
    Principal {
        actor: actor.into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

async fn run(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Reply {
    g.run_as(&who(actor), command, &request(inputs), Some(key), false)
        .await
}

async fn ok(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, actor, command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn error(reply: &Reply) -> ErrorBody {
    reply
        .error_body()
        .cloned()
        .unwrap_or_else(|| panic!("expected an error: {reply:?}"))
}

/// Refused by this rule: exit 2. The error, for its facts and words.
fn refused(reply: &Reply, rule: &str) -> ErrorBody {
    let e = error(reply);
    assert_eq!(e.code, ErrorCode::Refused, "{reply:?}");
    assert_eq!(reply.exit_code(), 2);
    assert_eq!(
        e.rule.as_ref().map(|r| r.id.as_str()),
        Some(rule),
        "{reply:?}"
    );
    e
}

/// Invalid input: exit 4. Its words.
fn invalid(reply: &Reply) -> String {
    let e = error(reply);
    assert_eq!(e.code, ErrorCode::Invalid, "{reply:?}");
    assert_eq!(reply.exit_code(), 4);
    e.message
}

async fn installed(gate: &Gate, path: &str) {
    let manifest = Manifest::parse(&pack_text(path)).unwrap();
    let outcome = install(gate, &manifest, false, None).await;
    assert!(
        matches!(outcome, Outcome::Installed { .. }),
        "{path}: {outcome:?}"
    );
}

async fn setting(g: &Gate, code: &str, value: &str) {
    ok(
        g,
        "owner",
        "setting.set",
        json!({"code": code, "value": value}),
        &format!("set-{code}-{value}"),
    )
    .await;
}

/// A setting that holds from a day (a past one too: these settings do not change from a date).
async fn setting_from(g: &Gate, code: &str, value: &str, from: &str) {
    ok(
        g,
        "owner",
        "setting.set",
        json!({"code": code, "value": value, "valid_from": from}),
        &format!("set-{code}-{value}-{from}"),
    )
    .await;
}

/// The shop of tasks 5a to 5c (Bugis Shoes: two shops, a hundred BAG-1 at 20.00 at LOC-BUGIS), with `ana` staff and
/// `mia` manager at SHOP-BUGIS and `max` manager at the root; the payout's accounts set, and the fee's code `TX` from
/// 2023-01-01.
async fn shop() -> Shop {
    shop_with(&[], Some("2023-01-01")).await
}

/// The shop with some settings left unset, and the fee's code `TX` from a day, or never set.
async fn shop_with(unset: &[&str], fee_code_from: Option<&str>) -> Shop {
    shop_of(&[STOCK_COUNTRY, SALES_COUNTRY], unset, fee_code_from).await
}

/// The same shop on these country packs.
async fn shop_of(country: &[&str], unset: &[&str], fee_code_from: Option<&str>) -> Shop {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Bugis Shoes",
            "--time-zone",
            "Asia/Singapore",
        ])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let inst = Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    for path in country.iter().chain(&[STOCK, SALES]) {
        installed(&inst, path).await;
    }
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    for unit in ["SHOP-BUGIS", "SHOP-ORCHARD"] {
        ok(
            &g,
            "owner",
            "unit.add",
            json!({"code": unit, "name": unit, "under": "ROOT"}),
            &format!("u-{unit}"),
        )
        .await;
    }
    ok(
        &g,
        "owner",
        "location.add",
        json!({"code": "LOC-BUGIS", "name": "LOC-BUGIS", "kind": "shop", "unit": "SHOP-BUGIS"}),
        "l-bugis",
    )
    .await;
    ok(
        &g,
        "owner",
        "item.add",
        json!({"code": "BAG", "name": "Bag", "kind": "good", "variants": [{"sku": "BAG-1"}]}),
        "i-bag",
    )
    .await;
    ok(
        &g,
        "owner",
        "party.add",
        json!({"code": "P-SUPPLY", "kind": "organisation", "name": "Supply", "roles": ["supplier"]}),
        "p-supply",
    )
    .await;
    for (actor, role, unit) in [
        ("ana", "staff", "SHOP-BUGIS"),
        ("mia", "manager", "SHOP-BUGIS"),
        ("max", "manager", "ROOT"),
    ] {
        ok(
            &g,
            "owner",
            "actor.add",
            json!({"code": actor, "kind": "person"}),
            &format!("a-{actor}"),
        )
        .await;
        ok(
            &g,
            "owner",
            "role.grant",
            json!({"actor": actor, "role": role, "units": [unit]}),
            &format!("g-{actor}"),
        )
        .await;
    }
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
        ("sales.method.card", "PLATFORM-CLEARING"),
        ("sales.shipping_account", "SALES"),
        ("tax.rounding", "line"),
        ("sales.payout_clearing_account", "PLATFORM-CLEARING"),
        ("sales.payout_account", "BANK"),
        ("sales.fee_account", "FEES"),
        ("tax.input_account", "GST-INPUT"),
    ] {
        if !unset.contains(&code) {
            setting(&g, code, value).await;
        }
    }
    if let Some(from) = fee_code_from {
        setting_from(&g, "sales.fee_tax_code", "TX", from).await;
    }
    ok(
        &g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
               "lines": [{"sku": "BAG-1", "quantity": "100", "unit_cost": "20.00"}]}),
        "r-bag",
    )
    .await;
    Shop { db, g }
}

/// The header line as the platform's help page lists its columns (read 23 December 2026), in its order: it has columns of its own
/// called Source and Location, and Phone twice.
const HEADS: [&str; 78] = [
    "Name",
    "Phone",
    "Email",
    "Financial Status",
    "Paid at",
    "Fulfillment Status",
    "Fulfilled at",
    "Accepts Marketing",
    "Currency",
    "Subtotal",
    "Shipping",
    "Taxes",
    "Total",
    "Discount Code",
    "Discount Amount",
    "Shipping Method",
    "Created at",
    "Lineitem quantity",
    "Lineitem name",
    "Lineitem price",
    "Lineitem compare at price",
    "Lineitem sku",
    "Lineitem requires shipping",
    "Lineitem taxable",
    "Lineitem fulfillment status",
    "Billing Name",
    "Billing Street",
    "Billing Address1",
    "Billing Address2",
    "Billing Company",
    "Billing City",
    "Billing Zip",
    "Billing Province",
    "Billing Province Name",
    "Billing Country",
    "Billing Phone",
    "Shipping Name",
    "Shipping Street",
    "Shipping Address1",
    "Shipping Address2",
    "Shipping Company",
    "Shipping City",
    "Shipping Zip",
    "Shipping Province",
    "Shipping Province Name",
    "Shipping Country",
    "Shipping Phone",
    "Notes",
    "Note Attributes",
    "Cancelled at",
    "Payment Method",
    "Payment References",
    "Refunded Amount",
    "Vendor",
    "Outstanding Balance",
    "Employee",
    "Location",
    "Device ID",
    "Id",
    "Tags",
    "Risk Level",
    "Source",
    "Lineitem discount",
    "Tax 1 Name",
    "Tax 1 Value",
    "Tax 2 Name",
    "Tax 2 Value",
    "Tax 3 Name",
    "Tax 3 Value",
    "Tax 4 Name",
    "Tax 4 Value",
    "Tax 5 Name",
    "Tax 5 Value",
    "Phone",
    "Payment ID",
    "Payment terms",
    "Next payment due at",
    "Checkout fees",
];

/// Where a column stands, from 0.
fn at(head: &str) -> usize {
    HEADS.iter().position(|known| *known == head).unwrap()
}

/// One order: its first row, changed by `with` (a header and its cell), then a row for each further line.
fn order(name: &str, id: &str, with: &[(&str, &str)], more: &[(&str, &str)]) -> Vec<Vec<String>> {
    let first = [
        ("Name", name),
        ("Id", id),
        ("Created at", "2026-01-05 10:15:00 +0800"),
        ("Financial Status", "paid"),
        ("Currency", "SGD"),
        ("Subtotal", "109.00"),
        ("Shipping", "0.00"),
        ("Taxes", "9.00"),
        ("Total", "109.00"),
        ("Payment Method", "Shop Payments"),
        ("Lineitem sku", "BAG-1"),
        ("Lineitem quantity", "1"),
        ("Lineitem price", "109.00"),
        ("Lineitem discount", "0.00"),
        ("Lineitem taxable", "true"),
        ("Refunded Amount", "0.00"),
        ("Source", "web"),
        ("Location", "Bugis Junction"),
        ("Paid at", "2026-01-05 10:16:00 +0800"),
    ];
    let cell = |head: &str| {
        let given = with
            .iter()
            .chain(first.iter())
            .find(|(known, _)| *known == head);
        given.map_or(String::new(), |(_, value)| (*value).to_string())
    };
    let mut rows = vec![HEADS.iter().map(|head| cell(head)).collect::<Vec<_>>()];
    for (quantity, price) in more {
        rows.push(
            HEADS
                .iter()
                .map(|head| match *head {
                    "Name" => name.to_string(),
                    "Lineitem sku" => "BAG-1".into(),
                    "Lineitem quantity" => (*quantity).into(),
                    "Lineitem price" => (*price).into(),
                    "Lineitem taxable" => "true".into(),
                    _ => String::new(),
                })
                .collect(),
        );
    }
    rows
}

fn fixed() -> Value {
    json!({"source": "web", "location": "LOC-BUGIS", "tax_code": "SR", "method.shop-payments": "card"})
}

fn with(mut all: Value, more: Value) -> Value {
    for (key, value) in more.as_object().unwrap() {
        all[key] = value.clone();
    }
    all
}

async fn step(s: &Shop, actor: &str, command: &str, inputs: Value, key: &str) -> Reply {
    ledger_services::run_as(
        &s.g,
        &who(actor),
        command,
        &request(inputs),
        Some(key),
        false,
    )
    .await
}

fn answer(reply: &Reply) -> Value {
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap().clone()
}

/// A file uploaded as a kind; its digest is its rows'.
async fn uploaded(s: &Shop, kind: &str, heads: &[&str], rows: &[Vec<String>], key: &str) -> String {
    use sha2::{Digest, Sha512};
    let digest: String = Sha512::digest(serde_json::to_vec(rows).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let numbered: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(n, cells)| json!({"n": n + 1, "cells": cells}))
        .collect();
    let up = json!({"kind": kind, "file_name": "orders.csv", "file_digest": digest, "headers": heads,
                    "total_rows": rows.len(), "rows": numbered});
    answer(&step(s, "owner", "import.upload", up, &format!("{key}-up")).await)["batch"]
        .as_str()
        .unwrap()
        .into()
}

async fn mapped(s: &Shop, rows: &[Vec<String>], fixed: Value, key: &str) -> String {
    let batch = uploaded(s, "orders", &HEADS, rows, key).await;
    answer(
        &step(
            s,
            "owner",
            "import.map",
            json!({"batch": batch, "proposed": true, "fixed": fixed}),
            &format!("{key}-map"),
        )
        .await,
    );
    batch
}

/// A file brought in: its preview and what applying it did.
async fn brought(s: &Shop, rows: &[Vec<String>], fixed: Value, key: &str) -> (Value, Value) {
    let batch = mapped(s, rows, fixed, key).await;
    let seen = answer(
        &step(
            s,
            "owner",
            "import.preview",
            json!({"batch": batch}),
            &format!("{key}-pv"),
        )
        .await,
    );
    let done = answer(
        &step(
            s,
            "owner",
            "import.apply",
            json!({"batch": batch}),
            &format!("{key}-ap"),
        )
        .await,
    );
    (seen, done)
}

async fn count(s: &Shop, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql)
        .fetch_one(&s.db.owner)
        .await
        .unwrap()
}

async fn sales(s: &Shop) -> i64 {
    count(
        s,
        "select count(*) from kernel.document where doc_type = 'sale' and status = 'posted'",
    )
    .await
}

async fn asked(s: &Shop) -> i64 {
    count(
        s,
        "select count(*) from control.task where kind = 'flag' and status = 'open'",
    )
    .await
}

async fn on_hand(s: &Shop) -> i64 {
    count(s, "select sum(b.quantity_posted)::bigint from kernel.balance b join kernel.account a on a.business_id = b.business_id \
              and a.id = b.account_id where a.code = 'LOC-BUGIS'").await
}

async fn minor(s: &Shop, account: &str) -> i64 {
    sqlx::query_scalar("select coalesce(sum(b.amount_posted_minor), 0)::bigint from kernel.balance b join kernel.account a \
                        on a.business_id = b.business_id and a.id = b.account_id where a.code = $1")
        .bind(account).fetch_one(&s.db.owner).await.unwrap()
}

/// Three lines of 109.00.
fn three(name: &str, id: &str) -> Vec<Vec<String>> {
    order(
        name,
        id,
        &[
            ("Subtotal", "327.00"),
            ("Taxes", "27.00"),
            ("Total", "327.00"),
        ],
        &[("1", "109.00"), ("1", "109.00")],
    )
}

#[tokio::test]
async fn imp_015_an_order_of_three_rows() {
    let s = shop().await;
    let events = count(
        &s,
        "select count(*) from kernel.event where command = 'sale.record'",
    )
    .await;
    let (seen, done) = brought(&s, &three("#1042", "900001"), fixed(), "a").await;
    assert_eq!(seen["groups"], 1);
    assert_eq!(seen["rows"][0]["rows"], json!([1, 2, 3]));
    assert_eq!(seen["rows"][0]["outcome"], "would_be_done", "{seen}");
    assert_eq!(
        (&done["counts"]["applied"], &done["state"]),
        (&json!(3), &json!("applied")),
        "{done}"
    );
    assert_eq!(
        count(
            &s,
            "select count(*) from kernel.event where command = 'sale.record'"
        )
        .await
            - events,
        1
    );
    assert_eq!(count(&s, "select count(*) from kernel.document_line l join kernel.document d on d.business_id = l.business_id \
                          and d.id = l.document_id where d.doc_type = 'sale'").await, 3);
    assert_eq!(minor(&s, "GST-OUTPUT").await, -2_700);
}

#[tokio::test]
async fn imp_016_the_same_file_twice_then_an_overlap() {
    let s = shop().await;
    let monday = order("#1", "1", &[], &[]);
    brought(&s, &monday, fixed(), "a").await;
    let (_, again) = brought(&s, &monday, fixed(), "b").await;
    assert_eq!(again["counts"], json!({"done": 1}));
    let both = [monday, order("#2", "2", &[], &[])].concat();
    let (seen, done) = brought(&s, &both, fixed(), "c").await;
    assert_eq!(seen["rows"][0]["outcome"], "duplicate_of_record");
    assert_eq!(done["counts"], json!({"skipped": 1, "applied": 1}));
    assert_eq!(
        (sales(&s).await, done["state"].as_str()),
        (2, Some("applied"))
    );
}

/// The usual case of a first file: one order can't be booked, the shop puts it right, and applies the file again. What is done has no
/// cells any more (what stood in them went when it was booked), and is known by the name and the id it kept. The order that failed
/// was cancelled with a part given back, which a person is asked about: not before it is booked.
#[tokio::test]
async fn a_file_partly_applied_is_applied_again() {
    let s = shop().await;
    let rows = [
        three("#1", "1"),
        order(
            "#2",
            "2",
            &[
                ("Lineitem sku", "BAG-2"),
                ("Cancelled at", "2026-01-07 12:00:00 +0800"),
                ("Refunded Amount", "60.00"),
            ],
            &[],
        ),
        order("#3", "3", &[], &[]),
    ]
    .concat();
    let batch = mapped(&s, &rows, fixed(), "a").await;
    let page = json!({"batch": batch});
    answer(&step(&s, "owner", "import.preview", page.clone(), "a-pv").await);
    let done = answer(&step(&s, "owner", "import.apply", page.clone(), "a-ap").await);
    assert_eq!(done["counts"], json!({"applied": 4, "failed": 1}), "{done}");
    assert_eq!(done["state"], "partly_applied");
    let kept = "select count(*) from control.import_row where cells is not null";
    assert_eq!(count(&s, kept).await, 1, "what is booked has no cells");
    assert_eq!(
        asked(&s).await,
        0,
        "nobody is asked about what isn't booked"
    );
    let more =
        json!({"code": "BAG-B", "name": "Bag B", "kind": "good", "variants": [{"sku": "BAG-2"}]});
    ok(&s.g, "owner", "item.add", more, "bag-2").await;
    let goods = json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
                       "lines": [{"sku": "BAG-2", "quantity": "3", "unit_cost": "20.00"}]});
    ok(&s.g, "owner", "stock.receive", goods, "bag-2-in").await;
    let done = answer(&step(&s, "owner", "import.apply", page, "b-ap").await);
    assert_eq!(done["counts"], json!({"done": 4, "applied": 1}), "{done}");
    assert_eq!(done["groups"], 3, "{done}");
    let first = &done["rows"][0];
    assert_eq!(
        (&first["name"], &first["rows"]),
        (&json!("#1"), &json!([1, 2, 3])),
        "{done}"
    );
    assert_eq!(asked(&s).await, 1);
    assert_eq!(
        (sales(&s).await, done["state"].as_str()),
        (3, Some("applied"))
    );
}

/// An order the books refused is tried again, not answered with the old no: here the shelf was empty when the file came in, and the goods
/// came afterwards. By the same batch applied again, and by the same file brought in once more. A command sent by hand under its own key
/// goes on being refused as the first time.
#[tokio::test]
async fn an_order_refused_for_want_of_goods_is_tried_again() {
    let s = shop().await;
    let many = [
        ("Lineitem quantity", "60"),
        ("Subtotal", "6540.00"),
        ("Total", "6540.00"),
        ("Taxes", "540.00"),
    ];
    let rows = [
        order("#1", "1", &many, &[]),
        order("#2", "2", &many, &[]),
        order("#3", "3", &many, &[]),
    ]
    .concat();
    let batch = mapped(&s, &rows, fixed(), "a").await;
    let page = json!({"batch": batch});
    answer(&step(&s, "owner", "import.preview", page.clone(), "a-pv").await);
    let done = answer(&step(&s, "owner", "import.apply", page.clone(), "a-ap").await);
    assert_eq!(done["counts"], json!({"applied": 1, "failed": 2}), "{done}");
    assert_eq!(done["rows"][1]["rule"], "account.no-negative", "{done}");
    assert_eq!(
        count(&s, "select count(*) from control.refused_key").await,
        0,
        "no refusal of a row is kept"
    );
    // one that an earlier version kept isn't asked either
    let half = |digest: &str| digest[..32].to_string();
    let file = {
        use sha2::{Digest, Sha512};
        let digest = Sha512::digest(serde_json::to_vec(&rows).unwrap());
        half(
            &digest
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
        )
    };
    let old = json!({"key": format!("import:orders:{file}:{}:2", half(done["mapping_digest"].as_str().unwrap())),
                     "command": "sale.record", "inputs_digest": "0", "actor": "owner",
                     "refusal": {"code": "refused", "message": "the old no", "facts": {}, "retry": false}});
    sqlx::query("insert into control.refused_key (business_id, key, command, inputs_digest, actor, refusal) \
                 select b.id, $1 ->> 'key', $1 ->> 'command', $1 ->> 'inputs_digest', $1 ->> 'actor', $1 -> 'refusal' from foundation.business b")
        .bind(&old)
        .execute(&s.db.owner)
        .await
        .unwrap();
    let comes = |key: &'static str| {
        let goods = json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
                           "lines": [{"sku": "BAG-1", "quantity": "60", "unit_cost": "20.00"}]});
        let g = &s.g;
        async move { ok(g, "owner", "stock.receive", goods, key).await }
    };
    comes("more").await;
    let done = answer(&step(&s, "owner", "import.apply", page, "b-ap").await);
    assert_eq!(
        done["counts"],
        json!({"done": 1, "applied": 1, "failed": 1}),
        "{done}"
    );
    comes("and-more").await;
    let (_, done) = brought(&s, &rows, fixed(), "c").await;
    assert_eq!(done["counts"], json!({"done": 2, "applied": 1}), "{done}");
    assert_eq!((sales(&s).await, on_hand(&s).await), (3, 40));
    let by_hand = json!({"location": "LOC-BUGIS", "payments": [{"method": "card", "amount": "6540.00"}],
                         "lines": [{"sku": "BAG-1", "quantity": "60", "unit_price": "109.00", "tax_code": "SR"}]});
    refused(
        &run(
            &s.g,
            "owner",
            "sale.record",
            by_hand.clone(),
            "import:by:hand:1",
        )
        .await,
        "account.no-negative",
    );
    comes("still-more").await;
    refused(
        &run(&s.g, "owner", "sale.record", by_hand, "import:by:hand:1").await,
        "account.no-negative",
    );
}

/// An export holds the orders of weeks, most of them known. Each is found by itself, however many the shop has had: counted by the rows
/// the database reads, not by the time. Ten come through a file, a thousand more are laid beside them.
#[tokio::test]
async fn a_known_order_is_found_without_reading_the_others() {
    let s = shop().await;
    let known = 10;
    let rows: Vec<Vec<String>> = (1..=known)
        .flat_map(|n| order(&format!("#{n}"), &n.to_string(), &[], &[]))
        .collect();
    let (_, done) = brought(&s, &rows, fixed(), "a").await;
    assert_eq!(done["counts"], json!({"applied": known}), "{done}");
    let mut tx = s.db.owner.begin().await.unwrap();
    // laid by SQL, their lines after them
    sqlx::query("alter table kernel.document disable trigger document_has_lines")
        .execute(&mut *tx)
        .await
        .unwrap();
    for more in [
        "insert into kernel.document select (jsonb_populate_record(d, jsonb_build_object('id', uuidv7(), 'number', 'X-' || g, 'outside_ref', 'x-' || g))).* \
           from kernel.document d, generate_series(1, 1000) g where d.source = 'web' and d.outside_ref = '1'",
        "insert into mod_sales.platform_order (business_id, document_id, source, name) \
           select business_id, id, source, '#' || outside_ref from kernel.document where outside_ref like 'x-%'",
        "insert into kernel.document_line select (jsonb_populate_record(l, jsonb_build_object('document_id', x.id))).* \
           from kernel.document x, kernel.document d join kernel.document_line l on l.document_id = d.id \
          where x.outside_ref like 'x-%' and d.source = 'web' and d.outside_ref = '1'",
    ] {
        let laid = sqlx::query(more).execute(&mut *tx).await.unwrap();
        assert_eq!(laid.rows_affected(), 1000);
    }
    tx.commit().await.unwrap();
    // as the database does by itself when a table has grown
    sqlx::query("analyze").execute(&s.db.owner).await.unwrap();
    let mut read_for = Vec::new();
    for asked in ["refunded_minor", "shipped_on", "known"] {
        let orders: Vec<Value> = (1..=known)
            .map(|n| {
                let value = if asked == "shipped_on" {
                    json!("2026-01-06")
                } else {
                    json!(0)
                };
                let mut one =
                    json!({"id": n.to_string(), "name": format!("#{n}"), "total_minor": 10_900});
                if asked != "known" {
                    one[asked] = value;
                }
                one
            })
            .collect();
        let mut tx = s.db.owner.begin().await.unwrap();
        sqlx::query(
            "select set_config('ledger.business_id', id::text, true) from foundation.business",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        let read = "select coalesce(sum(coalesce(seq_tup_read, 0) + coalesce(idx_tup_fetch, 0)), 0)::bigint from pg_stat_xact_user_tables \
                    where (schemaname, relname) in (('kernel', 'document'), ('kernel', 'document_line'), ('kernel', 'document_link'), \
                          ('mod_sales', 'platform_order'), ('mod_sales', 'payout_transaction'))";
        let before: i64 = sqlx::query_scalar(read).fetch_one(&mut *tx).await.unwrap();
        // what is asked as a page is planned, and what is changed as it is applied
        let sql = if asked == "known" {
            "select mod_sales.orders_known($1)"
        } else {
            "select mod_sales.settle_orders($1)"
        };
        sqlx::query(sql)
            .bind(json!({"source": "web", "orders": orders}))
            .execute(&mut *tx)
            .await
            .unwrap();
        let after: i64 = sqlx::query_scalar(read).fetch_one(&mut *tx).await.unwrap();
        let each = (after - before) / known;
        read_for.push((asked, each));
    }
    assert!(
        read_for.iter().all(|(_, each)| *each <= 20),
        "rows read for each order of the file, with 1,010 in the books: {read_for:?}"
    );
}

/// A decision on a request, with its reason.
async fn decide(s: &Shop, actor: &str, command: &str, number: &Value, key: &str) -> Reply {
    let mut asked = request(json!({"request": number}));
    asked.reason = Some("looked at".into());
    s.g.run_as(&who(actor), command, &asked, Some(key), false)
        .await
}

/// An order that waited for somebody's yes, and whose request ended without a sale, is not said to wait for ever. Nobody decided in time, or
/// the shelf was empty when the yes came: it is asked again, and booked once. A no is a no, and says whose; so is what was taken back, and what
/// an erasure closed. By the same batch, and by the same file brought in once more.
#[tokio::test]
async fn an_order_whose_request_ended_is_asked_again_or_says_who_said_no() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "rule.set",
        json!({"code": "sale-by-file", "applies_to": "command:sale.record", "effect": "approval",
               "condition": "date < today", "roles": ["manager"]}),
        "rule",
    )
    .await;
    let many = [
        ("Lineitem quantity", "60"),
        ("Subtotal", "6540.00"),
        ("Total", "6540.00"),
        ("Taxes", "540.00"),
    ];
    let rows: Vec<Vec<String>> = (1..=6)
        .flat_map(|n| order(&format!("#{n}"), &n.to_string(), &many, &[]))
        .collect();
    let batch = mapped(&s, &rows, fixed(), "a").await;
    let page = json!({"batch": batch});
    answer(&step(&s, "owner", "import.preview", page.clone(), "a-pv").await);
    let done = answer(&step(&s, "max", "import.apply", page.clone(), "a-ap").await);
    assert_eq!(done["counts"], json!({"held": 6}), "{done}");
    let asked = |n: usize| done["rows"][n - 1]["request"].clone();
    // the first is approved; the second too, and there are 40 left for its 60
    let yes = decide(&s, "owner", "approval.approve", &asked(1), "yes-1").await;
    assert!(yes.is_ok(), "{yes:?}");
    refused(
        &decide(&s, "owner", "approval.approve", &asked(2), "yes-2").await,
        "account.no-negative",
    );
    // nobody looks at the third
    sqlx::query("update control.pending_command set expires_at = clock_timestamp() - interval '1 second' where number = $1")
        .bind(asked(3).as_str())
        .execute(&s.db.owner)
        .await
        .unwrap();
    assert_eq!(s.g.expire_due().await.unwrap(), 1);
    // the owner says no to the fourth, who asked takes the fifth back, and the sixth names somebody who is erased (0080)
    for (n, actor) in [(4, "owner"), (5, "max")] {
        let no = decide(&s, actor, "approval.reject", &asked(n), &format!("no-{n}")).await;
        assert!(no.is_ok(), "{no:?}");
    }
    sqlx::query(
        "update control.pending_command set status = 'refused', decided_at = clock_timestamp(), \
                        reason = 'the person it names was erased' where number = $1",
    )
    .bind(asked(6).as_str())
    .execute(&s.db.owner)
    .await
    .unwrap();
    ok(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
               "lines": [{"sku": "BAG-1", "quantity": "140", "unit_cost": "20.00"}]}),
        "more",
    )
    .await;

    let again = answer(&step(&s, "max", "import.apply", page.clone(), "b-ap").await);
    assert_eq!(
        again["counts"],
        json!({"done": 1, "held": 2, "skipped": 3}),
        "{again}"
    );
    let said = |n: usize| {
        again["rows"][n - 1]["reason"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    let number = |n: usize| asked(n).as_str().unwrap().to_string();
    assert_eq!(
        [said(4), said(5), said(6)],
        [
            format!("{} was rejected by owner: not brought in", number(4)),
            format!("{} was taken back by max: not brought in", number(5)),
            format!(
                "{} was closed, as the person it names was erased: not brought in",
                number(6)
            ),
        ]
    );
    let anew = |n: usize| again["rows"][n - 1]["request"].clone();
    for n in [2, 3] {
        assert_ne!(anew(n), asked(n), "a new request: {again}");
    }
    // they wait: applied once more nothing is asked a third time
    let waits = answer(&step(&s, "max", "import.apply", page.clone(), "c-ap").await);
    assert_eq!(
        [&waits["rows"][1]["request"], &waits["rows"][2]["request"]],
        [&anew(2), &anew(3)]
    );
    for n in [2, 3] {
        let yes = decide(
            &s,
            "owner",
            "approval.approve",
            &anew(n),
            &format!("yes-again-{n}"),
        )
        .await;
        assert!(yes.is_ok(), "{yes:?}");
    }
    assert_eq!((sales(&s).await, on_hand(&s).await), (3, 60));
    let last = answer(&step(&s, "max", "import.apply", page, "d-ap").await);
    assert_eq!(last["counts"], json!({"done": 3, "skipped": 3}), "{last}");
    assert_eq!(last["state"], "applied", "a no is an answer: {last}");
    // the same file as another batch, brought in by somebody else
    let (_, twice) = brought(&s, &rows, fixed(), "e").await;
    assert_eq!(twice["counts"], json!({"done": 3, "skipped": 3}), "{twice}");
    assert_eq!(sales(&s).await, 3);
    assert_eq!(
        count(&s, "select count(*) from control.pending_command").await,
        8,
        "six, and two of them once more"
    );
}

/// A page sent again under the key it had: what stood in a row's way is gone, so the row is booked, but the page's own record is the one of
/// before. The answer says so, and another key puts it right.
#[tokio::test]
async fn a_page_booked_under_its_old_key_says_that_its_record_is_old() {
    let s = shop().await;
    let many = [
        ("Lineitem quantity", "160"),
        ("Subtotal", "17440.00"),
        ("Total", "17440.00"),
        ("Taxes", "1440.00"),
    ];
    let batch = mapped(&s, &order("#1", "1", &many, &[]), fixed(), "a").await;
    let page = json!({"batch": batch});
    answer(&step(&s, "owner", "import.preview", page.clone(), "a-pv").await);
    let done = answer(&step(&s, "owner", "import.apply", page.clone(), "a-ap").await);
    assert_eq!(done["counts"], json!({"failed": 1}), "{done}");
    // sent again as it was, nothing has changed: nothing to say
    let same = answer(&step(&s, "owner", "import.apply", page.clone(), "a-ap").await);
    assert_eq!(same["warnings"], Value::Null, "{same}");
    ok(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
               "lines": [{"sku": "BAG-1", "quantity": "60", "unit_cost": "20.00"}]}),
        "more",
    )
    .await;
    let booked = answer(&step(&s, "owner", "import.apply", page.clone(), "a-ap").await);
    assert_eq!(
        (&booked["counts"], &booked["state"]),
        (&json!({"applied": 1}), &json!("partly_applied")),
        "{booked}"
    );
    let said = booked["warnings"][0].as_str().unwrap_or_default();
    assert!(said.contains("under another key"), "{booked}");
    // and once more under it: done by now, and its record is old still
    let after = answer(&step(&s, "owner", "import.apply", page.clone(), "a-ap").await);
    assert_eq!(after["counts"], json!({"done": 1}), "{after}");
    assert!(after["warnings"][0].is_string(), "{after}");
    let right = answer(&step(&s, "owner", "import.apply", page, "b-ap").await);
    assert_eq!(
        (&right["state"], &right["warnings"]),
        (&json!("applied"), &Value::Null),
        "{right}"
    );
}

/// The file has every buyer's name, address, phone and e-mail, and nobody asked for them. Once its orders are booked none of it is
/// anywhere in the database: every column of every table is searched.
#[tokio::test]
async fn nothing_of_the_buyers_stays() {
    let s = shop().await;
    let buyer = [
        ("Email", "wei.ling.buyer@example.test"),
        ("Billing Name", "Buyer Wei Ling"),
        ("Billing Street", "Blk 999 Nowhere Avenue 7"),
        ("Billing Phone", "+65 0000 4711"),
        ("Shipping Name", "Buyer Wei Ling"),
        ("Phone", "+65 0000 4711"),
        ("Notes", "leave it with the neighbour at 07-4711"),
    ];
    let rows = order("#1", "1", &buyer, &[]);
    let batch = mapped(&s, &rows, fixed(), "a").await;
    let tables: Vec<String> = sqlx::query_scalar(
        "select format('%I.%I', n.nspname, c.relname) from pg_class c join pg_namespace n on n.oid = c.relnamespace \
          where c.relkind in ('r', 'p') and n.nspname not in ('pg_catalog', 'information_schema') and n.nspname !~ '^pg_' order by 1",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert!(tables.len() > 60, "{} tables", tables.len());
    let held = async || {
        let mut found = Vec::new();
        for table in &tables {
            // no word a digest could hold by chance: four digits stand in one sooner or later
            for word in [
                "wei.ling",
                "Wei Ling",
                "Nowhere Avenue",
                "0000 4711",
                "neighbour",
            ] {
                let sql = format!("select count(*) from {table} t where strpos(t::text, $1) > 0");
                let rows: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
                    .bind(word)
                    .fetch_one(&s.db.owner)
                    .await
                    .unwrap();
                if rows > 0 {
                    found.push(format!("{table}: {word}"));
                }
            }
        }
        found
    };
    assert_eq!(
        held().await.len(),
        5,
        "while the file is open its rows are there, and only there"
    );
    let page = json!({"batch": batch});
    answer(&step(&s, "owner", "import.preview", page.clone(), "a-pv").await);
    let done = answer(&step(&s, "owner", "import.apply", page, "a-ap").await);
    assert_eq!(done["state"], "applied", "{done}");
    assert_eq!(held().await, Vec::<String>::new());
}

/// Which article an order's line is (section 31): three sizes on the shelf, BAG-S, BAG-M and BAG-L, and a file that says it in its own
/// ways. The columns given by hand, `Vendor` for the platform's id, as this platform's file has none.
async fn sizes(s: &Shop) {
    let bags = json!({"code": "SIZED", "name": "Sized bag", "kind": "good",
                      "variants": [{"sku": "BAG-S"}, {"sku": "BAG-M"}, {"sku": "BAG-L"}]});
    ok(&s.g, "owner", "item.add", bags, "sizes").await;
    for sku in ["BAG-S", "BAG-M", "BAG-L"] {
        let goods = json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
                           "lines": [{"sku": sku, "quantity": "50", "unit_cost": "20.00"}]});
        ok(&s.g, "owner", "stock.receive", goods, sku).await;
    }
}

fn said(name: &str, sku: &str, words: &str, their_id: &str) -> Vec<Vec<String>> {
    let with = [
        ("Lineitem sku", sku),
        ("Lineitem name", words),
        ("Vendor", their_id),
    ];
    order(name, name.trim_start_matches('#'), &with, &[])
}

/// A file mapped with the platform's id, and its preview.
async fn looked_at(s: &Shop, rows: &[Vec<String>], key: &str) -> (String, Value) {
    let batch = uploaded(s, "orders", &HEADS, rows, key).await;
    let columns = json!({(at("Vendor") + 1).to_string(): "item_id"});
    let map = json!({"batch": batch, "proposed": true, "fixed": fixed(), "columns": columns});
    answer(&step(s, "owner", "import.map", map, &format!("{key}-map")).await);
    let page = json!({"batch": batch});
    let seen = answer(&step(s, "owner", "import.preview", page, &format!("{key}-pv")).await);
    (batch, seen)
}

async fn is(s: &Shop, source: &str, theirs: &str, ours: &str, key: &str) -> Value {
    let map = json!({"source": source, "external_id": theirs, "type": "variant", "code": ours});
    ok(&s.g, "owner", "externalid.map", map, key).await
}

async fn sold(s: &Shop) -> Vec<(String, i64)> {
    sqlx::query_as(
        "select v.sku, sum(l.quantity)::bigint from kernel.document_line l join kernel.document d on d.id = l.document_id \
           join kernel.item_variant v on v.id = l.variant_id where d.doc_type = 'sale' group by v.sku order by v.sku",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_line_finds_its_article_by_id_by_sku_and_by_words() {
    let s = shop().await;
    sizes(&s).await;
    is(&s, "web", "V-77", "BAG-S", "m1").await;
    is(&s, "web.words", "Sized bag - L", "BAG-L", "m2").await;
    is(&s, "web.sku", "OLD-9", "BAG-M", "m3").await;
    let rows = [
        // the platform's id goes before the SKU, also one that is ours
        said("#1", "BAG-M", "", "V-77"),
        said("#2", "bag-m", "", ""),
        said("#3", "", "  Sized bag - L ", ""),
        said("#4", "old-9", "", ""),
    ]
    .concat();
    let (batch, seen) = looked_at(&s, &rows, "a").await;
    assert!(seen["unknown_items"].is_null(), "{seen}");
    answer(&step(&s, "owner", "import.apply", json!({"batch": batch}), "a-ap").await);
    let expected = [("BAG-L", 1), ("BAG-M", 2), ("BAG-S", 1)].map(|(sku, n)| (sku.to_string(), n));
    assert_eq!(sold(&s).await, expected);
}

/// One SKU for all sizes is a product's code, not an article's: also where we hold an article of that very name.
#[tokio::test]
async fn one_sku_for_three_sizes_is_no_article_s() {
    let s = shop().await;
    sizes(&s).await;
    let rows = [
        said("#1", "BAG-1", "Sized bag - S", ""),
        said("#2", "BAG-1", "Sized bag - M", ""),
        said("#3", "BAG-1", "Sized bag - M", ""),
    ]
    .concat();
    let (_, seen) = looked_at(&s, &rows, "a").await;
    let unknown = &seen["unknown_items"];
    assert_eq!(unknown["count"], 2, "{seen}");
    let first = &unknown["items"][0];
    assert_eq!(
        (&first["words"], &first["orders"], &first["several"]),
        (&json!("Sized bag - M"), &json!(2), &json!(true)),
        "{first}"
    );
    assert!(
        seen["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["outcome"] == "invalid"),
        "{seen}"
    );
    // the platform's ids say the same, whatever the words
    let rows = [
        said("#4", "BAG-1", "Sized bag", "V-1"),
        said("#5", "BAG-1", "Sized bag", "V-2"),
    ]
    .concat();
    let (_, seen) = looked_at(&s, &rows, "b").await;
    assert_eq!(seen["unknown_items"]["count"], 2, "{seen}");
    // and one thing under two SKUs' worth of orders is one: the SKU is ours
    let rows = [
        said("#6", "BAG-1", "Bag", ""),
        said("#7", "BAG-1", "Bag", ""),
    ]
    .concat();
    let (_, seen) = looked_at(&s, &rows, "c").await;
    assert!(seen["unknown_items"].is_null(), "{seen}");
}

/// Thirty orders of one bag nobody knows are one question; the others go on; answered once, the file is applied again.
#[tokio::test]
async fn an_unknown_article_is_asked_once_and_answered_once() {
    let s = shop().await;
    sizes(&s).await;
    let mut rows: Vec<Vec<String>> = (1..=30)
        .flat_map(|n| said(&format!("#{n}"), "", "Sized bag - S", ""))
        .collect();
    rows.extend(said("#31", "BAG-L", "", ""));
    let (batch, seen) = looked_at(&s, &rows, "a").await;
    let why = seen["rows"][0]["reason"].as_str().unwrap();
    assert!(
        why.contains("nobody has said yet which of your articles \"Sized bag - S\" is")
            && why.contains("tql import answer"),
        "{seen}"
    );
    let unknown = &seen["unknown_items"];
    assert_eq!(unknown["count"], 1, "{seen}");
    let one = &unknown["items"][0];
    assert_eq!(
        (&one["orders"], &one["units"]),
        (&json!(30), &json!("30")),
        "{one}"
    );
    assert_eq!(
        one["answer"],
        json!({"source": "web.words", "external_id": "Sized bag - S"})
    );
    let page = json!({"batch": batch});
    let done = answer(&step(&s, "owner", "import.apply", page.clone(), "a-ap").await);
    assert_eq!(
        done["counts"],
        json!({"failed": 30, "applied": 1}),
        "{done}"
    );
    // the answer is what the preview gave, with the article
    is(
        &s,
        one["answer"]["source"].as_str().unwrap(),
        one["answer"]["external_id"].as_str().unwrap(),
        "BAG-S",
        "m",
    )
    .await;
    let done = answer(&step(&s, "owner", "import.apply", page, "b-ap").await);
    assert_eq!(done["counts"], json!({"applied": 30, "done": 1}), "{done}");
    assert_eq!(
        sold(&s).await,
        [("BAG-L".to_string(), 1), ("BAG-S".to_string(), 30)]
    );
}

/// A wrong answer sells the wrong size: it is put right by who says so, for the orders to come; what was booked stays.
#[tokio::test]
async fn a_wrong_answer_is_put_right() {
    let s = shop().await;
    sizes(&s).await;
    is(&s, "web", "V-1", "BAG-S", "m1").await;
    let mut map =
        json!({"source": "web", "external_id": "V-1", "type": "variant", "code": "BAG-M"});
    let refused = run(&s.g, "owner", "externalid.map", map.clone(), "m2").await;
    assert!(error(&refused).message.contains("replace"), "{refused:?}");
    let (first, _) = looked_at(&s, &said("#1", "", "", "V-1"), "a").await;
    answer(&step(&s, "owner", "import.apply", json!({"batch": first}), "a-ap").await);
    map["replace"] = json!(true);
    let put_right = ok(&s.g, "owner", "externalid.map", map, "m3").await;
    assert_eq!(
        put_right["was"],
        json!({"type": "variant", "code": "BAG-S"})
    );
    let (second, _) = looked_at(&s, &said("#2", "", "", "V-1"), "b").await;
    answer(
        &step(
            &s,
            "owner",
            "import.apply",
            json!({"batch": second}),
            "b-ap",
        )
        .await,
    );
    assert_eq!(
        sold(&s).await,
        [("BAG-M".to_string(), 1), ("BAG-S".to_string(), 1)]
    );
}

/// BAG-1 is ours, and the platform's word for three sizes. Once the first of them is booked its row has no cells any more, and the next file
/// may hold one size alone: BAG-1 stays the word of several, and an answered size is found by its answer.
#[tokio::test]
async fn one_sku_for_all_sizes_stays_so() {
    let s = shop().await;
    sizes(&s).await;
    is(&s, "web.words", "BAG-1 | Sized bag - S", "BAG-S", "m1").await;
    let rows = [
        said("#1", "BAG-1", "Sized bag - S", ""),
        said("#2", "bag-1", "Sized bag - M", ""),
    ]
    .concat();
    let (batch, seen) = looked_at(&s, &rows, "a").await;
    let unknown = &seen["unknown_items"];
    assert_eq!(
        (&unknown["count"], &unknown["items"][0]["answer"]),
        (
            &json!(1),
            &json!({"source": "web.words", "external_id": "BAG-1 | Sized bag - M"})
        ),
        "{seen}"
    );
    let page = json!({"batch": batch});
    for key in ["a-1", "a-2"] {
        let done = answer(&step(&s, "owner", "import.apply", page.clone(), key).await);
        assert_eq!(done["counts"]["failed"], 1, "{key}: {done}");
    }
    assert_eq!(sold(&s).await, [("BAG-S".to_string(), 1)]);
    // the next day only M was sold
    let alone = said("#3", "BAG-1", "Sized bag - M", "");
    let (_, seen) = looked_at(&s, &alone, "b").await;
    assert_eq!(seen["unknown_items"]["count"], 1, "{seen}");
    is(&s, "web.words", "BAG-1 | Sized bag - M", "BAG-M", "m2").await;
    let (_, seen) = looked_at(&s, &alone, "c").await;
    assert!(seen["unknown_items"].is_null(), "{seen}");
    assert_eq!(seen["answers_used"]["items"][0]["ours"], "BAG-M", "{seen}");
}

/// Two products of one name have two SKUs, or two ids: an answer for one of them is none for the other, in this file and in the next.
#[tokio::test]
async fn two_products_of_one_name_are_two() {
    let s = shop().await;
    sizes(&s).await;
    let rows = [
        said("#1", "A-1", "Linen shirt", ""),
        said("#2", "B-1", "Linen shirt", ""),
    ]
    .concat();
    let (_, seen) = looked_at(&s, &rows, "a").await;
    let ids: Vec<&Value> = seen["unknown_items"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| &item["answer"]["external_id"])
        .collect();
    assert_eq!(ids, [&json!("A-1"), &json!("B-1")], "{seen}");
    // by ids: the first is answered and booked, and the second comes alone
    is(&s, "web", "V-1", "BAG-S", "m1").await;
    is(&s, "web.words", "Linen shirt", "BAG-S", "m2").await;
    let rows = [
        said("#3", "", "Linen shirt", "V-1"),
        said("#4", "", "Linen shirt", "V-2"),
    ]
    .concat();
    let (batch, seen) = looked_at(&s, &rows, "b").await;
    assert_eq!(seen["unknown_items"]["count"], 1, "{seen}");
    answer(&step(&s, "owner", "import.apply", json!({"batch": batch}), "b-ap").await);
    let (_, seen) = looked_at(&s, &said("#5", "", "Linen shirt", "V-2"), "c").await;
    assert_eq!(
        seen["unknown_items"]["items"][0]["answer"],
        json!({"source": "web", "external_id": "V-2"}),
        "{seen}"
    );
    // nothing tells them apart: the prices they were sold at stand beside the question
    let mut two = [
        said("#6", "", "Scarf", ""),
        order(
            "#7",
            "7",
            &[
                ("Lineitem sku", ""),
                ("Lineitem name", "Scarf"),
                ("Lineitem price", "39.00"),
            ],
            &[],
        ),
    ]
    .concat();
    two[1][at("Total")] = "39.00".into();
    let (_, seen) = looked_at(&s, &two, "d").await;
    assert_eq!(
        seen["unknown_items"]["items"][0]["prices"],
        json!(["109.00", "39.00"]),
        "{seen}"
    );
}

/// A mug with a name on it has one SKU and other words each time: said once that the SKU is one article, no wording asks any more.
#[tokio::test]
async fn one_sku_is_one_article_whatever_its_words() {
    let s = shop().await;
    sizes(&s).await;
    let rows = [
        said("#1", "BAG-L", "Bag for Anna", ""),
        said("#2", "BAG-L", "Bag for Ben", ""),
    ]
    .concat();
    let (_, seen) = looked_at(&s, &rows, "a").await;
    let one = &seen["unknown_items"]["items"][0];
    assert_eq!(
        (&one["several"], &one["or"]),
        (
            &json!(true),
            &json!({"source": "web.sku", "external_id": "BAG-L"})
        ),
        "{seen}"
    );
    is(&s, "web.sku", "BAG-L", "BAG-L", "m").await;
    let more = [rows, said("#3", "bag-l", "Bag for Cy", "")].concat();
    let (batch, seen) = looked_at(&s, &more, "b").await;
    assert!(seen["unknown_items"].is_null(), "{seen}");
    answer(&step(&s, "owner", "import.apply", json!({"batch": batch}), "b-ap").await);
    assert_eq!(sold(&s).await, [("BAG-L".to_string(), 3)]);
}

/// The export of the same days comes again after an answer was put right: nothing in it changed, so nobody is asked about orders that were
/// booked by the first answer. What was read by which answer stands beside the preview.
#[tokio::test]
async fn an_answer_put_right_asks_nobody_again() {
    let s = shop().await;
    sizes(&s).await;
    is(&s, "web.words", "Sized bag - S", "BAG-S", "m1").await;
    let rows = [
        said("#1", "", "Sized bag - S", ""),
        said("#2", "", "Sized\u{a0}bag  - S\t", ""),
    ]
    .concat();
    let (batch, seen) = looked_at(&s, &rows, "a").await;
    let used = &seen["answers_used"]["items"][0];
    assert_eq!(
        (&used["said"], &used["ours"], &used["orders"]),
        (&json!("Sized bag - S"), &json!("BAG-S"), &json!(2)),
        "{seen}"
    );
    answer(&step(&s, "owner", "import.apply", json!({"batch": batch}), "a-ap").await);
    let right = json!({"source": "web.words", "external_id": "Sized bag - S", "type": "variant", "code": "BAG-M", "replace": true});
    ok(&s.g, "owner", "externalid.map", right, "m2").await;
    let more = [rows, said("#3", "", "Sized bag - S", "")].concat();
    let (batch, seen) = looked_at(&s, &more, "b").await;
    assert!(
        seen["rows"][0]["note"]
            .as_str()
            .unwrap()
            .contains("stays as it was booked"),
        "{seen}"
    );
    answer(&step(&s, "owner", "import.apply", json!({"batch": batch}), "b-ap").await);
    assert_eq!(asked(&s).await, 0);
    assert_eq!(
        sold(&s).await,
        [("BAG-M".to_string(), 1), ("BAG-S".to_string(), 2)]
    );
}

/// Which article a word is sells it from then on. An agent answers what nobody has; an answer that stands is changed by a person's yes,
/// and never into another kind of thing.
#[tokio::test]
async fn an_agent_replaces_no_answer_alone() {
    let s = shop().await;
    sizes(&s).await;
    let helper = json!({"code": "helper", "kind": "agent", "for": "max"});
    ok(&s.g, "owner", "actor.add", helper, "ag").await;
    let role = json!({"actor": "helper", "role": "back-office-agent", "units": ["ROOT"]});
    ok(&s.g, "owner", "role.grant", role, "ag-role").await;
    let agent = Principal {
        actor: "helper".into(),
        kind: "agent".into(),
        on_behalf_of: Some("max".into()),
    };
    let map = async |code: &str, replace: bool, key: &str| {
        let inputs = json!({"source": "web", "external_id": "V-9", "type": "variant", "code": code, "replace": replace});
        s.g.run_as(&agent, "externalid.map", &request(inputs), Some(key), false)
            .await
    };
    assert!(map("BAG-L", false, "h1").await.is_ok());
    let waits = map("BAG-S", true, "h2").await;
    assert_eq!(error(&waits).code, ErrorCode::NeedsApproval, "{waits:?}");
    let party = json!({"source": "web", "external_id": "V-9", "type": "party", "code": "P-SUPPLY", "replace": true});
    refused(
        &run(&s.g, "max", "externalid.map", party, "h3").await,
        "externalid.other-kind",
    );
}

/// The words of a line may be a person's: who may not see the file's cells reads how many articles are asked about, and no word of them.
#[tokio::test]
async fn how_many_are_asked_is_no_secret() {
    let s = shop().await;
    for (n, (command, inputs)) in [
        (
            "role.add",
            json!({"code": "importer", "name": "Brings files in"}),
        ),
        (
            "permission.set",
            json!({"role": "importer", "resource": "group:master-data"}),
        ),
        ("actor.add", json!({"code": "ida", "kind": "person"})),
        (
            "role.grant",
            json!({"actor": "ida", "role": "importer", "units": ["ROOT"]}),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        ok(&s.g, "owner", command, inputs, &format!("ida-{n}")).await;
    }
    let batch = mapped(&s, &said("#1", "", "Mug for Wei Ling", ""), fixed(), "a").await;
    let page = json!({"batch": batch});
    let seen = answer(&step(&s, "ida", "import.preview", page.clone(), "ida").await);
    assert_eq!(seen["unknown_items"], json!({"count": 1}), "{seen}");
    // whoever may see it finds the same list before the apply and after one that left the row waiting
    answer(&step(&s, "owner", "import.preview", page.clone(), "own").await);
    answer(&step(&s, "owner", "import.apply", page.clone(), "own-ap").await);
    let read =
        s.g.read_as(&who("owner"), "import.describe", page.as_object().unwrap())
            .await;
    let file = read.result_value().unwrap_or_else(|| panic!("{read:?}"));
    assert_eq!(
        file["unknown_items"]["items"][0]["words"], "Mug for Wei Ling",
        "{file}"
    );
}

/// The platform's words never meet a shell: an answer names the few letters the list shows.
#[tokio::test]
async fn an_answer_by_its_letters() {
    let s = shop().await;
    sizes(&s).await;
    let mut service = support::Service::start(&s.db);
    service.credential = s.db.credential("owner").await;
    let words = "Shirt \"Kim\" $20\n- `S`";
    let rows = [said("#1", "", words, ""), said("#2", "", words, "")].concat();
    let batch = mapped(&s, &rows, fixed(), "a").await;
    let tql = |arguments: &[&str]| -> Value {
        let ran = Command::new(program("tql"))
            .args(arguments)
            .args(["--output", "json"])
            .env_clear()
            .env("LEDGER_URL", &service.url)
            .env("LEDGER_CREDENTIAL", &service.credential)
            .output()
            .unwrap();
        serde_json::from_slice(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"))
    };
    let seen = tql(&["import", "preview", "--batch", &batch]);
    let one = &seen["result"]["unknown_items"]["items"][0];
    assert_eq!(one["orders"], 2, "{seen}");
    let item = one["item"].as_str().unwrap();
    let answered = tql(&[
        "import", "answer", "--batch", &batch, "--item", item, "--code", "BAG-S",
    ]);
    assert_eq!(answered["result"]["code"], "BAG-S", "{answered}");
    let done = tql(&["import", "apply", "--batch", &batch]);
    assert_eq!(done["result"]["counts"], json!({"applied": 2}), "{done}");
    // the same letters put it right; others are nobody's
    let right = tql(&[
        "import", "answer", "--batch", &batch, "--item", "nothing1", "--code", "BAG-M",
    ]);
    assert!(
        right["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no item nothing1"),
        "{right}"
    );
}

/// The source is a word of the ledger's: the answers are kept under it.
#[tokio::test]
async fn a_source_is_one_word() {
    let s = shop().await;
    let batch = uploaded(&s, "orders", &HEADS, &order("#1", "1", &[], &[]), "a").await;
    let map = json!({"batch": batch, "proposed": true, "fixed": with(fixed(), json!({"source": "My shop"}))});
    let refused = invalid(&step(&s, "owner", "import.map", map, "a-map").await);
    assert!(refused.contains("one word"), "{refused}");
}

/// A mapping without any of the three says so before a row is read.
#[tokio::test]
async fn a_mapping_says_what_was_sold() {
    let s = shop().await;
    let batch = uploaded(&s, "orders", &HEADS, &order("#1", "1", &[], &[]), "a").await;
    let without = json!({(at("Lineitem sku") + 1).to_string(): "-", (at("Lineitem name") + 1).to_string(): "-"});
    let map = json!({"batch": batch, "proposed": true, "fixed": fixed(), "columns": without});
    let refused = invalid(&step(&s, "owner", "import.map", map, "a-map").await);
    assert!(refused.contains("item_words"), "{refused}");
}

/// A file ended with an order left undone: what was booked stays, counted by its rows, and ending it asks nobody and books nothing.
#[tokio::test]
async fn a_file_ended_asks_nobody() {
    let s = shop().await;
    // the order of three rows has its last one after the order that can't be booked
    let mut rows = three("#1", "1");
    let last = rows.pop().unwrap();
    rows.extend(order("#2", "2", &[("Lineitem sku", "BAG-2")], &[]));
    rows.push(last);
    let batch = mapped(&s, &rows, fixed(), "a").await;
    let page = json!({"batch": batch});
    answer(&step(&s, "owner", "import.preview", page.clone(), "a-pv").await);
    answer(&step(&s, "owner", "import.apply", page.clone(), "a-ap").await);
    let before = asked(&s).await;
    let ended = answer(&step(&s, "owner", "import.close", page, "a-end").await);
    assert_eq!(
        ended["counts"],
        json!({"applied": 3, "skipped": 0, "held": 0, "failed": 1}),
        "{ended}"
    );
    assert_eq!((sales(&s).await, asked(&s).await), (1, before));
    let kept = "select count(*) from control.import_row where cells is not null or outcome is null";
    assert_eq!(count(&s, kept).await, 0);
    let named = "select count(*) from control.import_row where outcome = 'applied' and key = '#1' and item is not distinct from '1'";
    assert_eq!(
        count(&s, named).await,
        1,
        "its id is on the order's first row"
    );
}

#[tokio::test]
async fn imp_017_cancelled_before_shipping_and_after() {
    let s = shop().await;
    let ship = [
        ("Subtotal", "109.00"),
        ("Shipping", "5.00"),
        ("Taxes", "9.41"),
        ("Total", "114.00"),
    ];
    let shipped = [
        ship.as_slice(),
        &[
            ("Fulfillment Status", "fulfilled"),
            ("Fulfilled at", "2026-01-06 09:00:00 +0800"),
        ],
    ]
    .concat();
    let first = [
        order("#1", "1", &ship, &[]),
        order("#2", "2", &shipped, &[]),
    ]
    .concat();
    let before = on_hand(&s).await;
    brought(&s, &first, fixed(), "a").await;
    assert_eq!(on_hand(&s).await, before - 2);
    assert_eq!(
        count(
            &s,
            "select count(*) from mod_sales.platform_order where shipped_on = '2026-01-06'"
        )
        .await,
        1
    );
    let cancelled = [
        ("Cancelled at", "2026-01-07 12:00:00 +0800"),
        ("Refunded Amount", "114.00"),
    ];
    let later = [
        order("#1", "1", &[&ship[..], &cancelled[..]].concat(), &[]),
        order("#2", "2", &[&shipped[..], &cancelled[..]].concat(), &[]),
    ]
    .concat();
    let (seen, done) = brought(&s, &later, fixed(), "b").await;
    assert_eq!(
        seen["rows"][0]["note"], "cancelled: refund of 114.00",
        "shipping goes back too: {seen}"
    );
    assert_eq!(done["counts"], json!({"applied": 2}), "{done}");
    assert_eq!(
        on_hand(&s).await,
        before - 1,
        "the one that was shipped is not on the shelf again"
    );
    for account in ["SALES", "GST-OUTPUT", "PLATFORM-CLEARING"] {
        assert_eq!(minor(&s, account).await, 0, "{account}");
    }
}

#[tokio::test]
async fn imp_018_a_fault_on_row_2() {
    let s = shop().await;
    let mut rows = three("#1", "1");
    rows[1][at("Lineitem quantity")] = "two".into();
    rows.extend(order("#2", "2", &[], &[]));
    let (seen, done) = brought(&s, &rows, fixed(), "a").await;
    assert_eq!(seen["rows"][0]["outcome"], "invalid");
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .starts_with("row 2: "),
        "{seen}"
    );
    assert_eq!(done["counts"], json!({"failed": 3, "applied": 1}));
    assert_eq!(
        (sales(&s).await, done["state"].as_str()),
        (1, Some("partly_applied"))
    );
}

#[tokio::test]
async fn a_mapping_refused() {
    let s = shop().await;
    let batch = uploaded(&s, "orders", &HEADS, &order("#1", "1", &[], &[]), "a").await;
    let map = async |more: Value, key: &str| {
        let reply = step(
            &s,
            "owner",
            "import.map",
            with(
                json!({"batch": batch, "proposed": true, "fixed": fixed()}),
                more,
            ),
            key,
        )
        .await;
        invalid(&reply)
    };
    assert!(
        map(json!({"on_duplicate": "update"}), "m1")
            .await
            .contains("takes skip"),
        "IMP-019"
    );
    let without = with(fixed(), json!({"prices_include_tax": "no"}));
    assert!(
        map(json!({"fixed": without}), "m2")
            .await
            .contains("with their tax in them")
    );
    assert!(map(json!({"columns": {(at("Source") + 1).to_string(): "source"}, "fixed": {"location": "LOC-BUGIS", "tax_code": "SR"}}), "m3").await.contains("one value for the whole file"));
    assert!(
        map(
            json!({"columns": {(at("Email") + 1).to_string(): "method.cash"}}),
            "m4"
        )
        .await
        .contains("one value for the whole file")
    );
}

/// Rows 1, 2 and 4 are one order, whoever sorted the sheet; and a page holds whole orders.
#[tokio::test]
async fn a_group_split_across_the_file() {
    let s = shop().await;
    let mut rows = three("#1", "1");
    rows.insert(2, order("#2", "2", &[], &[]).remove(0));
    let batch = mapped(&s, &rows, fixed(), "a").await;
    let page = async |after: i64, step_name: &str| {
        answer(
            &step(
                &s,
                "owner",
                step_name,
                json!({"batch": batch, "after": after, "limit": 2}),
                &format!("{step_name}-{after}"),
            )
            .await,
        )
    };
    let first = page(0, "import.preview").await;
    assert_eq!(
        (&first["rows"][0]["rows"], &first["groups"]),
        (&json!([1, 2, 4]), &json!(1)),
        "{first}"
    );
    let second = page(2, "import.preview").await;
    assert_eq!(second["rows"][0]["rows"], json!([3]));
    page(0, "import.apply").await;
    let last = page(2, "import.apply").await;
    assert_eq!(
        (last["state"].as_str(), sales(&s).await),
        (Some("applied"), 2)
    );
}

#[tokio::test]
async fn a_name_nobody_wrote_and_a_name_twice() {
    let s = shop().await;
    let two = [order("#1", "1", &[], &[]), order("#1", "2", &[], &[])].concat();
    let (seen, _) = brought(&s, &two, fixed(), "a").await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("two orders have the name #1"),
        "{seen}"
    );
    let (seen, _) = brought(&s, &order("", "3", &[], &[]), fixed(), "b").await;
    assert_eq!(
        (&seen["rows"][0]["outcome"], &seen["rows"][0]["field"]),
        (&json!("invalid"), &json!("order"))
    );
    assert_eq!(sales(&s).await, 0);
}

#[tokio::test]
async fn sim_022_an_order_that_does_not_add_up_is_asked_about_once() {
    let s = shop().await;
    let wrong = order(
        "#1",
        "1",
        &[("Total", "120.00"), ("Subtotal", "120.00")],
        &[],
    );
    let (seen, done) = brought(&s, &wrong, fixed(), "a").await;
    assert!(
        seen["rows"][0]["asks"]
            .as_str()
            .unwrap()
            .contains("doesn't add up"),
        "{seen}"
    );
    assert_eq!(
        (done["counts"].clone(), sales(&s).await, asked(&s).await),
        (json!({"failed": 1}), 0, 1)
    );
    // tomorrow's file has it too: nobody is asked twice, open or closed
    brought(
        &s,
        &[wrong.clone(), order("#2", "2", &[], &[])].concat(),
        fixed(),
        "b",
    )
    .await;
    assert_eq!(asked(&s).await, 1);
    let task: String = sqlx::query_scalar("select id::text from control.task where kind = 'flag'")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    ok(
        &s.g,
        "owner",
        "task.close",
        json!({"task": task, "note": "by hand"}),
        "close",
    )
    .await;
    brought(
        &s,
        &[wrong, order("#3", "3", &[], &[])].concat(),
        fixed(),
        "c",
    )
    .await;
    assert_eq!(asked(&s).await, 0);
    brought(
        &s,
        &order(
            "#1",
            "1",
            &[("Total", "130.00"), ("Subtotal", "130.00")],
            &[],
        ),
        fixed(),
        "d",
    )
    .await;
    assert_eq!(asked(&s).await, 1, "other figures are another question");
}

#[tokio::test]
async fn an_order_of_nothing() {
    let s = shop().await;
    let gift = order(
        "#1",
        "1",
        &[
            ("Subtotal", "0.00"),
            ("Taxes", "0.00"),
            ("Total", "0.00"),
            ("Lineitem discount", "109.00"),
        ],
        &[],
    );
    let (seen, _) = brought(&s, &gift, fixed(), "a").await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("a stock adjustment"),
        "{seen}"
    );
    assert_eq!((sales(&s).await, asked(&s).await), (0, 1));
}

#[tokio::test]
async fn the_tax_is_in_the_total_or_the_file_is_refused() {
    let s = shop().await;
    brought(&s, &order("#1", "1", &[], &[]), fixed(), "a").await;
    assert_eq!(
        (minor(&s, "SALES").await, minor(&s, "GST-OUTPUT").await),
        (-10_000, -900),
        "no discount is made of the tax"
    );
    let on_top = order(
        "#3",
        "3",
        &[("Subtotal", "100.00"), ("Lineitem price", "100.00")],
        &[],
    );
    let batch = mapped(
        &s,
        &[order("#2", "2", &[], &[]), on_top].concat(),
        fixed(),
        "b",
    )
    .await;
    // on the first page already, though the order is on the second
    let reply = step(
        &s,
        "owner",
        "import.preview",
        json!({"batch": batch, "limit": 1}),
        "b-pv",
    )
    .await;
    assert!(refused(&reply, "import.tax-on-top").message.contains("#3"));
    let free = order(
        "#4",
        "4",
        &[("Taxes", "0.00"), ("Lineitem taxable", "false")],
        &[],
    );
    brought(
        &s,
        &free,
        with(fixed(), json!({"untaxed_tax_code": "ES"})),
        "c",
    )
    .await;
    assert_eq!((sales(&s).await, minor(&s, "GST-OUTPUT").await), (2, -900));
}

#[tokio::test]
async fn sgp_008_the_platform_s_tax_is_booked() {
    let s = shop().await;
    brought(
        &s,
        &order("#1", "1", &[("Taxes", "9.01")], &[]),
        fixed(),
        "a",
    )
    .await;
    assert_eq!(
        (minor(&s, "GST-OUTPUT").await, asked(&s).await),
        (-901, 0),
        "a cent is rounding"
    );
    brought(
        &s,
        &order("#2", "2", &[("Taxes", "9.03")], &[]),
        fixed(),
        "b",
    )
    .await;
    assert_eq!(
        (minor(&s, "GST-OUTPUT").await, asked(&s).await),
        (-1_804, 1)
    );
    let line = json!([{"sku": "BAG-1", "quantity": "1", "unit_price": "109.00", "tax_code": "SR"}]);
    let counter = json!({"location": "LOC-BUGIS", "lines": line, "payments": [{"method": "cash", "amount": "109.00"}], "tax_stated": "9.00"});
    refused(
        &run(&s.g, "owner", "sale.record", counter, "c").await,
        "sale.tax-stated-needs-source",
    );
}

#[tokio::test]
async fn a_line_not_taxable_needs_its_own_code() {
    let s = shop().await;
    let rows = order(
        "#1",
        "1",
        &[("Taxes", "0.00"), ("Lineitem taxable", "false")],
        &[],
    );
    let (seen, _) = brought(&s, &rows, fixed(), "a").await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("untaxed_tax_code"),
        "{seen}"
    );
    assert_eq!(sales(&s).await, 0);
}

#[tokio::test]
async fn an_order_not_sold_yet_is_skipped() {
    let s = shop().await;
    let mut rows = Vec::new();
    for (n, word) in [
        "pending",
        "authorized",
        "partially_paid",
        "voided",
        "expired",
    ]
    .into_iter()
    .enumerate()
    {
        rows.extend(order(
            &format!("#{n}"),
            &format!("{n}"),
            &[("Financial Status", word)],
            &[],
        ));
    }
    let (seen, done) = brought(&s, &rows, fixed(), "a").await;
    assert_eq!(seen["rows"][0]["reason"], "not paid yet");
    assert_eq!(
        (&done["counts"], &done["state"]),
        (&json!({"skipped": 5}), &json!("applied")),
        "nothing is left to do: {done}"
    );
    let (seen, _) = brought(
        &s,
        &order("#0", "0", &[("Financial Status", "teapot")], &[]),
        fixed(),
        "b",
    )
    .await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("teapot")
    );
    brought(&s, &order("#0", "0", &[], &[]), fixed(), "c").await;
    assert_eq!(sales(&s).await, 1, "the export after the payment brings it");
}

#[tokio::test]
async fn what_the_file_can_t_say_is_a_fault() {
    let s = shop().await;
    for (n, (head, value, words)) in [
        ("Currency", "USD", "the order is in USD"),
        (
            "Payment Method",
            "Shop Payments + gift_card",
            "how much each",
        ),
        ("Payment Method", "Points", "no way to pay yet"),
        ("Created at", "2026-01-05 10:15:00", "with its offset"),
    ]
    .into_iter()
    .enumerate()
    {
        let (seen, _) = brought(
            &s,
            &order("#1", "1", &[(head, value)], &[]),
            fixed(),
            &format!("f{n}"),
        )
        .await;
        assert!(
            seen["rows"][0]["reason"].as_str().unwrap().contains(words),
            "{head} {value}: {seen}"
        );
        assert_eq!(
            seen["rows"][0]["header"], head,
            "by the file's own word for it"
        );
    }
    assert_eq!(sales(&s).await, 0);
}

/// Shipping is typed by whoever sells: a clerk who rings up most of a price as shipping gives it back alone, and no goods return. It
/// waits like any money given back for nothing; an honest shipping is under that bound.
#[tokio::test]
async fn shipping_is_no_way_round_the_goods() {
    let s = shop().await;
    let sale = |shipping: &str, paid: &str| {
        json!({"location": "LOC-BUGIS", "lines": [{"sku": "BAG-1", "quantity": "1", "unit_price": "30.00", "tax_code": "SR"}],
               "shipping": shipping, "shipping_tax_code": "SR", "payments": [{"method": "cash", "amount": paid}]})
    };
    let back = |of: &Value, amount: &str| json!({"of": of["document"], "lines": [{"line": 2}], "restock": false, "payments": [{"method": "cash", "amount": amount}]});
    let much = ok(&s.g, "ana", "sale.record", sale("79.00", "109.00"), "s1").await;
    let waits = run(&s.g, "ana", "refund.record", back(&much, "79.00"), "r1").await;
    assert_eq!(error(&waits).code, ErrorCode::NeedsApproval, "{waits:?}");
    let little = ok(&s.g, "ana", "sale.record", sale("5.00", "35.00"), "s2").await;
    ok(&s.g, "ana", "refund.record", back(&little, "5.00"), "r2").await;
}

/// The preview says of each order what the command would say to who records it by hand, and how many say so; the apply says it again.
/// A manager is warned of what a clerk has to ask for: in a file somebody else prepared this is where they read it.
#[tokio::test]
async fn a_file_warns_as_a_sale_by_hand_does() {
    let s = shop().await;
    let cheap = [
        ("Lineitem price", "10.90"),
        ("Subtotal", "10.90"),
        ("Taxes", "0.90"),
        ("Total", "10.90"),
    ];
    let untaxed = [("Taxes", "0.00")];
    let rows = [
        order("#1", "1", &cheap, &[]),
        order("#2", "2", &[], &[]),
        order("#3", "3", &untaxed, &[]),
        order("#4", "4", &cheap, &[]),
    ]
    .concat();
    let (seen, done) = brought(&s, &rows, fixed(), "a").await;
    let what = json!({"sale.record.under_cost": 2, "sale.record.tax_short": 1});
    for said in [&seen, &done] {
        assert_eq!(said["warned"], what, "{said}");
        let of = |n: usize| said["rows"][n]["warnings"][0]["message"].as_str();
        assert_eq!(of(0), Some("sold for 10.00 less than it cost"), "{said}");
        assert_eq!(of(1), None, "{said}");
        assert_eq!(
            of(2),
            Some("9.00 less tax is stated than its tax codes give"),
            "{said}"
        );
    }
    // whose work it is stands beside it
    assert_eq!(
        (&seen["uploaded_by"], &seen["mapped_by"]),
        (&json!("owner"), &json!("owner"))
    );
}

/// The file has each buyer's name, address, phone and e-mail, though it makes sales and no parties: who doesn't hold the class
/// `personal` is given no cell of it, and who does is written down.
#[tokio::test]
async fn the_buyers_in_a_file_are_personal() {
    let s = shop().await;
    let importer = [
        (
            "role.add",
            json!({"code": "importer", "name": "Brings files in"}),
        ),
        (
            "permission.set",
            json!({"role": "importer", "resource": "group:master-data"}),
        ),
        (
            "permission.set",
            json!({"role": "importer", "resource": "group:sales"}),
        ),
        ("actor.add", json!({"code": "ida", "kind": "person"})),
        (
            "role.grant",
            json!({"actor": "ida", "role": "importer", "units": ["ROOT"]}),
        ),
    ];
    for (n, (command, inputs)) in importer.into_iter().enumerate() {
        ok(&s.g, "owner", command, inputs, &format!("ida-{n}")).await;
    }
    // a word where a status should be is said in the reason
    let buyer = [
        ("Billing Name", "Buyer Wei Ling"),
        ("Financial Status", "Buyer Wei Ling"),
    ];
    let batch = mapped(&s, &order("#1", "1", &buyer, &[]), fixed(), "a").await;
    let logged = "select count(*) from control.access_log where what = 'read-personal' and subject like 'import %'";
    let before = count(&s, logged).await;
    let batched = json!({"batch": batch});
    let described = async |actor: &str| {
        let read =
            s.g.read_as(&who(actor), "import.describe", batched.as_object().unwrap())
                .await;
        read.result_value()
            .unwrap_or_else(|| panic!("{read:?}"))
            .clone()
    };
    let ida = described("ida").await;
    let hers = step(&s, "ida", "import.preview", batched.clone(), "ida-pv").await;
    assert!(
        !format!("{ida} {hers:?}").contains("Wei Ling"),
        "{ida} {hers:?}"
    );
    assert!(ida["note"].as_str().unwrap().contains("personal"), "{ida}");
    assert_eq!(count(&s, logged).await, before);
    let theirs = described("owner").await;
    assert!(theirs.to_string().contains("Wei Ling"), "{theirs}");
    let seen = answer(&step(&s, "owner", "import.preview", batched.clone(), "o-pv").await);
    assert!(seen["rows"][0]["reason"].is_string(), "{seen}");
    assert_eq!(count(&s, logged).await, before + 2);
}

/// A spreadsheet writes thirteen digits as `5.12E+12`, for every order alike: the first would be booked under that id, and the others
/// taken for it. The file is refused; and one id is one order's, in the file and in the books.
#[tokio::test]
async fn an_id_is_one_order_s() {
    let s = shop().await;
    let rounded = [
        order("#1", "5.12E+12", &[], &[]),
        order("#2", "5.12E+12", &[], &[]),
    ]
    .concat();
    let batch = mapped(&s, &rounded, fixed(), "a").await;
    let page = json!({"batch": batch});
    let refusal = refused(
        &step(&s, "owner", "import.preview", page, "a-pv").await,
        "import.rounded-ids",
    );
    assert!(
        refusal.message.contains("as the platform gave it"),
        "{refusal:?}"
    );
    let twice = [
        order("#1", "5120000000001", &[], &[]),
        order("#2", "5120000000001", &[], &[]),
        order("#3", "5120000000003", &[], &[]),
    ]
    .concat();
    let (seen, done) = brought(&s, &twice, fixed(), "b").await;
    for n in [0, 1] {
        assert!(
            seen["rows"][n]["reason"]
                .as_str()
                .unwrap()
                .contains("#1 and #2 have the id 5120000000001"),
            "{seen}"
        );
    }
    assert_eq!(done["counts"], json!({"failed": 2, "applied": 1}), "{done}");
    // the next file has the third order's id under another name: it isn't that order
    let (seen, done) = brought(&s, &order("#4", "5120000000003", &[], &[]), fixed(), "c").await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("is order #3's in the books"),
        "{seen}"
    );
    assert_eq!(
        (done["counts"].clone(), sales(&s).await),
        (json!({"failed": 1}), 1)
    );
}

/// A part given back without a cancellation: the sale stands at its whole, and the books would say nothing. A person is asked, of a new
/// order and of a known one, and not when the books have it.
#[tokio::test]
async fn a_part_given_back_is_asked_about() {
    let s = shop().await;
    let part = [
        ("Financial Status", "partially_refunded"),
        ("Refunded Amount", "30.00"),
    ];
    let (seen, done) = brought(&s, &order("#1", "1", &part, &[]), fixed(), "a").await;
    assert_eq!(done["counts"], json!({"applied": 1}), "{done}");
    let says = "Of order #1 30.00 of 109.00 was given back, and the books have 0.00";
    assert!(
        seen["rows"][0]["asks"].as_str().unwrap().contains(says),
        "{seen}"
    );
    assert_eq!(asked(&s).await, 1);
    // known without it, then given back
    brought(&s, &order("#2", "2", &[], &[]), fixed(), "b").await;
    assert_eq!(asked(&s).await, 1);
    let both = [order("#1", "1", &part, &[]), order("#2", "2", &part, &[])].concat();
    let (seen, done) = brought(&s, &both, fixed(), "c").await;
    assert_eq!(done["counts"], json!({"skipped": 2}), "{done}");
    assert_eq!(asked(&s).await, 2, "the first is not asked about again");
    // the books kept what the first file said, and this one says it again: it is the same money
    let says = seen["rows"][0]["asks"].as_str().unwrap();
    assert!(
        says.contains("30.00 was given back, the books have 0.00"),
        "{says}"
    );
    // recorded by hand: the next file finds it in the books
    let two = [("Lineitem quantity", "2"), ("Lineitem price", "54.50")];
    brought(&s, &order("#3", "3", &two, &[]), fixed(), "d").await;
    let number: String = sqlx::query_scalar(
        "select d.number from kernel.document d where d.outside_ref = '3' and d.doc_type = 'sale'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    let one = json!({"of": number, "lines": [{"sku": "BAG-1", "quantity": "1"}], "restock": true,
                     "payments": [{"method": "card", "amount": "54.50"}]});
    ok(&s.g, "owner", "refund.record", one, "by-hand").await;
    let later = [&two[..], &[("Refunded Amount", "54.50")][..]].concat();
    brought(&s, &order("#3", "3", &later, &[]), fixed(), "e").await;
    assert_eq!(asked(&s).await, 2, "the books have it");
    // and in the export after that it stands once more
    let next = [order("#3", "3", &later, &[]), order("#5", "5", &[], &[])].concat();
    let (seen, _) = brought(&s, &next, fixed(), "e-next").await;
    assert!(seen["rows"][0]["asks"].is_null(), "not twice: {seen}");
    assert_eq!(asked(&s).await, 2, "nor is anybody asked");
    // a file that can't say it is refused, unless somebody says that there is none
    let rows = order("#4", "4", &[], &[]);
    let batch = uploaded(&s, "orders", &HEADS, &rows, "f").await;
    let out = json!({(at("Refunded Amount") + 1).to_string(): "-", (at("Cancelled at") + 1).to_string(): "-"});
    let without = json!({"batch": batch, "proposed": true, "fixed": fixed(), "columns": out});
    assert!(
        invalid(&step(&s, "owner", "import.map", without.clone(), "f-1").await)
            .contains("refunded")
    );
    let said = with(
        without,
        json!({"fixed": with(fixed(), json!({"refunded": "0"}))}),
    );
    answer(&step(&s, "owner", "import.map", said, "f-2").await);
}

/// A manager of one shop brings in a file with an order of the other: that there is a question they may know, its number and figures not.
#[tokio::test]
async fn an_order_of_another_shop_is_not_read_out() {
    let s = shop().await;
    let place =
        json!({"code": "LOC-ORCHARD", "name": "Orchard", "kind": "shop", "unit": "SHOP-ORCHARD"});
    ok(&s.g, "owner", "location.add", place, "l-orchard").await;
    let goods = json!({"location": "LOC-ORCHARD", "supplier": "P-SUPPLY", "lines": [{"sku": "BAG-1", "quantity": "5", "unit_cost": "20.00"}]});
    ok(&s.g, "owner", "stock.receive", goods, "r-orchard").await;
    brought(
        &s,
        &order("#1", "1", &[], &[]),
        with(fixed(), json!({"location": "LOC-ORCHARD"})),
        "a",
    )
    .await;
    let part = order("#1", "1", &[("Refunded Amount", "30.00")], &[]);
    let batch = mapped(&s, &part, fixed(), "b").await;
    let page = json!({"batch": batch});
    let theirs = answer(&step(&s, "mia", "import.preview", page.clone(), "b-mia").await);
    let asks = theirs["rows"][0]["asks"].as_str().unwrap();
    assert!(asks.contains("who sees its shop is asked"), "{theirs}");
    for never in ["30.00", "S-0"] {
        assert!(
            !theirs["rows"][0].to_string().contains(never),
            "{never}: {theirs}"
        );
    }
    let owners = answer(&step(&s, "owner", "import.preview", page, "b-owner").await);
    assert!(
        owners["rows"][0]["asks"]
            .as_str()
            .unwrap()
            .contains("30.00 was given back"),
        "{owners}"
    );
}

/// At the counter nobody's customer was told another tax: too little of it is a price without its tax, and waits.
#[tokio::test]
async fn a_tax_typed_too_low_waits() {
    let s = shop().await;
    let sale = |tax: &str, id: &str| {
        json!({"location": "LOC-BUGIS", "source": "web", "outside_ref": id, "tax_stated": tax,
               "lines": [{"sku": "BAG-1", "quantity": "1", "unit_price": "109.00", "tax_code": "SR"}],
               "payments": [{"method": "cash", "amount": "109.00"}]})
    };
    // to the cent, and a cent under it
    ok(&s.g, "ana", "sale.record", sale("9.00", "1"), "s1").await;
    ok(&s.g, "ana", "sale.record", sale("8.99", "2"), "s2").await;
    for (n, tax) in ["8.98", "0.00"].into_iter().enumerate() {
        let waits = run(
            &s.g,
            "ana",
            "sale.record",
            sale(tax, &format!("x{n}")),
            &format!("x{n}"),
        )
        .await;
        assert_eq!(error(&waits).code, ErrorCode::NeedsApproval, "{waits:?}");
    }
    assert!(
        error(&run(&s.g, "ana", "sale.record", sale("0.00", "y"), "y").await)
            .message
            .contains("9.00 less tax is stated than its tax codes give")
    );
    let manager = run(&s.g, "max", "sale.record", sale("0.00", "z"), "z").await;
    assert!(
        manager.is_ok() && !manager.warnings().is_empty(),
        "{manager:?}"
    );
}

#[tokio::test]
async fn shipping_is_a_line_of_its_own_and_goes_back_whole() {
    let s = shop().await;
    ok(&s.g, "owner", "account.add", json!({"code": "SHIPPING", "name": "Shipping", "kind": "money", "currency": "SGD", "allow_negative": true}), "acc").await;
    setting(&s.g, "sales.shipping_account", "SHIPPING").await;
    let sale = json!({"location": "LOC-BUGIS", "lines": [{"sku": "BAG-1", "quantity": "2", "unit_price": "109.00", "tax_code": "SR"}],
                      "shipping": "5.45", "shipping_tax_code": "SR", "order_discount": "10.00",
                      "payments": [{"method": "cash", "amount": "213.45"}]});
    let sold = ok(&s.g, "owner", "sale.record", sale, "s").await;
    assert_eq!(
        minor(&s, "SHIPPING").await,
        -500,
        "the discount takes nothing off it"
    );
    let back = |lines: Value, amount: &str| json!({"of": sold["document"], "lines": lines, "restock": true, "payments": [{"method": "cash", "amount": amount}]});
    refused(
        &run(
            &s.g,
            "owner",
            "refund.record",
            back(json!([{"line": 2, "quantity": "0.5"}]), "2.73"),
            "r1",
        )
        .await,
        "refund.charge-whole",
    );
    ok(
        &s.g,
        "owner",
        "refund.record",
        back(json!([{"line": 2}]), "5.45"),
        "r2",
    )
    .await;
    assert_eq!((minor(&s, "SHIPPING").await, on_hand(&s).await), (0, 98));
    refused(
        &run(
            &s.g,
            "owner",
            "refund.record",
            back(json!([{"line": 2}]), "5.45"),
            "r3",
        )
        .await,
        "refund.over",
    );
    let rest = ok(
        &s.g,
        "owner",
        "refund.record",
        back(json!([{"sku": "BAG-1", "quantity": "2"}]), "208.00"),
        "r4",
    )
    .await;
    assert_eq!(
        (
            rest["left_minor"].as_i64(),
            minor(&s, "SALES").await,
            minor(&s, "GST-OUTPUT").await
        ),
        (Some(0), 0, 0)
    );
}

#[tokio::test]
async fn a_reversed_order_stays_out_until_it_is_asked_for() {
    let s = shop().await;
    let monday = order("#1", "1", &[], &[]);
    let (_, done) = brought(&s, &monday, fixed(), "a").await;
    assert_eq!(done["counts"], json!({"applied": 1}));
    let key: String = sqlx::query_scalar(
        "select idempotency_key from kernel.event where command = 'sale.record'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    ok(&s.g, "owner", "event.reverse", json!({"event": key}), "rev").await;
    let (seen, _) = brought(&s, &monday, fixed(), "b").await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("S-000001 was reversed"),
        "the same file says so: {seen}"
    );
    let more = [monday, order("#2", "2", &[], &[])].concat();
    let (_, done) = brought(&s, &more, fixed(), "c").await;
    assert_eq!(
        (done["counts"].clone(), sales(&s).await),
        (json!({"skipped": 1, "applied": 1}), 1)
    );
    let sale = |again: Value| {
        with(
            json!({"location": "LOC-BUGIS", "source": "web", "outside_ref": "1", "order_name": "#1",
        "lines": [{"sku": "BAG-1", "quantity": "1", "unit_price": "109.00", "tax_code": "SR"}],
        "payments": [{"method": "card", "amount": "109.00"}]}),
            again,
        )
    };
    let e = refused(
        &run(&s.g, "owner", "sale.record", sale(json!({})), "s1").await,
        "document.outside-ref-undone",
    );
    assert!(e.message.contains("again S-000001"), "{}", e.message);
    assert!(
        invalid(
            &run(
                &s.g,
                "owner",
                "sale.record",
                sale(json!({"again": "S-000002"})),
                "s2"
            )
            .await
        )
        .contains("not the document")
    );
    let (_, done) = brought(&s, &more, with(fixed(), json!({"reversed": "again"})), "d").await;
    assert_eq!(
        (done["counts"].clone(), sales(&s).await),
        (json!({"applied": 1, "skipped": 1}), 2),
        "one stands"
    );
    refused(
        &run(
            &s.g,
            "owner",
            "sale.record",
            sale(json!({"again": "S-000003"})),
            "s3",
        )
        .await,
        "document.outside-ref-taken",
    );
    // and its name finds the one that stands
    let paid = ok(
        &s.g,
        "owner",
        "payout.record",
        json!({"reference": "P1", "paid_on": "2026-01-10", "source": "web", "net": "106.00",
        "transactions": [{"kind": "charge", "order": "1", "amount": "109.00", "fee": "3.00"}]}),
        "p1",
    )
    .await;
    assert_eq!(paid["unmatched"], json!([]));
    assert_eq!(count(&s, "select count(*) from mod_sales.payout_transaction t join kernel.document d on d.business_id = t.business_id \
                          and d.id = t.order_document_id where d.number = 'S-000003'").await, 1);
}

/// A payout names an order by its name, with or without the sign; never by a long id it doesn't have.
#[tokio::test]
async fn the_name_finds_the_order() {
    let s = shop().await;
    brought(
        &s,
        &[
            order("#1042", "900001", &[], &[]),
            order("#1043", "900002", &[], &[]),
        ]
        .concat(),
        fixed(),
        "a",
    )
    .await;
    let row =
        |order: &str| json!({"kind": "charge", "order": order, "amount": "109.00", "fee": "0.00"});
    let paid = ok(
        &s.g,
        "owner",
        "payout.record",
        json!({"reference": "P1", "paid_on": "2026-01-10", "source": "web", "net": "327.00",
        "transactions": [row("#1042"), row("1043"), row("#77")]}),
        "p",
    )
    .await;
    assert_eq!(paid["unmatched"], json!(["#77"]));
    let twice = json!({"location": "LOC-BUGIS", "source": "web", "outside_ref": "900003", "order_name": "1042",
        "lines": [{"sku": "BAG-1", "quantity": "1", "unit_price": "109.00", "tax_code": "SR"}], "payments": [{"method": "card", "amount": "109.00"}]});
    refused(
        &run(&s.g, "owner", "sale.record", twice.clone(), "n1").await,
        "sale.order-name-taken",
    );
    ok(
        &s.g,
        "owner",
        "sale.record",
        with(twice, json!({"source": "market"})),
        "n2",
    )
    .await;
}

#[tokio::test]
async fn a_payout_and_a_delivery_again() {
    let s = shop().await;
    brought(&s, &order("#1", "1", &[], &[]), fixed(), "a").await;
    let payout = |more: Value| {
        with(
            json!({"reference": "P1", "paid_on": "2026-01-10", "source": "web", "net": "109.00",
        "transactions": [{"kind": "charge", "order": "#1", "amount": "109.00", "fee": "0.00"}]}),
            more,
        )
    };
    ok(&s.g, "owner", "payout.record", payout(json!({})), "p1").await;
    ok(
        &s.g,
        "owner",
        "event.reverse",
        json!({"event": "p1"}),
        "p1-rev",
    )
    .await;
    refused(
        &run(&s.g, "owner", "payout.record", payout(json!({})), "p2").await,
        "document.outside-ref-undone",
    );
    ok(
        &s.g,
        "owner",
        "payout.record",
        payout(json!({"again": "PO-000001"})),
        "p3",
    )
    .await;
    refused(
        &run(
            &s.g,
            "owner",
            "payout.record",
            payout(json!({"again": "PO-000001"})),
            "p4",
        )
        .await,
        "payout.duplicate",
    );
    let note = |more: Value| {
        with(
            json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY", "delivery_ref": "DN-1",
        "lines": [{"sku": "BAG-1", "quantity": "1", "unit_cost": "20.00"}]}),
            more,
        )
    };
    let first = ok(&s.g, "owner", "stock.receive", note(json!({})), "d1").await;
    ok(
        &s.g,
        "owner",
        "event.reverse",
        json!({"event": "d1"}),
        "d1-rev",
    )
    .await;
    refused(
        &run(&s.g, "owner", "stock.receive", note(json!({})), "d2").await,
        "document.outside-ref-undone",
    );
    ok(
        &s.g,
        "owner",
        "stock.receive",
        note(json!({"again": first["document"]})),
        "d3",
    )
    .await;
}

/// Another total, or other goods at the same total: a person is asked, once, and the books stay as they are.
#[tokio::test]
async fn a_changed_order_is_asked_about_once() {
    let s = shop().await;
    brought(
        &s,
        &[order("#1", "1", &[], &[]), order("#2", "2", &[], &[])].concat(),
        fixed(),
        "a",
    )
    .await;
    let changed = order(
        "#1",
        "1",
        &[("Subtotal", "99.00"), ("Total", "99.00"), ("Taxes", "8.17")],
        &[],
    );
    let (seen, done) = brought(&s, &changed, fixed(), "b").await;
    assert_eq!(seen["rows"][0]["note"], "changed in the export: not booked");
    assert!(
        seen["rows"][0]["asks"]
            .as_str()
            .unwrap()
            .contains("at 109.00, the export has 1 BAG-1 at 99.00"),
        "{seen}"
    );
    assert_eq!(
        (
            done["counts"].clone(),
            minor(&s, "SALES").await,
            asked(&s).await
        ),
        (json!({"skipped": 1}), -20_000, 1)
    );
    let swapped = order(
        "#2",
        "2",
        &[("Lineitem quantity", "2"), ("Lineitem price", "54.50")],
        &[],
    );
    let both = [changed, swapped].concat();
    let (seen, _) = brought(&s, &both, fixed(), "c").await;
    assert!(
        seen["rows"][1]["asks"]
            .as_str()
            .unwrap()
            .contains("has 1 BAG-1 at 109.00, the export has 2 BAG-1"),
        "{seen}"
    );
    assert_eq!(asked(&s).await, 2, "the first is not asked about again");
}

/// A shop may cancel and keep the money, or a part of it: the file says what was given back, and only the whole is booked.
#[tokio::test]
async fn cancelled_is_not_given_back() {
    let s = shop().await;
    brought(
        &s,
        &[order("#1", "1", &[], &[]), order("#2", "2", &[], &[])].concat(),
        fixed(),
        "a",
    )
    .await;
    let off = |back: &'static str| {
        [
            ("Cancelled at", "2026-01-07 12:00:00 +0800"),
            ("Refunded Amount", back),
        ]
    };
    let later = [
        order("#1", "1", &off("0.00"), &[]),
        order("#2", "2", &off("60.00"), &[]),
    ]
    .concat();
    let (seen, done) = brought(&s, &later, fixed(), "b").await;
    assert!(
        seen["rows"][1]["asks"]
            .as_str()
            .unwrap()
            .contains("60.00 was given back, the books have 0.00"),
        "{seen}"
    );
    assert_eq!(
        (
            done["counts"].clone(),
            minor(&s, "PLATFORM-CLEARING").await,
            asked(&s).await
        ),
        (json!({"skipped": 2}), 21_800, 2)
    );
    let batch = uploaded(&s, "orders", &HEADS, &later, "c").await;
    let without = json!({"batch": batch, "proposed": true, "fixed": fixed(), "columns": {(at("Refunded Amount") + 1).to_string(): "-"}});
    assert!(invalid(&step(&s, "owner", "import.map", without, "c-map").await).contains("refunded"));
}

#[tokio::test]
async fn cancelled_before_it_came_in() {
    let s = shop().await;
    let off = [
        ("Cancelled at", "2026-01-07 12:00:00 +0800"),
        ("Refunded Amount", "109.00"),
        ("Financial Status", "refunded"),
    ];
    let sent = [&off[..], &[("Fulfillment Status", "fulfilled")]].concat();
    let rows = [order("#1", "1", &off, &[]), order("#2", "2", &sent, &[])].concat();
    let (seen, done) = brought(&s, &rows, fixed(), "a").await;
    assert_eq!(
        seen["rows"][0]["reason"],
        "cancelled before it came in: nothing to book"
    );
    assert!(seen["rows"][1]["asks"].is_string(), "{seen}");
    assert_eq!(
        (done["counts"].clone(), sales(&s).await, asked(&s).await),
        (json!({"skipped": 1, "applied": 1}), 1, 1)
    );
}

/// A business that isn't registered has no tax to prove its totals by: they must add up all the same.
#[tokio::test]
async fn an_order_without_tax_adds_up_too() {
    let s = shop().await;
    let gap = order("#1", "1", &[("Taxes", "0.00"), ("Total", "100.00")], &[]);
    let (_, done) = brought(&s, &gap, with(fixed(), json!({"tax_code": "ES"})), "a").await;
    assert_eq!(
        (done["counts"].clone(), sales(&s).await, asked(&s).await),
        (json!({"failed": 1}), 0, 1)
    );
}

#[tokio::test]
async fn the_day_it_was_paid() {
    let s = shop().await;
    let late = order(
        "#1",
        "1",
        &[
            ("Created at", "2025-12-30 10:00:00 +0800"),
            ("Paid at", "2026-01-03 10:00:00 +0800"),
        ],
        &[],
    );
    let never = order(
        "#2",
        "2",
        &[("Created at", "2025-12-30 10:00:00 +0800"), ("Paid at", "")],
        &[],
    );
    brought(&s, &[late, never].concat(), fixed(), "a").await;
    let days: Vec<String> = sqlx::query_scalar(
        "select (effective_at at time zone 'Asia/Singapore')::date::text from kernel.document \
                                                where doc_type = 'sale' order by outside_ref",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(days, ["2026-01-03", "2025-12-30"]);
}

/// Yesterday's source typed another way books nothing twice; another platform's order of the same number is another order.
#[tokio::test]
async fn the_source_typed_differently() {
    let s = shop().await;
    let rows = order("#1", "1", &[], &[]);
    brought(&s, &rows, fixed(), "a").await;
    let (seen, _) = brought(
        &s,
        &rows,
        with(fixed(), json!({"source": "web-export"})),
        "b",
    )
    .await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("S-000001 is this order already, from web"),
        "{seen}"
    );
    let other = order(
        "#1",
        "1",
        &[
            ("Subtotal", "218.00"),
            ("Total", "218.00"),
            ("Taxes", "18.00"),
            ("Lineitem quantity", "2"),
        ],
        &[],
    );
    brought(&s, &other, with(fixed(), json!({"source": "market"})), "c").await;
    assert_eq!(sales(&s).await, 2);
    // one platform's parcel is not the other's: both call an order 1
    let sent = [
        ("Fulfillment Status", "fulfilled"),
        ("Fulfilled at", "2026-01-06 09:00:00 +0800"),
    ];
    brought(&s, &order("#1", "1", &sent, &[]), fixed(), "d").await;
    let on_their_way: Vec<String> = sqlx::query_scalar(
        "select source from mod_sales.platform_order where shipped_on is not null",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(on_their_way, ["web"]);
}

#[tokio::test]
async fn an_order_sent_abroad() {
    let s = shop().await;
    let rows = order(
        "#1",
        "1",
        &[
            ("Taxes", "0.00"),
            ("Subtotal", "109.00"),
            ("Shipping", "20.00"),
            ("Total", "129.00"),
        ],
        &[],
    );
    brought(
        &s,
        &rows,
        with(fixed(), json!({"export_tax_code": "ZR"})),
        "a",
    )
    .await;
    assert_eq!(
        (
            minor(&s, "SALES").await,
            minor(&s, "GST-OUTPUT").await,
            asked(&s).await
        ),
        (-12_900, 0, 0)
    );
    brought(
        &s,
        &order("#2", "2", &[("Taxes", "0.00")], &[]),
        fixed(),
        "b",
    )
    .await;
    assert_eq!(
        asked(&s).await,
        1,
        "without that code its tax is a question"
    );
}

/// The key of an order's command names its kind, so one file mapped alike under two kinds is not done under the second. The
/// kinds there were before keep their keys: a file applied before an upgrade is still a replay after it.
#[tokio::test]
async fn an_order_s_key_names_its_kind() {
    let s = shop().await;
    brought(&s, &three("#1042", "900001"), fixed(), "a").await;
    let heads = ["code", "name", "kind"];
    let people = vec![vec![
        "C-0001".to_owned(),
        "Aisha".to_owned(),
        "person".to_owned(),
    ]];
    let batch = uploaded(&s, "parties", &heads, &people, "p").await;
    for (command, more) in [
        (
            "import.map",
            json!({"proposed": true, "fixed": {"roles": "customer"}}),
        ),
        ("import.preview", json!({})),
        ("import.apply", json!({})),
    ] {
        let inputs = with(json!({"batch": batch}), more);
        answer(&step(&s, "owner", command, inputs, &format!("p-{command}")).await);
    }
    let named = |command: &str, form: &str| {
        format!(
            "select count(*) from kernel.event where command = '{command}' and idempotency_key ~ '{form}'"
        )
    };
    for (command, form) in [
        ("sale.record", "^import:orders:[0-9a-f]{32}:[0-9a-f]{32}:1$"),
        ("party.add", "^import:[0-9a-f]{32}:[0-9a-f]{32}:1$"),
    ] {
        let found: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(named(command, form)))
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
        assert_eq!(found, 1, "{command}");
    }
}

/// Each order is of another day: an agent looks at the file, and a person applies it.
#[tokio::test]
async fn an_agent_s_daily_file_waits_for_a_person() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "actor.add",
        json!({"code": "helper", "kind": "agent", "for": "max"}),
        "ag",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "role.grant",
        json!({"actor": "helper", "role": "back-office-agent", "units": ["ROOT"]}),
        "ag-role",
    )
    .await;
    let batch = mapped(&s, &order("#1", "1", &[], &[]), fixed(), "a").await;
    let agent = Principal {
        actor: "helper".into(),
        kind: "agent".into(),
        on_behalf_of: Some("max".into()),
    };
    let ask = async |command: &str| {
        ledger_services::run_as(
            &s.g,
            &agent,
            command,
            &request(json!({"batch": batch})),
            Some(&format!("ag-{command}")),
            false,
        )
        .await
    };
    answer(&ask("import.preview").await);
    refused(&ask("import.apply").await, "agent-other-day");
    let done = answer(&step(&s, "max", "import.apply", json!({"batch": batch}), "max").await);
    assert_eq!(
        (done["counts"].clone(), sales(&s).await),
        (json!({"applied": 1}), 1)
    );
}

/// The mapping has one location: till sales of two shops are two files. An online order names no place, and is no shop.
#[tokio::test]
async fn till_sales_of_two_shops_are_two_files() {
    let s = shop().await;
    let at_till = |name: &str, id: &str, place: &str| {
        order(name, id, &[("Source", "pos"), ("Location", place)], &[])
    };
    let online = order("#1", "1", &[("Location", "")], &[]);
    let two = [
        online.clone(),
        at_till("#2", "2", "Bugis"),
        at_till("#3", "3", "Tampines"),
    ]
    .concat();
    let batch = mapped(&s, &two, fixed(), "a").await;
    let reply = step(
        &s,
        "owner",
        "import.preview",
        json!({"batch": batch, "limit": 1}),
        "a-pv",
    )
    .await;
    assert!(
        refused(&reply, "import.two-shops")
            .message
            .contains("till sales of Bugis and Tampines: one file a shop")
    );
    brought(
        &s,
        &[
            online,
            at_till("#2", "2", "Bugis"),
            at_till("#4", "4", "bugis "),
        ]
        .concat(),
        fixed(),
        "b",
    )
    .await;
    assert_eq!(sales(&s).await, 3);
}

/// The payout says it first, and the next orders file says the same refund: looked at, it is the same money, and asked about as that.
#[tokio::test]
async fn a_refund_that_the_payout_said_first() {
    let s = shop().await;
    brought(&s, &order("#1", "1", &[], &[]), fixed(), "a").await;
    let payout = json!({"reference": "P1", "paid_on": "2026-01-10", "source": "web", "net": "-60.00",
        "transactions": [{"kind": "refund", "order": "#1", "amount": "-60.00", "fee": "0.00"}]});
    ok(&s.g, "owner", "payout.record", payout, "p").await;
    let part = order("#1", "1", &[("Refunded Amount", "60.00")], &[]);
    let (seen, _) = brought(&s, &part, fixed(), "b").await;
    let says = seen["rows"][0]["asks"].as_str().unwrap();
    assert!(
        says.contains("60.00 was given back, the books have 0.00") && !says.contains("120.00"),
        "{says}"
    );
    assert_eq!(asked(&s).await, 1, "one question");
}

/// The orders file and the payout say the same refund: one question, with the larger of the two figures and never their sum.
#[tokio::test]
async fn a_refund_the_books_don_t_have() {
    let s = shop().await;
    let rows = order(
        "#1",
        "1",
        &[
            ("Refunded Amount", "60.00"),
            ("Financial Status", "partially_refunded"),
        ],
        &[],
    );
    let (_, done) = brought(&s, &rows, fixed(), "a").await;
    assert_eq!(
        (done["counts"].clone(), asked(&s).await),
        (json!({"applied": 1}), 1),
        "booked whole, and asked about with it"
    );
    brought(&s, &rows, with(fixed(), json!({"reversed": "skip"})), "b").await;
    ok(
        &s.g,
        "owner",
        "payout.record",
        json!({"reference": "P1", "paid_on": "2026-01-10", "source": "web", "net": "-60.00",
        "transactions": [{"kind": "refund", "order": "#1", "amount": "-60.00", "fee": "0.00"}]}),
        "p",
    )
    .await;
    let said: Vec<String> =
        sqlx::query_scalar("select sentence from control.task where status = 'open'")
            .fetch_all(&s.db.owner)
            .await
            .unwrap();
    assert!(
        said.len() == 1 && said[0].contains("60.00 was given back, the books have 0.00"),
        "{said:?}"
    );
}

/// The shop on Singapore's pack, and a file whose mapping names no tax code.
async fn singapore() -> (Shop, Value) {
    // the pack's own rounding: it changes from a day, and nobody chose another
    let s = shop_of(&[SINGAPORE], &["tax.rounding"], None).await;
    let fixed = json!({"source": "web", "location": "LOC-BUGIS", "method.shop-payments": "card"});
    (s, fixed)
}

async fn codes_sold(s: &Shop) -> Vec<String> {
    sqlx::query_scalar(
        "select coalesce(l.tax_code, '(none)') from kernel.document_line l join kernel.document d on d.business_id = l.business_id \
            and d.id = l.document_id where d.doc_type = 'sale' order by d.number, l.line_no",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap()
}

/// Not registered for GST: the mapping names no code, and goods, shipping and what the file marks as not taxable have none to
/// pay. An order on which the platform charged tax all the same is not booked, and says why: such a business may charge none.
#[tokio::test]
async fn orders_of_a_business_that_isnt_registered_name_no_code() {
    let (s, fixed) = singapore().await;
    setting_from(&s.g, "tax.registered", "false", "2020-01-01").await;
    let sent = [("Taxes", "0.00"), ("Shipping", "5.00"), ("Total", "114.00")];
    brought(&s, &order("#1", "1", &sent, &[]), fixed.clone(), "a").await;
    let free = [("Taxes", "0.00"), ("Lineitem taxable", "false")];
    brought(&s, &order("#2", "2", &free, &[]), fixed.clone(), "b").await;
    assert_eq!(codes_sold(&s).await, ["NR", "NR", "NR"]);
    assert_eq!(
        (
            minor(&s, "SALES").await,
            minor(&s, "GST-OUTPUT").await,
            asked(&s).await
        ),
        (-22_300, 0, 0)
    );
    let (seen, _) = brought(&s, &order("#3", "3", &[], &[]), fixed, "c").await;
    assert!(
        seen.to_string().contains("the order states 9.00 of tax"),
        "{seen}"
    );
    assert_eq!(sales(&s).await, 2, "not booked with tax nor without");
}

/// Registered in the middle of a file: the orders of before need no code and are booked; those of after are left with the reason, and
/// the same file with the code books them, the others being there already.
#[tokio::test]
async fn a_file_over_the_day_of_the_registration() {
    let (s, fixed) = singapore().await;
    for (code, value, from) in [
        ("tax.registered", "false", "2020-01-01"),
        ("tax.registration_no", "M21234567K", "2026-01-06"),
        ("tax.registered", "true", "2026-01-06"),
    ] {
        setting_from(&s.g, code, value, from).await;
    }
    let mut rows = order("#1", "1", &[("Taxes", "0.00")], &[]);
    rows.extend(order(
        "#2",
        "2",
        &[("Paid at", "2026-01-06 09:00:00 +0800")],
        &[],
    ));
    let (seen, _) = brought(&s, &rows, fixed.clone(), "a").await;
    assert!(
        seen.to_string().contains("names no tax code"),
        "said before it is applied: {seen}"
    );
    assert_eq!(codes_sold(&s).await, ["NR"]);
    let coded = with(fixed, json!({"tax_code": "SR"}));
    let (_, done) = brought(&s, &rows, coded, "b").await;
    assert_eq!(codes_sold(&s).await, ["NR", "SR"], "{done}");
    assert_eq!(minor(&s, "GST-OUTPUT").await, -900);
}
