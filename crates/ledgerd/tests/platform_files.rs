//! A platform's payouts, refunds and first day's stock by file (milestone M8, task 9b; design `m8-shop-track.md`, section 30): cases
//! SAL-012 by file, IMP-020, SIM-019 and SIM-021, and the question about money given back that the books don't have.
//!
//! Each file has the platform's own header line, as its help pages list the columns (read 23 December 2026).
#![cfg(all(feature = "mod-sales", feature = "mod-stock"))]

mod support;

use ledger_api::{CommandRequest, ErrorBody, ErrorCode, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Map, Value, json};
use std::process::Command;
use std::sync::Arc;

const STOCK_COUNTRY: &str = "reference/ref-stock-country-1.0.toml";
const SALES_COUNTRY: &str = "reference/ref-sales-country-1.0.toml";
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
    for path in [STOCK_COUNTRY, SALES_COUNTRY, STOCK, SALES] {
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

async fn count(s: &Shop, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql)
        .fetch_one(&s.db.owner)
        .await
        .unwrap()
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

const PAYOUTS: [&str; 17] = [
    "Transaction Date",
    "Type",
    "Order",
    "Card Brand",
    "Card Source",
    "Payout Status",
    "Payout Date",
    "Payout ID",
    "Available On",
    "Amount",
    "Fee",
    "Net",
    "Checkout",
    "Payment Method Name",
    "Presentment Amount",
    "Presentment Currency",
    "Currency",
];
const LEVELS: [&str; 19] = [
    "Handle",
    "Title",
    "Option1 Name",
    "Option1 Value",
    "Option2 Name",
    "Option2 Value",
    "Option3 Name",
    "Option3 Value",
    "SKU",
    "HS Code",
    "COO",
    "Location",
    "Bin name",
    "Incoming (not editable)",
    "Unavailable (not editable)",
    "Committed (not editable)",
    "Available (not editable)",
    "On hand (current)",
    "On hand (new)",
];
const PRODUCTS: [&str; 8] = [
    "Title",
    "URL handle",
    "SKU",
    "Price",
    "Cost per item",
    "Charge tax",
    "Product image URL",
    "Image position",
];
const REFUNDS: [&str; 10] = [
    "refund",
    "order",
    "refunded_at",
    "sku",
    "quantity",
    "line",
    "restock",
    "method",
    "amount",
    "note",
];

/// Rows of a file from the cells that say something, by header.
fn rows(heads: &[&str], cells: &[&[(&str, &str)]]) -> Vec<Vec<String>> {
    cells
        .iter()
        .map(|row| {
            heads
                .iter()
                .map(|head| {
                    row.iter()
                        .find(|(name, _)| name == head)
                        .map_or(String::new(), |(_, value)| (*value).into())
                })
                .collect()
        })
        .collect()
}

/// A row of a payouts file: deposited on 10 January, in the business's currency.
fn moved<'a>(
    payout: &'a str,
    kind: &'a str,
    order: &'a str,
    amount: &'a str,
    fee: &'a str,
    net: &'a str,
) -> Vec<(&'a str, &'a str)> {
    vec![
        ("Transaction Date", "2026-01-08 11:26:40 +0800"),
        ("Type", kind),
        ("Order", order),
        ("Payout Status", "deposited"),
        ("Payout Date", "2026-01-10"),
        ("Payout ID", payout),
        ("Amount", amount),
        ("Fee", fee),
        ("Net", net),
        ("Currency", "SGD"),
    ]
}

fn file(heads: &[&str], cells: &[Vec<(&str, &str)>]) -> Vec<Vec<String>> {
    rows(heads, &cells.iter().map(Vec::as_slice).collect::<Vec<_>>())
}

async fn looked(
    s: &Shop,
    actor: &str,
    kind: &str,
    heads: &[&str],
    rows: &[Vec<String>],
    fixed: Value,
    key: &str,
) -> (String, Value) {
    let batch = uploaded(s, kind, heads, rows, key).await;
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
    let seen = answer(
        &step(
            s,
            actor,
            "import.preview",
            json!({"batch": batch}),
            &format!("{key}-pv"),
        )
        .await,
    );
    (batch, seen)
}

async fn brought(
    s: &Shop,
    kind: &str,
    heads: &[&str],
    rows: &[Vec<String>],
    fixed: Value,
    key: &str,
) -> (Value, Value) {
    let (batch, seen) = looked(s, "owner", kind, heads, rows, fixed, key).await;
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

async fn payouts(s: &Shop, cells: &[Vec<(&str, &str)>], more: Value, key: &str) -> (Value, Value) {
    brought(
        s,
        "payout_transactions",
        &PAYOUTS,
        &file(&PAYOUTS, cells),
        with(json!({"source": "web"}), more),
        key,
    )
    .await
}

/// An order of the platform, sold: one bag at 109.00, or more of them.
async fn sold(s: &Shop, name: &str, id: &str, quantity: &str, total: &str) -> String {
    ok(
        &s.g,
        "owner",
        "sale.record",
        json!({"location": "LOC-BUGIS", "source": "web", "outside_ref": id, "order_name": name,
        "lines": [{"sku": "BAG-1", "quantity": quantity, "unit_price": "109.00", "tax_code": "SR"}],
        "payments": [{"method": "card", "amount": total}]}),
        &format!("sale-{id}"),
    )
    .await["document"]
        .as_str()
        .unwrap()
        .into()
}

fn back(of: &str, quantity: &str, amount: &str) -> Value {
    json!({"of": of, "lines": [{"sku": "BAG-1", "quantity": quantity}], "restock": true, "payments": [{"method": "card", "amount": amount}]})
}

async fn question(s: &Shop) -> Option<(String, String)> {
    sqlx::query_as("select t.id::text, t.sentence from control.task t where t.kind = 'flag' and t.status = 'open' and t.subject_key like 'sales.refund:%'")
        .fetch_optional(&s.db.owner).await.unwrap()
}

// ---------------------------------------------------------------- payouts

#[tokio::test]
async fn sal_012_by_file() {
    let s = shop().await;
    sold(&s, "#1", "1", "1", "109.00").await;
    let cells = [moved("P1", "charge", "#1", "109.00", "3.00", "106.00")];
    let (seen, done) = payouts(&s, &cells, json!({"bank_net": "105.00"}), "a").await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("differ by 1.00"),
        "{seen}"
    );
    assert_eq!(
        (done["counts"].clone(), minor(&s, "BANK").await),
        (json!({"failed": 1}), 0)
    );
    let (seen, _) = payouts(&s, &cells, json!({}), "b").await;
    assert!(
        seen["rows"][0]["note"]
            .as_str()
            .unwrap()
            .contains("Compare 106.00 with your bank"),
        "{seen}"
    );
    assert_eq!(minor(&s, "BANK").await, 10_600);
}

#[tokio::test]
async fn a_file_of_two_payouts() {
    let s = shop().await;
    let cells = [
        moved("P1", "charge", "", "10.00", "1.00", "9.00"),
        moved("P2", "charge", "", "20.00", "2.00", "18.00"),
        moved("P1", "charge", "", "30.00", "3.00", "27.00"),
    ];
    let (seen, _) = payouts(&s, &cells, json!({"bank_net": "36.00"}), "a").await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("more than one payout"),
        "{seen}"
    );
    let (seen, done) = payouts(&s, &cells, json!({}), "b").await;
    assert_eq!(
        (&seen["rows"][0]["rows"], &seen["rows"][1]["rows"]),
        (&json!([1, 3]), &json!([2]))
    );
    assert_eq!(done["counts"], json!({"applied": 3}));
    let fees: Vec<i64> = sqlx::query_scalar(
        "select total_minor from kernel.document where doc_type = 'payout' order by outside_ref",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(fees, [400, 200]);
}

/// The payout's refund finds its order by its name, and the books don't have it: a person is asked, once.
#[tokio::test]
async fn sim_021_a_payout_with_a_refunded_order() {
    let s = shop().await;
    sold(&s, "#1", "900001", "1", "109.00").await;
    let cells = [
        moved("P1", "charge", "#1", "109.00", "3.00", "106.00"),
        moved("P1", "refund", "#1", "-60.00", "0.00", "-60.00"),
    ];
    let (_, done) = payouts(&s, &cells, json!({}), "a").await;
    assert_eq!(
        (done["state"].as_str(), minor(&s, "BANK").await),
        (Some("applied"), 4_600)
    );
    let (_, asked) = question(&s).await.unwrap();
    assert!(
        asked.contains("Order #1 (S-000001): 60.00 was given back, the books have 0.00"),
        "{asked}"
    );
    let (_, again) = payouts(&s, &cells, json!({"reversed": "skip"}), "b").await;
    assert_eq!(
        (again["counts"].clone(), minor(&s, "BANK").await),
        (json!({"skipped": 2}), 4_600)
    );
}

#[tokio::test]
async fn rows_not_paid_out_yet() {
    let s = shop().await;
    let mut waiting = moved("", "charge", "", "10.00", "1.00", "9.00");
    waiting[3].1 = "pending";
    let mut planned = moved("P2", "charge", "", "10.00", "1.00", "9.00");
    planned[3].1 = "Scheduled";
    let (seen, done) = payouts(
        &s,
        &[
            waiting,
            planned,
            moved("P1", "charge", "", "20.00", "2.00", "18.00"),
        ],
        json!({}),
        "a",
    )
    .await;
    assert_eq!(
        (&seen["rows"][0]["reason"], &seen["rows"][1]["reason"]),
        (&json!("not paid out yet"), &json!("not paid out yet"))
    );
    assert_eq!(
        (done["counts"].clone(), done["state"].as_str()),
        (json!({"skipped": 2, "applied": 1}), Some("applied"))
    );
    payouts(
        &s,
        &[moved("P2", "charge", "", "10.00", "1.00", "9.00")],
        json!({}),
        "b",
    )
    .await;
    assert_eq!(minor(&s, "BANK").await, 2_700);
}

#[tokio::test]
async fn a_payout_the_file_can_t_vouch_for() {
    let s = shop().await;
    for (n, (at, value, words)) in [
        (3, "failed", "isn't in the bank"),
        (3, "teapot", "no status"),
        (7, "", "no name"),
        (9, "USD", "in USD"),
        (4, "10/01/2026", "not a day"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut row = moved("P1", "charge", "", "10.00", "1.00", "9.00");
        let at = if at == 7 { 5 } else { at };
        row[at].1 = value;
        let (seen, _) = payouts(&s, &[row], json!({}), &format!("f{n}")).await;
        assert!(
            seen["rows"][0]["reason"].as_str().unwrap().contains(words),
            "{value}: {seen}"
        );
    }
    let mut other = moved("P1", "charge", "", "10.00", "1.00", "9.00");
    other[4].1 = "2026-01-11";
    let (seen, _) = payouts(
        &s,
        &[moved("P1", "charge", "", "10.00", "1.00", "9.00"), other],
        json!({}),
        "two",
    )
    .await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("row 1 says 2026-01-10 and row 2 says 2026-01-11"),
        "{seen}"
    );
    assert_eq!(minor(&s, "BANK").await, 0);
}

#[tokio::test]
async fn a_payout_cut_short_then_whole() {
    let s = shop().await;
    let first = moved("P1", "charge", "", "10.00", "1.00", "9.00");
    let second = moved("P1", "charge", "", "20.00", "2.00", "18.00");
    payouts(&s, std::slice::from_ref(&first), json!({}), "a").await;
    let whole = [first, second];
    let (seen, _) = payouts(&s, &whole, json!({}), "b").await;
    let said = seen["rows"][0]["reason"].as_str().unwrap();
    assert!(
        said.contains("PO-000001 was recorded with 1 rows and 9.00; this file has 2 and 27.00"),
        "{said}"
    );
    let key: String = sqlx::query_scalar(
        "select idempotency_key from kernel.event where command = 'payout.record'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    ok(&s.g, "owner", "event.reverse", json!({"event": key}), "rev").await;
    let (seen, _) = payouts(&s, &whole, json!({"reversed": "skip"}), "c").await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("PO-000001 was reversed"),
        "{seen}"
    );
    payouts(&s, &whole, json!({"reversed": "again"}), "d").await;
    assert_eq!(minor(&s, "BANK").await, 2_700, "one stands");
}

#[tokio::test]
async fn a_chargeback_asks_a_person() {
    let s = shop().await;
    let cells = [
        moved("P1", "charge", "", "100.00", "0.00", "100.00"),
        moved("P1", "Chargeback", "", "-30.00", "0.00", "-30.00"),
        moved("P1", "bill payment", "", "-5.00", "0.00", "-5.00"),
        moved("P1", "reserved_funds", "", "-10.00", "0.00", "-10.00"),
    ];
    let (seen, _) = payouts(&s, &cells, json!({}), "a").await;
    assert!(
        seen["rows"][0]["asks"]
            .as_str()
            .unwrap()
            .contains("Chargeback -30.00, bill payment -5.00"),
        "{seen}"
    );
    let words: Vec<String> = sqlx::query_scalar(
        "select platform_type from mod_sales.payout_transaction order by line_no",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(
        words,
        ["charge", "chargeback", "bill_payment", "reserved_funds"]
    );
    let task: String =
        sqlx::query_scalar("select sentence from control.task where status = 'open'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert!(
        task.contains("chargeback -30.00, bill_payment -5.00") && !task.contains("reserved"),
        "{task}"
    );
}

/// Some regions' files have a GST column: it is not read, and the preview says so.
#[tokio::test]
async fn a_gst_column_is_said_to_be_unread() {
    let s = shop().await;
    let row = moved("P1", "charge", "", "10.00", "1.00", "9.00");
    let (seen, _) = payouts(&s, std::slice::from_ref(&row), json!({}), "a").await;
    assert!(seen["warnings"].is_null(), "{seen}");
    let heads = [&PAYOUTS[..], &["GST"]].concat();
    let mut with_gst = moved("P2", "charge", "", "10.00", "1.00", "9.00");
    with_gst.push(("GST", "0.08"));
    let (seen, _) = brought(
        &s,
        "payout_transactions",
        &heads,
        &file(&heads, &[with_gst]),
        json!({"source": "web"}),
        "b",
    )
    .await;
    assert!(
        seen["warnings"][0]
            .as_str()
            .unwrap()
            .contains("GST column, which is not read"),
        "{seen}"
    );
}

async fn about_the_payout(s: &Shop) -> Option<String> {
    sqlx::query_scalar("select sentence from control.task where status = 'open' and subject_key like 'sales.payout:%'").fetch_optional(&s.db.owner).await.unwrap()
}

/// A row whose order nobody finds is said, booked and asked about; and it takes its order when the order comes.
#[tokio::test]
async fn orders_the_books_don_t_have() {
    let s = shop().await;
    let cells = [
        moved("P1", "charge", "#1001", "109.00", "0.00", "109.00"),
        moved("P1", "refund", "#1001", "-60.00", "0.00", "-60.00"),
        moved("P1", "charge", "#1002", "109.00", "0.00", "109.00"),
    ];
    let (seen, _) = payouts(&s, &cells, json!({}), "a").await;
    let note = seen["rows"][0]["note"].as_str().unwrap();
    assert!(note.contains("3 of its rows name orders the books don't have (#1001 109.00, #1001 -60.00, #1002 109.00)"), "{note}");
    assert!(
        about_the_payout(&s)
            .await
            .unwrap()
            .contains("charge #1001 109.00, refund #1001 -60.00, charge #1002 109.00")
    );
    assert_eq!(
        question(&s).await,
        None,
        "there is no sale to ask about yet"
    );
    sold(&s, "#1001", "900001", "1", "109.00").await;
    let left = about_the_payout(&s).await.unwrap();
    assert!(
        left.contains("charge #1002 109.00") && !left.contains("#1001"),
        "{left}"
    );
    assert!(
        question(&s)
            .await
            .unwrap()
            .1
            .contains("60.00 was given back, the books have 0.00"),
        "the payout came first, and it is asked all the same"
    );
    sold(&s, "#1002", "900002", "1", "109.00").await;
    assert_eq!(about_the_payout(&s).await, None, "every row has its order");
}

/// An order cancelled before any file had it is never booked: its charge and its refund come to nothing, and nobody is asked for a file
/// that would change nothing. What stands beside them is asked about as ever.
#[tokio::test]
async fn an_order_that_came_to_nothing_asks_nobody() {
    let s = shop().await;
    let cells = [
        moved("P1", "charge", "#1001", "109.00", "3.00", "106.00"),
        moved("P1", "refund", "#1001", "-109.00", "0.00", "-109.00"),
        moved("P1", "charge", "#1002", "109.00", "3.00", "106.00"),
        moved("P1", "refund", "#1002", "-108.99", "0.00", "-108.99"),
        moved("P1", "charge", "#1003", "218.00", "0.00", "218.00"),
    ];
    let (seen, done) = payouts(&s, &cells, json!({}), "a").await;
    assert_eq!(done["counts"], json!({"applied": 5}), "{done}");
    // the preview names it, and announces no question that doesn't come
    let row = &seen["rows"][0];
    assert!(row["note"].as_str().unwrap().contains("#1001"), "{seen}");
    let announced = row["asks"].as_str().unwrap();
    assert!(
        announced.contains("#1002") && !announced.contains("#1001"),
        "{seen}"
    );
    let asked = about_the_payout(&s).await.unwrap();
    assert!(
        asked.contains("charge #1002 109.00, refund #1002 -108.99, charge #1003 218.00")
            && !asked.contains("#1001"),
        "a cent is not nothing: {asked}"
    );
    // the fee the platform kept is a cost all the same: 6.00, less the tax in it
    assert_eq!(minor(&s, "FEES").await, 550);
}

/// The charge comes with one payout and the refund with the next: asked about until then, and then no more. Another platform's order of the
/// same name is another order.
#[tokio::test]
async fn the_refund_comes_with_a_later_payout() {
    let s = shop().await;
    let charge = [moved("P1", "charge", "#1001", "109.00", "0.00", "109.00")];
    payouts(&s, &charge, json!({}), "a").await;
    assert!(
        about_the_payout(&s)
            .await
            .unwrap()
            .contains("charge #1001 109.00")
    );
    let refund = |payout| {
        [
            moved(payout, "refund", "#1001", "-109.00", "0.00", "-109.00"),
            moved(payout, "charge", "#1004", "327.00", "0.00", "327.00"),
        ]
    };
    payouts(&s, &refund("M1"), json!({"source": "market"}), "b").await;
    let asked: Vec<String> = sqlx::query_scalar(
        "select sentence from control.task where status = 'open' and subject_key like 'sales.payout:%' order by subject_key",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert!(
        asked.len() == 2
            && asked[0].contains("charge #1001 109.00")
            && asked[1].contains("refund #1001 -109.00"),
        "{asked:?}"
    );
    let (seen, _) = payouts(&s, &refund("P2"), json!({}), "c").await;
    let announced = seen["rows"][0]["asks"].as_str().unwrap();
    assert!(
        announced.contains("#1004") && !announced.contains("#1001"),
        "{seen}"
    );
    let asked: Vec<String> = sqlx::query_scalar(
        "select sentence from control.task where status = 'open' and subject_key like 'sales.payout:%' order by subject_key",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert!(
        asked.len() == 2
            && asked[0].contains("refund #1001 -109.00")
            && asked[1].contains("charge #1004 327.00")
            && !asked[1].contains("#1001"),
        "the first payout asks nothing any more, and the third of its other order: {asked:?}"
    );
}

/// A sale recorded once more takes the payout rows of the one it stands for, and its question.
#[tokio::test]
async fn an_order_recorded_again_keeps_its_payouts() {
    let s = shop().await;
    let first = sold(&s, "#1", "1", "1", "109.00").await;
    payouts(
        &s,
        &[moved("P1", "refund", "#1", "-60.00", "0.00", "-60.00")],
        json!({}),
        "a",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "event.reverse",
        json!({"event": "sale-1"}),
        "rev",
    )
    .await;
    ok(&s.g, "owner", "sale.record", json!({"location": "LOC-BUGIS", "source": "web", "outside_ref": "1", "order_name": "#1", "again": first,
        "lines": [{"sku": "BAG-1", "quantity": "1", "unit_price": "109.00", "tax_code": "SR"}],
        "payments": [{"method": "card", "amount": "109.00"}]}), "s2").await;
    assert!(
        question(&s)
            .await
            .unwrap()
            .1
            .contains("(S-000002): 60.00 was given back")
    );
}

#[tokio::test]
async fn a_payout_under_another_source() {
    let s = shop().await;
    let cells = [moved("P1", "charge", "", "10.00", "1.00", "9.00")];
    payouts(&s, &cells, json!({}), "a").await;
    let (seen, _) = payouts(&s, &cells, json!({"source": "web-export"}), "b").await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("PO-000001 is this payout already, from web"),
        "{seen}"
    );
    payouts(
        &s,
        &[moved("P1", "charge", "", "20.00", "1.00", "19.00")],
        json!({"source": "market"}),
        "c",
    )
    .await;
    assert_eq!(
        minor(&s, "BANK").await,
        2_800,
        "another platform's payout of the same number is another payout"
    );
}

// ---------------------------------------------------------------- the question

#[tokio::test]
async fn the_refund_closes_the_question() {
    let s = shop().await;
    let sale = sold(&s, "#1", "1", "2", "218.00").await;
    payouts(
        &s,
        &[moved("P1", "refund", "#1", "-218.00", "0.00", "-218.00")],
        json!({}),
        "a",
    )
    .await;
    let half = ok(
        &s.g,
        "owner",
        "refund.record",
        back(&sale, "1", "109.00"),
        "r1",
    )
    .await;
    let (_, asked) = question(&s).await.expect("half of it answers half of it");
    assert!(
        asked.contains("218.00 was given back, the books have 109.00")
            && asked.contains("post 109.00 out of PLATFORM-CLEARING"),
        "{asked}"
    );
    ok(
        &s.g,
        "owner",
        "refund.record",
        back(&sale, "1", "109.00"),
        "r2",
    )
    .await;
    assert_eq!(question(&s).await, None);
    ok(
        &s.g,
        "owner",
        "refund.reverse",
        json!({"refund": half["document"]}),
        "rr",
    )
    .await;
    assert!(
        question(&s)
            .await
            .unwrap()
            .1
            .contains("the books have 109.00"),
        "what is undone is asked about again"
    );
}

#[tokio::test]
async fn the_question_is_not_asked_twice() {
    let s = shop().await;
    sold(&s, "#1", "1", "2", "218.00").await;
    payouts(
        &s,
        &[moved("P1", "refund", "#1", "-60.00", "0.00", "-60.00")],
        json!({}),
        "a",
    )
    .await;
    let (task, _) = question(&s).await.unwrap();
    ok(
        &s.g,
        "owner",
        "task.close",
        json!({"task": task, "note": "a late delivery"}),
        "close",
    )
    .await;
    payouts(
        &s,
        // a refund that failed: the sale's figure is looked at anew, and is what it was
        &[
            moved("P2", "charge", "#1", "218.00", "0.00", "218.00"),
            moved("P2", "refund", "#1", "-10.00", "0.00", "-10.00"),
            moved("P2", "refund_failure", "#1", "10.00", "0.00", "10.00"),
        ],
        json!({}),
        "b",
    )
    .await;
    assert_eq!(question(&s).await, None);
    payouts(
        &s,
        &[moved("P3", "refund", "#1", "-10.00", "0.00", "-10.00")],
        json!({}),
        "c",
    )
    .await;
    assert!(
        question(&s)
            .await
            .unwrap()
            .1
            .contains("70.00 was given back"),
        "a higher figure is another question"
    );
}

/// The bag is swapped for another at the same price: no money went back, so the platform's 60.00 is still a question.
#[tokio::test]
async fn an_exchange_hides_no_refund() {
    let s = shop().await;
    let sale = sold(&s, "#1", "1", "1", "109.00").await;
    ok(
        &s.g,
        "owner",
        "exchange.record",
        json!({"of": sale, "returns": [{"sku": "BAG-1", "quantity": "1"}],
        "lines": [{"sku": "BAG-1", "quantity": "1", "unit_price": "109.00", "tax_code": "SR"}],
        "payments": [{"method": "card", "amount": "0.00"}]}),
        "ex",
    )
    .await;
    payouts(
        &s,
        &[moved("P1", "refund", "#1", "-60.00", "0.00", "-60.00")],
        json!({}),
        "a",
    )
    .await;
    assert!(
        question(&s)
            .await
            .unwrap()
            .1
            .contains("60.00 was given back, the books have 0.00")
    );
}

// ---------------------------------------------------------------- refunds

fn gave<'a>(
    id: &'a str,
    order: &'a str,
    quantity: &'a str,
    restock: &'a str,
    amount: &'a str,
) -> Vec<(&'a str, &'a str)> {
    vec![
        ("refund", id),
        ("order", order),
        ("refunded_at", "2026-01-09 12:00:00 +0800"),
        ("sku", "BAG-1"),
        ("quantity", quantity),
        ("restock", restock),
        ("method", "card"),
        ("amount", amount),
    ]
}

async fn refunds(s: &Shop, cells: &[Vec<(&str, &str)>], more: Value, key: &str) -> (Value, Value) {
    brought(
        s,
        "refunds",
        &REFUNDS,
        &file(&REFUNDS, cells),
        with(json!({"source": "web"}), more),
        key,
    )
    .await
}

#[tokio::test]
async fn refunds_by_file() {
    let s = shop().await;
    ok(&s.g, "owner", "sale.record", json!({"location": "LOC-BUGIS", "source": "web", "outside_ref": "1", "order_name": "#1", "shipping": "5.45",
        "shipping_tax_code": "SR", "lines": [{"sku": "BAG-1", "quantity": "2", "unit_price": "109.00", "tax_code": "SR"}],
        "payments": [{"method": "card", "amount": "223.45"}]}), "s").await;
    let mut shipping = gave("R1", "1", "", "yes", "5.45");
    shipping[3].1 = "";
    shipping.push(("line", "2"));
    let cells = [gave("R1", "1", "1", "yes", "109.00"), shipping];
    let (_, done) = refunds(&s, &cells, json!({}), "a").await;
    assert_eq!(done["counts"], json!({"applied": 2}), "{done}");
    assert_eq!(count(&s, "select count(*) from kernel.document_line l join kernel.document d on d.business_id = l.business_id and d.id = l.document_id \
                          where d.doc_type = 'refund' and d.source = 'web-refunds'").await, 2);
    let (_, again) = refunds(&s, &cells, json!({"reversed": "skip"}), "b").await;
    assert_eq!(
        again["counts"],
        json!({"skipped": 2}),
        "another mapping, the same refund"
    );
    refunds(
        &s,
        &[gave("R2", "#1", "1", "yes", "109.00")],
        json!({}),
        "c",
    )
    .await;
    let (seen, done) = refunds(
        &s,
        &[gave("R3", "#1", "1", "yes", "109.00")],
        json!({}),
        "d",
    )
    .await;
    assert_eq!(
        (&seen["rows"][0]["reason"], &done["state"]),
        (&json!("given back already by R-000002"), &json!("applied"))
    );
}

/// A list that starts again at R1 is no list of refunds that are booked: another sale or another amount under a known id is said, not passed
/// over. The same refund in small letters is the same one.
#[tokio::test]
async fn an_id_is_one_refund_s() {
    let s = shop().await;
    sold(&s, "#1", "1", "2", "218.00").await;
    sold(&s, "#2", "2", "2", "218.00").await;
    refunds(
        &s,
        &[gave("R1", "#1", "1", "yes", "109.00")],
        json!({}),
        "a",
    )
    .await;
    for (n, (id, order, amount, quantity)) in
        [("R1", "#2", "109.00", "1"), ("r1", "#1", "218.00", "2")]
            .into_iter()
            .enumerate()
    {
        let row = gave(id, order, quantity, "yes", amount);
        let (seen, done) = refunds(&s, &[row], json!({}), &format!("b{n}")).await;
        let why = seen["rows"][0]["reason"].as_str().unwrap();
        assert!(
            why.contains("is R-000001 already, 109.00 of S-000001") && why.contains(order),
            "{seen}"
        );
        assert_eq!(done["counts"], json!({"failed": 1}), "{done}");
    }
    let small = gave("r1", "#1", "1", "yes", "109.00");
    let (_, done) = refunds(&s, &[small], json!({}), "c").await;
    assert_eq!(done["counts"], json!({"skipped": 1}), "{done}");
}

/// The refund the ledger asked for is recorded by hand, and then the list comes with that very refund: found by its sale and its amount, not
/// booked a second time. One of another amount goes through, and says what was given back before.
#[tokio::test]
async fn a_refund_by_hand_is_not_booked_again_by_the_list() {
    let s = shop().await;
    let sale = sold(&s, "#1", "1", "4", "436.00").await;
    let by_hand = json!({"of": sale, "lines": [{"sku": "BAG-1", "quantity": "1"}], "restock": true,
                         "payments": [{"method": "card", "amount": "109.00"}]});
    ok(&s.g, "owner", "refund.record", by_hand, "hand").await;
    let row = gave("R7", "#1", "1", "yes", "109.00");
    let (seen, done) = refunds(&s, &[row], json!({}), "a").await;
    let why = seen["rows"][0]["reason"].as_str().unwrap();
    assert!(
        why.contains("R-000001 gave 109.00 of S-000001 back already")
            && why.contains("--source web-refunds --outside-ref R7"),
        "{seen}"
    );
    assert_eq!(done["counts"], json!({"failed": 1}), "{done}");
    let two = gave("R8", "#1", "2", "yes", "218.00");
    let (seen, done) = refunds(&s, &[two], json!({}), "b").await;
    assert_eq!(
        (&seen["rows"][0]["note"], &done["counts"]),
        (
            &json!("R-000001 gave 109.00 of S-000001 back already"),
            &json!({"applied": 1})
        ),
        "{seen}"
    );
}

/// A payout typed in by hand has one row where the platform's file has several, and perhaps no source: the same number with the same net is
/// the same payout, and the bank has it once.
#[tokio::test]
async fn a_payout_by_hand_is_not_booked_again_by_the_file() {
    let s = shop().await;
    for (n, source) in [None, Some("market")].into_iter().enumerate() {
        let id = format!("p{n}");
        let mut hand = json!({"reference": id, "paid_on": "2026-01-10", "net": "28.00",
                              "transactions": [{"kind": "charge", "amount": "30.00", "fee": "2.00"}]});
        if let Some(source) = source {
            hand["source"] = json!(source);
        }
        ok(&s.g, "owner", "payout.record", hand, &format!("hand-{n}")).await;
        let before = minor(&s, "BANK").await;
        let number = id.to_uppercase();
        let cells = [
            moved(&number, "charge", "", "10.00", "1.00", "9.00"),
            moved(&number, "charge", "", "20.00", "1.00", "19.00"),
        ];
        let (seen, _) = payouts(&s, &cells, json!({}), &format!("f{n}")).await;
        assert!(
            seen["rows"][0]["reason"]
                .as_str()
                .unwrap()
                .contains(source.map_or("reverse it", |_| "from market: use that source")),
            "{seen}"
        );
        assert_eq!(minor(&s, "BANK").await, before);
    }
}

#[tokio::test]
async fn sim_019_not_restocked_and_two_refunds_in_one() {
    let s = shop().await;
    sold(&s, "#1", "1", "2", "218.00").await;
    let (seen, _) = refunds(
        &s,
        &[
            gave("R1", "#1", "1", "yes", "109.00"),
            gave("R1", "#1", "1", "no", "109.00"),
        ],
        json!({}),
        "a",
    )
    .await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("row 2: ")
            && seen["rows"][0]["reason"]
                .as_str()
                .unwrap()
                .contains("two refunds"),
        "{seen}"
    );
    let before = on_hand(&s).await;
    refunds(&s, &[gave("R1", "#1", "1", "no", "109.00")], json!({}), "b").await;
    assert_eq!(
        (on_hand(&s).await, minor(&s, "PLATFORM-CLEARING").await),
        (before, 10_900)
    );
    let (seen, _) = refunds(
        &s,
        &[gave("R9", "#77", "1", "no", "109.00")],
        json!({}),
        "c",
    )
    .await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("there is no sale #77"),
        "{seen}"
    );
}

// ---------------------------------------------------------------- the first day's stock

/// Two more goods that nothing came in of yet, a second shop, and the accounts an opening moves.
async fn first_day() -> Shop {
    let s = shop().await;
    for (code, kind) in [("BND-OPENING", "boundary"), ("OPENING", "money")] {
        let mut account = json!({"code": code, "name": code, "kind": kind, "allow_negative": true});
        if kind == "money" {
            account["currency"] = json!("SGD");
        }
        ok(
            &s.g,
            "owner",
            "account.add",
            account,
            &format!("acc-{code}"),
        )
        .await;
    }
    ok(&s.g, "owner", "location.add", json!({"code": "LOC-ORCHARD", "name": "Orchard Central", "kind": "shop", "unit": "SHOP-ORCHARD"}), "l-orchard").await;
    ok(&s.g, "owner", "item.add", json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-42"}, {"sku": "SHOE-43"}]}), "i-shoe").await;
    s
}

fn level<'a>(
    sku: &'a str,
    place: &'a str,
    on_hand: &'a str,
    committed: &'a str,
) -> Vec<(&'a str, &'a str)> {
    vec![
        ("Handle", "shoe"),
        ("SKU", sku),
        ("Location", place),
        ("On hand (current)", on_hand),
        ("Committed (not editable)", committed),
    ]
}

fn costs(cost: &str) -> Vec<Vec<String>> {
    file(
        &PRODUCTS,
        &[
            vec![
                ("Title", "Shoe"),
                ("URL handle", "shoe"),
                ("SKU", "SHOE-42"),
                ("Cost per item", cost),
            ],
            vec![
                ("URL handle", "shoe"),
                ("Product image URL", "https://example.test/2.jpg"),
                ("Image position", "2"),
            ],
            vec![
                ("Title", "Bag"),
                ("URL handle", "bag"),
                ("SKU", "BAG-1"),
                ("Cost per item", "99.00"),
            ],
        ],
    )
}

async fn valued(s: &Shop, sku: &str) -> (String, i64) {
    sqlx::query_as("select trim_scale(coalesce(sum(b.quantity_posted), 0))::text, max(x.amount_minor) from kernel.item_variant v \
                    join kernel.valuation x on x.business_id = v.business_id and x.variant_id = v.id \
                    join kernel.balance b on b.business_id = v.business_id and b.variant_id = v.id \
                    join kernel.account a on a.business_id = b.business_id and a.id = b.account_id and a.kind = 'quantity' where v.sku = $1")
        .bind(sku).fetch_one(&s.db.owner).await.unwrap()
}

#[tokio::test]
async fn imp_020_the_opening() {
    let s = first_day().await;
    let rows = file(
        &LEVELS,
        &[
            level("SHOE-42", "LOC-BUGIS", "10", "3"),
            level("SHOE-42", "orchard central", "2", "0"),
            level("SHOE-43", "LOC-BUGIS", "Not stocked", ""),
        ],
    );
    let (_, done) = brought(
        &s,
        "stock_levels",
        &LEVELS,
        &rows,
        json!({"unit_cost": "26.00"}),
        "a",
    )
    .await;
    assert_eq!(
        (done["counts"].clone(), done["state"].as_str()),
        (json!({"applied": 2, "skipped": 1}), Some("applied")),
        "{done}"
    );
    assert_eq!(
        valued(&s, "SHOE-42").await,
        ("9".into(), 23_400),
        "one command, both places"
    );
    assert_eq!(
        count(
            &s,
            "select count(*) from kernel.event where command = 'stock.open'"
        )
        .await,
        1
    );
    let next = file(&LEVELS, &[level("SHOE-42", "LOC-BUGIS", "12", "0")]);
    let (seen, _) = brought(
        &s,
        "stock_levels",
        &LEVELS,
        &next,
        json!({"unit_cost": "26.00"}),
        "b",
    )
    .await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("LOC-BUGIS already, and stock is opened once"),
        "{seen}"
    );
    assert_eq!(seen["rows"][0]["outcome"], "skipped", "{seen}");
    // the place that has none of it yet is opened, and the other is named
    let wider = file(
        &LEVELS,
        &[
            level("SHOE-43", "LOC-BUGIS", "4", "0"),
            level("SHOE-42", "LOC-BUGIS", "12", "0"),
        ],
    );
    let (seen, done) = brought(
        &s,
        "stock_levels",
        &LEVELS,
        &wider,
        json!({"unit_cost": "26.00"}),
        "c",
    )
    .await;
    assert_eq!(
        (done["counts"].clone(), done["state"].as_str()),
        (json!({"applied": 1, "skipped": 1}), Some("applied")),
        "{seen} {done}"
    );
}

/// The way between two shops is a place of the ledger's own: nothing is opened there, by a file or by hand, as no transfer stands behind
/// it and nothing would ever take it in.
#[tokio::test]
async fn nothing_is_opened_on_its_way() {
    let s = first_day().await;
    let way = json!({"code": "LOC-TRANSIT", "name": "On the way", "kind": "in-transit"});
    ok(&s.g, "owner", "location.add", way, "l-way").await;
    for (n, place) in ["On the way", "LOC-TRANSIT"].into_iter().enumerate() {
        let rows = file(&LEVELS, &[level("SHOE-42", place, "4", "0")]);
        let cost = json!({"unit_cost": "26.00"});
        let (seen, _) = brought(&s, "stock_levels", &LEVELS, &rows, cost, &format!("w{n}")).await;
        assert!(
            seen["rows"][0]["reason"]
                .as_str()
                .unwrap()
                .contains("there is no location"),
            "{place}: {seen}"
        );
    }
    let by_hand = json!({"lines": [{"location": "loc-transit", "sku": "SHOE-42", "quantity": "4", "unit_cost": "26.00"}]});
    refused(
        &run(&s.g, "owner", "stock.open", by_hand, "hand").await,
        "stock.open-on-the-way",
    );
    // whoever sees every shop sees every place: the way is none of them
    ok(
        &s.g,
        "owner",
        "actor.add",
        json!({"code": "both", "kind": "person"}),
        "a-both",
    )
    .await;
    let shops =
        json!({"actor": "both", "role": "manager", "units": ["SHOP-BUGIS", "SHOP-ORCHARD"]});
    ok(&s.g, "owner", "role.grant", shops, "g-both").await;
    let seen: bool = {
        let mut tx = s.g.session(&who("both")).await.unwrap();
        sqlx::query_scalar("select (mod_stock.places() ->> 'all_seen')::boolean")
            .fetch_one(&mut *tx)
            .await
            .unwrap()
    };
    assert!(seen, "two shops of two, though the way stands above them");
}

/// The careless one brings both files in once more after the goods have their costs: nothing is doubled, nothing fails, and the words
/// say what a second look at the shelf is.
#[tokio::test]
async fn the_first_stock_once_more() {
    let s = first_day().await;
    let rows = file(&LEVELS, &[level("SHOE-42", "LOC-BUGIS", "10", "0")]);
    brought(&s, "stock_levels", &LEVELS, &rows, json!({}), "a").await;
    brought(
        &s,
        "stock_costs",
        &PRODUCTS,
        &costs("26.00"),
        json!({}),
        "b",
    )
    .await;
    assert_eq!(valued(&s, "SHOE-42").await, ("10".into(), 26_000));
    let again = file(&LEVELS, &[level("SHOE-42", "LOC-BUGIS", "11", "0")]);
    let (seen, done) = brought(&s, "stock_levels", &LEVELS, &again, json!({}), "c").await;
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("what you counted now is a count"),
        "{seen}"
    );
    assert_eq!(done["counts"], json!({"skipped": 1}), "{done}");
    assert_eq!(valued(&s, "SHOE-42").await, ("10".into(), 26_000));
    // by hand the same is said, and not that a cost is wanted
    let by_hand = json!({"cost_later": true, "lines": [{"location": "LOC-BUGIS", "sku": "SHOE-42", "quantity": "1"}]});
    refused(
        &run(&s.g, "owner", "stock.open", by_hand, "hand").await,
        "stock.open-after-movements",
    );
}

/// Goods sold without a cost are a question. More of them, without a cost too, are no answer; a later inventory file that has the
/// cost is one, for exactly what is there.
#[tokio::test]
async fn the_question_about_a_cost_stays_until_there_is_one() {
    let s = first_day().await;
    let open = "select count(*) from control.task where kind = 'no-cost' and status = 'open'";
    let here = file(&LEVELS, &[level("SHOE-42", "LOC-BUGIS", "10", "0")]);
    brought(&s, "stock_levels", &LEVELS, &here, json!({}), "a").await;
    let sale = json!({"location": "LOC-BUGIS", "lines": [{"sku": "SHOE-42", "quantity": "1", "unit_price": "54.50", "tax_code": "SR"}],
                      "payments": [{"method": "cash", "amount": "54.50"}]});
    ok(&s.g, "owner", "sale.record", sale, "sold").await;
    for worker in ["one", "two"] {
        s.g.run_job("stock.no-cost", worker).await.unwrap();
    }
    assert_eq!(count(&s, open).await, 1);
    let there = file(&LEVELS, &[level("SHOE-42", "LOC-ORCHARD", "2", "0")]);
    brought(&s, "stock_levels", &LEVELS, &there, json!({}), "b").await;
    assert_eq!(count(&s, open).await, 1, "still without a cost");
    let both = file(
        &LEVELS,
        &[
            level("SHOE-42", "LOC-BUGIS", "9", "0"),
            level("SHOE-42", "LOC-ORCHARD", "2", "0"),
        ],
    );
    let cost = json!({"unit_cost": "26.00"});
    let (seen, done) = brought(&s, "stock_levels", &LEVELS, &both, cost, "c").await;
    assert_eq!(done["counts"], json!({"applied": 2}), "{seen} {done}");
    assert_eq!(valued(&s, "SHOE-42").await, ("11".into(), 28_600));
    assert_eq!(count(&s, open).await, 0);
}

/// A list somebody wrote from the shelf has no column for what is sold already, and may name what isn't in the books yet.
#[tokio::test]
async fn a_shelf_list_made_by_hand() {
    let s = first_day().await;
    let heads = ["SKU", "Location", "On hand"];
    let rows: Vec<Vec<String>> = [
        ["SHOE-42", "LOC-BUGIS", " 7 "],
        ["SHOE-99", "LOC-BUGIS", "3"],
    ]
    .iter()
    .map(|row| row.iter().map(ToString::to_string).collect())
    .collect();
    let (seen, done) = brought(&s, "stock_levels", &heads, &rows, json!({}), "a").await;
    let note = seen["rows"][0]["note"].as_str().unwrap();
    assert!(
        note.contains("nothing is taken off") && note.contains("no cost yet"),
        "{seen}"
    );
    assert!(
        seen["rows"][1]["reason"]
            .as_str()
            .unwrap()
            .contains("no SKU SHOE-99 here: bring in the products first"),
        "{seen}"
    );
    assert_eq!(done["counts"], json!({"applied": 1, "failed": 1}), "{done}");
    assert_eq!(valued(&s, "SHOE-42").await.0, "7");
}

/// The inventory file has no cost and the product file no place: brought in one after the other they are one file with both.
#[tokio::test]
async fn two_files_as_exported() {
    let s = first_day().await;
    let rows = file(
        &LEVELS,
        &[
            level("SHOE-42", "LOC-BUGIS", "10", "3"),
            level("SHOE-42", "LOC-ORCHARD", "2", "0"),
        ],
    );
    let (seen, _) = brought(&s, "stock_levels", &LEVELS, &rows, json!({}), "a").await;
    assert!(
        seen["rows"][0]["note"]
            .as_str()
            .unwrap()
            .contains("stock_costs"),
        "{seen}"
    );
    assert_eq!(valued(&s, "SHOE-42").await, ("9".into(), 0));
    let (seen, _) = brought(
        &s,
        "stock_levels",
        &LEVELS,
        &file(&LEVELS, &[level("SHOE-42", "LOC-BUGIS", "7", "0")]),
        json!({}),
        "b",
    )
    .await;
    assert_eq!(
        seen["rows"][0]["outcome"], "skipped",
        "next week's file doesn't bring them in again: {seen}"
    );
    let (seen, done) = brought(
        &s,
        "stock_costs",
        &PRODUCTS,
        &costs("26.00"),
        json!({}),
        "c",
    )
    .await;
    assert!(
        seen["rows"][1]["reason"]
            .as_str()
            .unwrap()
            .contains("further picture"),
        "{seen}"
    );
    assert_eq!(seen["rows"][2]["reason"], "it has a cost already");
    assert_eq!(
        (done["counts"].clone(), valued(&s, "SHOE-42").await),
        (json!({"applied": 1, "skipped": 2}), ("9".into(), 23_400))
    );
    assert_eq!(minor(&s, "OPENING").await, -23_400);
}

#[tokio::test]
async fn units_without_a_cost_are_said_to_be() {
    let s = first_day().await;
    let line = |sku: &str| json!([{"location": "LOC-BUGIS", "sku": sku, "quantity": "5"}]);
    refused(
        &run(
            &s.g,
            "owner",
            "stock.open",
            json!({"lines": line("SHOE-42")}),
            "o1",
        )
        .await,
        "stock.unit-cost",
    );
    ok(
        &s.g,
        "owner",
        "stock.open",
        json!({"lines": line("SHOE-42"), "cost_later": true}),
        "o2",
    )
    .await;
    // it has a cost already: at a place that has none of it yet, units without one would halve it; where it is, that is said first
    let elsewhere = json!({"cost_later": true, "lines": [{"location": "LOC-ORCHARD", "sku": "BAG-1", "quantity": "1"}]});
    refused(
        &run(&s.g, "owner", "stock.open", elsewhere, "o3-b").await,
        "stock.has-cost",
    );
    refused(
        &run(
            &s.g,
            "owner",
            "stock.open",
            json!({"lines": line("BAG-1"), "cost_later": true}),
            "o3",
        )
        .await,
        "stock.open-after-movements",
    );
    let mut costed = line("SHOE-43");
    costed[0]["unit_cost"] = json!("26.00");
    assert!(
        invalid(
            &run(
                &s.g,
                "owner",
                "stock.open",
                json!({"lines": costed, "cost_later": true}),
                "o4"
            )
            .await
        )
        .contains("cost_later is for goods")
    );
    let listed =
        s.g.read_as(&who("owner"), "stock.uncosted", &Map::new())
            .await;
    assert!(format!("{listed:?}").contains("SHOE-42"), "{listed:?}");
}

#[tokio::test]
async fn what_an_inventory_file_can_t_say() {
    let s = first_day().await;
    for (n, (row, words)) in [
        (
            level("SHOE-42", "LOC-BUGIS", "1", "3"),
            "1 on hand and 3 sold already",
        ),
        (
            level("SHOE-42", "The Moon", "1", "0"),
            "no location The Moon",
        ),
        (level("SHOE-42", "LOC-BUGIS", "many", "0"), "no number"),
        (level("", "LOC-BUGIS", "1", "0"), "no name"),
    ]
    .into_iter()
    .enumerate()
    {
        let rows = file(&LEVELS, &[row, level("SHOE-43", "LOC-BUGIS", "4", "0")]);
        let (seen, done) = brought(
            &s,
            "stock_levels",
            &LEVELS,
            &rows,
            json!({"unit_cost": "10.00"}),
            &format!("l{n}"),
        )
        .await;
        assert!(
            seen["rows"][0]["reason"].as_str().unwrap().contains(words),
            "{words}: {seen}"
        );
        assert_eq!(
            (
                done["counts"]["failed"].as_i64(),
                done["counts"][if n == 0 { "applied" } else { "skipped" }].as_i64()
            ),
            (Some(1), Some(1)),
            "the rest is opened, once: {done}"
        );
    }
}

/// A cost is one for the whole business: the manager of one shop is told so.
#[tokio::test]
async fn costs_need_every_shop() {
    let s = first_day().await;
    let rows = file(
        &LEVELS,
        &[
            level("SHOE-42", "LOC-BUGIS", "3", "0"),
            level("SHOE-42", "LOC-ORCHARD", "2", "0"),
        ],
    );
    brought(&s, "stock_levels", &LEVELS, &rows, json!({}), "a").await;
    let (_, seen) = looked(
        &s,
        "mia",
        "stock_costs",
        &PRODUCTS,
        &costs("26.00"),
        json!({}),
        "b",
    )
    .await;
    assert!(
        seen["rows"][0]["note"]
            .as_str()
            .unwrap()
            .contains("who sees every shop"),
        "{seen}"
    );
    assert_eq!(seen["rows"][0]["rule"], "stock.open-elsewhere", "{seen}");
}

// ---------------------------------------------------------------- a shop that has sold before its first day

const ORDERS: [&str; 17] = [
    "Name",
    "Financial Status",
    "Paid at",
    "Fulfillment Status",
    "Currency",
    "Subtotal",
    "Shipping",
    "Taxes",
    "Total",
    "Created at",
    "Lineitem quantity",
    "Lineitem name",
    "Lineitem price",
    "Lineitem sku",
    "Payment Method",
    "Refunded Amount",
    "Id",
];

/// An order of one pair at 109.00, its tax in it, paid on this day of December at ten.
fn ordered(name: &str, day: &str) -> Vec<String> {
    let at = format!("2026-12-{day} 10:00:00 +0800");
    let id = format!("51200000{}", name.trim_start_matches('#'));
    [
        name,
        "paid",
        &at,
        "",
        "SGD",
        "109.00",
        "0.00",
        "9.00",
        "109.00",
        &at,
        "1",
        "Shoe - 42",
        "109.00",
        "SHOE-42",
        "Shop Payments",
        "0.00",
        &id,
    ]
    .map(String::from)
    .to_vec()
}

async fn orders(s: &Shop, rows: &[Vec<String>], place: &str, key: &str) -> (Value, Value) {
    let fixed = json!({"source": "web", "location": place, "tax_code": "SR", "method.shop-payments": "card"});
    brought(s, "orders", &ORDERS, rows, fixed, key).await
}

/// A row of a payout of Wednesday 16 December, with the day it happened.
fn moved_on<'a>(at: &'a str, mut row: Vec<(&'a str, &'a str)>) -> Vec<(&'a str, &'a str)> {
    row[0].1 = at;
    row[4].1 = "2026-12-16";
    row
}

const LAST_WEEK: &str = "2026-12-09 10:00:00 +0800";
const MONDAY: &str = "2026-12-14 10:00:00 +0800";
const TUESDAY: &str = "2026-12-15 10:00:00 +0800";

/// The shelf of a shop as it was counted on the morning of this day of December: pairs at 20.00.
async fn opened(s: &Shop, place: &str, sku: &str, quantity: &str, day: &str) {
    let shelf = json!({"effective_at": format!("2026-12-{day}T00:00:00+08:00"),
        "lines": [{"location": place, "sku": sku, "quantity": quantity, "unit_cost": "20.00"}]});
    ok(
        &s.g,
        "owner",
        "stock.open",
        shelf,
        &format!("open-{place}-{sku}"),
    )
    .await;
}

/// Money from one account into another.
async fn posted(s: &Shop, from: &str, into: &str, cents: i64, day: &str, key: &str) {
    let lines = json!([{"account": from, "amount_minor": -cents, "currency": "SGD"},
                       {"account": into, "amount_minor": cents, "currency": "SGD"}]);
    let at = format!("2026-12-{day}T00:00:00+08:00");
    ok(
        &s.g,
        "owner",
        "journal.post",
        json!({"kind": "money", "effective_at": at, "lines": lines}),
        key,
    )
    .await;
}

async fn pairs(s: &Shop) -> i64 {
    count(s, "select sum(b.quantity_posted)::bigint from kernel.balance b join kernel.account a on a.business_id = b.business_id \
              and a.id = b.account_id join kernel.item_variant v on v.business_id = b.business_id and v.id = b.variant_id \
              where a.code in ('LOC-BUGIS', 'LOC-ORCHARD') and v.sku = 'SHOE-42'").await
}

/// Last week's ten orders at 86.50, each less a fee of 2.50: 840.00 that the platform owes on Monday morning.
fn last_week() -> Vec<Vec<(&'static str, &'static str)>> {
    [
        "#0910", "#0911", "#0912", "#0913", "#0914", "#0915", "#0916", "#0917", "#0918", "#0919",
    ]
    .map(|name| {
        moved_on(
            LAST_WEEK,
            moved("P1", "charge", name, "86.50", "2.50", "84.00"),
        )
    })
    .to_vec()
}

/// The day by hand (IMP-026). On Monday 14 December the bank has 1,500.00, the platform owes 840.00, and twenty pairs at 20.00 are on the
/// shelf, without what was sold. Three new orders at 109.00 with a fee of 3.00; 30.00 of an old one given back on Tuesday. Wednesday's payout
/// is 840.00 - 30.00 + 318.00 = 1,128.00. So the bank has 2,628.00, and the clearing account the 30.00 that nobody has booked yet.
#[tokio::test]
async fn a_shop_that_has_sold_before_its_first_day() {
    let s = first_day().await;
    posted(&s, "OPENING", "BANK", 150_000, "13", "bank").await;
    posted(&s, "OPENING", "PLATFORM-CLEARING", 84_000, "13", "owed").await;
    opened(&s, "LOC-BUGIS", "SHOE-42", "20", "14").await;
    let old = (910..920).map(|n| ordered(&format!("#0{n}"), "09"));
    let new = (1001..1004).map(|n| ordered(&format!("#{n}"), "14"));
    let (seen, done) = orders(&s, &old.chain(new).collect::<Vec<_>>(), "LOC-BUGIS", "o").await;
    assert_eq!(
        done["counts"],
        json!({"applied": 3, "skipped": 10}),
        "{done}"
    );
    assert_eq!(
        seen["rows"][0]["reason"],
        "paid on 2026-12-09, before your first day, 2026-12-14: what the platform owed you on that morning has it",
        "{seen}"
    );
    assert_eq!(
        pairs(&s).await,
        17,
        "only what was sold since left the shelf"
    );

    let mut cells = last_week();
    cells.push(moved_on(
        TUESDAY,
        moved("P1", "refund", "#0915", "-30.00", "0.00", "-30.00"),
    ));
    for name in ["#1001", "#1002", "#1003"] {
        cells.push(moved_on(
            MONDAY,
            moved("P1", "charge", name, "109.00", "3.00", "106.00"),
        ));
    }
    let (seen, _) = payouts(&s, &cells, json!({"bank_net": "1128.00"}), "p").await;
    let row = &seen["rows"][0];
    assert!(
        row["note"]
            .as_str()
            .unwrap()
            .contains("10 of its rows are from before your first day: 840.00 comes out of what the platform owed you on that morning, and their fees, 25.00,"),
        "{seen}"
    );
    assert_eq!(
        row["asks"], "What were these? refund #0915 -30.00",
        "{seen}"
    );
    let asked = about_the_payout(&s).await.unwrap();
    assert!(
        asked.contains("nobody can place: refund #0915 -30.00. An order")
            && asked.contains("before your first day: post it out of PLATFORM-CLEARING into SALES")
            && !asked.contains("840.00"),
        "{asked}"
    );
    // 9.00 of fees, and the tax in them: 0.74. Last week's 25.00 are no cost of this week
    for (account, cents) in [
        ("BANK", 262_800),
        ("PLATFORM-CLEARING", 3_000),
        ("OPENING", -274_000),
        ("SALES", -30_000),
        ("GST-OUTPUT", -2_700),
        ("COGS", 6_000),
        ("FEES", 826),
        ("GST-INPUT", 74),
    ] {
        assert_eq!(minor(&s, account).await, cents, "{account}");
    }
    posted(&s, "PLATFORM-CLEARING", "SALES", 3_000, "15", "back").await;
    assert_eq!(minor(&s, "PLATFORM-CLEARING").await, 0);
    // the same payout again is the same payout, though last week's rows were booked at their net
    let (_, again) = payouts(&s, &cells, json!({}), "again").await;
    assert_eq!(again["counts"], json!({"skipped": 14}), "{again}");
}

/// Who never said what the platform owed is asked for it, with the sum; and once it is in the books, no more (IMP-027).
#[tokio::test]
async fn what_the_platform_owed_is_asked_for_once() {
    let s = first_day().await;
    opened(&s, "LOC-BUGIS", "SHOE-42", "20", "14").await;
    let (seen, _) = payouts(&s, &last_week(), json!({}), "a").await;
    assert!(
        seen["rows"][0]["asks"]
            .as_str()
            .unwrap()
            .contains("10 rows from before your first day, 840.00: the books don't say what the platform owed you"),
        "{seen}"
    );
    let asked = about_the_payout(&s).await.unwrap();
    assert!(
        asked.contains("10 of its rows, 840.00 together, are from before your first day")
            && asked.contains("into PLATFORM-CLEARING, out of OPENING")
            && !asked.contains("nobody can place"),
        "{asked}"
    );
    posted(&s, "OPENING", "PLATFORM-CLEARING", 92_400, "14", "owed").await;
    let late = [moved_on(
        LAST_WEEK,
        moved("P2", "charge", "#0920", "86.50", "2.50", "84.00"),
    )];
    let (seen, _) = payouts(&s, &late, json!({}), "b").await;
    assert!(seen["rows"][0]["asks"].is_null(), "{seen}");
    assert_eq!(
        count(
            &s,
            "select count(*) from control.task where subject_key like 'sales.payout:%'"
        )
        .await,
        1
    );
    assert_eq!(minor(&s, "PLATFORM-CLEARING").await, 0);
}

/// An old order given back whole since: its charge is from before the first day and its refund isn't, so they don't come to nothing (IMP-027).
#[tokio::test]
async fn an_old_order_given_back_whole_is_asked_about() {
    let s = first_day().await;
    posted(&s, "OPENING", "PLATFORM-CLEARING", 8_400, "13", "owed").await;
    opened(&s, "LOC-BUGIS", "SHOE-42", "20", "14").await;
    let charge = moved("P1", "charge", "#0910", "86.50", "2.50", "84.00");
    let refund = moved("P1", "refund", "#0910", "-86.50", "0.00", "-86.50");
    let cells = [moved_on(LAST_WEEK, charge), moved_on(TUESDAY, refund)];
    let (seen, _) = payouts(&s, &cells, json!({}), "a").await;
    assert_eq!(
        seen["rows"][0]["asks"],
        "What were these? refund #0910 -86.50"
    );
    let asked = about_the_payout(&s).await.unwrap();
    assert!(asked.contains("refund #0910 -86.50"), "{asked}");
    assert_eq!(minor(&s, "PLATFORM-CLEARING").await, 8_650);
}

/// Last week's payout is in the bank's opening figure; the platform's fee of last week is nobody's question either.
#[tokio::test]
async fn a_payout_of_before_the_first_day() {
    let s = first_day().await;
    posted(&s, "OPENING", "PLATFORM-CLEARING", 8_400, "13", "owed").await;
    opened(&s, "LOC-BUGIS", "SHOE-42", "20", "14").await;
    let mut before = moved_on(
        LAST_WEEK,
        moved("P0", "charge", "#0901", "86.50", "2.50", "84.00"),
    );
    before[4].1 = "2026-12-11";
    let (seen, done) = payouts(&s, &[before], json!({}), "a").await;
    assert_eq!(done["counts"], json!({"skipped": 1}), "{done}");
    assert_eq!(
        seen["rows"][0]["reason"],
        "paid out on 2026-12-11, before your first day, 2026-12-14: what your bank had on that morning has it"
    );
    let cells = [
        moved_on(
            LAST_WEEK,
            moved("P1", "charge", "#0910", "86.50", "2.50", "84.00"),
        ),
        moved_on(
            LAST_WEEK,
            moved("P1", "bill payment", "", "-5.00", "0.00", "-5.00"),
        ),
    ];
    let (seen, _) = payouts(&s, &cells, json!({}), "b").await;
    assert!(seen["rows"][0]["asks"].is_null(), "{seen}");
    assert_eq!(about_the_payout(&s).await, None);
    assert_eq!(minor(&s, "BANK").await, 7_900);
    // without the day it happened nobody can tell: it is asked about, as before
    let mut untold = moved("P2", "charge", "#0911", "86.50", "2.50", "84.00");
    untold[0].1 = "";
    untold[4].1 = "2026-12-16";
    payouts(&s, &[untold], json!({}), "c").await;
    let asked = about_the_payout(&s).await.unwrap();
    assert!(asked.contains("charge #0911 86.50"), "{asked}");
}

/// Two shelves opened on two days, and a week's file that comes late: each order goes by its own shelf. A sale by hand goes by none (IMP-028).
#[tokio::test]
async fn each_shelf_has_its_first_day() {
    let s = first_day().await;
    opened(&s, "LOC-BUGIS", "SHOE-42", "20", "14").await;
    opened(&s, "LOC-ORCHARD", "SHOE-42", "10", "15").await;
    // midnight at the shop is the day before at Greenwich: the day is the shop's
    let mut midnight = ordered("#1002", "14");
    midnight[2] = "2026-12-13 16:00:00 +0000".into();
    let week = [
        ordered("#1001", "13"),
        midnight,
        ordered("#1003", "14"),
        ordered("#1004", "16"),
    ];
    let (_, done) = orders(&s, &week, "loc-bugis", "a").await;
    assert_eq!(
        done["counts"],
        json!({"applied": 3, "skipped": 1}),
        "{done}"
    );
    let there = [ordered("#2001", "14"), ordered("#2002", "15")];
    let (seen, done) = orders(&s, &there, "LOC-ORCHARD", "b").await;
    assert_eq!(
        done["counts"],
        json!({"applied": 1, "skipped": 1}),
        "{done}"
    );
    assert!(
        seen["rows"][0]["reason"]
            .as_str()
            .unwrap()
            .starts_with("paid on 2026-12-14, before LOC-ORCHARD was opened on 2026-12-15"),
        "{seen}"
    );
    // its row in the payout is of a day the books have: it is asked about
    let row = moved_on(
        MONDAY,
        moved("P1", "charge", "#2001", "109.00", "3.00", "106.00"),
    );
    payouts(&s, &[row], json!({}), "p").await;
    let asked = about_the_payout(&s).await.unwrap();
    assert!(asked.contains("charge #2001 109.00"), "{asked}");
    let by_hand = json!({"location": "LOC-BUGIS", "effective_at": "2026-12-10T12:00:00+08:00",
        "lines": [{"sku": "SHOE-42", "quantity": "1", "unit_price": "109.00", "tax_code": "SR"}],
        "payments": [{"method": "cash", "amount": "109.00"}]});
    ok(&s.g, "owner", "sale.record", by_hand, "hand").await;
    assert_eq!(pairs(&s).await, 20 - 3 - 1 + 10 - 1);
    // and that sale, entered since, doesn't make it a shop that ran before
    let (_, done) = orders(&s, &[ordered("#0999", "12")], "LOC-BUGIS", "c").await;
    assert_eq!(done["counts"], json!({"skipped": 1}), "{done}");
}

/// A shop that ran already and opens an article it had forgotten has no first day on that account. And an opening that was undone tells none.
#[tokio::test]
async fn an_article_opened_late_is_no_first_day() {
    let s = first_day().await;
    sold(&s, "#1", "1", "1", "109.00").await;
    opened(&s, "LOC-BUGIS", "SHOE-42", "20", "14").await;
    let (_, done) = orders(&s, &[ordered("#0999", "12")], "LOC-BUGIS", "a").await;
    assert_eq!(done["counts"], json!({"applied": 1}), "{done}");

    let s = first_day().await;
    opened(&s, "LOC-BUGIS", "SHOE-42", "20", "11").await;
    ok(
        &s.g,
        "owner",
        "event.reverse",
        json!({"event": "open-LOC-BUGIS-SHOE-42"}),
        "undo",
    )
    .await;
    opened(&s, "LOC-BUGIS", "SHOE-43", "20", "14").await;
    let mut order = ordered("#0998", "12");
    order[13] = "SHOE-43".into();
    let (_, done) = orders(&s, &[order], "LOC-BUGIS", "a").await;
    assert_eq!(done["counts"], json!({"skipped": 1}), "{done}");
}

/// The database's administrator, who alone may leave the checks out while rows are laid by SQL.
async fn admin(db: &TestDb) -> sqlx::PgPool {
    let values = db.env(Role::Admin);
    let settings = ledger_kernel::Settings::from_lookup(Role::Admin, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap();
    ledger_kernel::connect(&settings, 1).await.unwrap()
}

/// The first day is asked for each page of a file and each payout: it reads neither the shop's papers nor its shelf. Forty articles opened one
/// by one and a thousand sales are laid beside by SQL; what is read is counted for an ordinary day, for a day of before, and for one payout (IMP-029).
#[tokio::test]
async fn the_first_day_is_found_without_reading_the_shop() {
    let s = first_day().await;
    opened(&s, "LOC-BUGIS", "SHOE-42", "20", "14").await;
    let (_, done) = orders(&s, &[ordered("#1001", "14")], "LOC-BUGIS", "o").await;
    assert_eq!(done["counts"], json!({"applied": 1}), "{done}");
    let mut tx = admin(&s.db).await.begin().await.unwrap();
    for (what, laid, sql) in [
        (
            "no trigger",
            0,
            "set local session_replication_role = replica",
        ),
        (
            "openings",
            40,
            "create temporary table opened on commit drop as select e.id as was, uuidv7() as id from kernel.entry e, generate_series(1, 40) \
            where e.kind = 'quantity' and exists (select 1 from kernel.entry_line l join kernel.account a on a.business_id = l.business_id \
            and a.id = l.account_id where l.business_id = e.business_id and l.entry_id = e.id and a.code = 'BND-OPENING')",
        ),
        (
            "their entries",
            40,
            "insert into kernel.entry select (jsonb_populate_record(e, jsonb_build_object('id', o.id))).* \
            from opened o join kernel.entry e on e.id = o.was",
        ),
        (
            "their lines",
            80,
            "insert into kernel.entry_line select (jsonb_populate_record(l, jsonb_build_object('entry_id', o.id))).* \
            from opened o join kernel.entry_line l on l.entry_id = o.was",
        ),
        (
            "sales",
            1000,
            "create temporary table sales on commit drop as select d.id as was, uuidv7() as id, g from kernel.document d, \
            generate_series(1, 1000) g where d.doc_type = 'sale'",
        ),
        (
            "their papers",
            1000,
            "insert into kernel.document select (jsonb_populate_record(d, jsonb_build_object('id', o.id, 'number', 'X-' || o.g, \
            'outside_ref', 'x-' || o.g))).* from sales o join kernel.document d on d.id = o.was",
        ),
        (
            "the entries of their goods",
            1000,
            "insert into kernel.entry select (jsonb_populate_record(e, jsonb_build_object('id', uuidv7(), \
            'document_id', o.id))).* from sales o join kernel.entry e on e.document_id = o.was and e.kind = 'quantity'",
        ),
        (
            "the lines of their goods",
            2000,
            "insert into kernel.entry_line select (jsonb_populate_record(l, jsonb_build_object('entry_id', n.id))).* \
            from sales o join kernel.entry n on n.document_id = o.id join kernel.entry e on e.document_id = o.was and e.kind = 'quantity' \
            join kernel.entry_line l on l.entry_id = e.id",
        ),
        ("the planner's figures", 0, "analyze"),
        ("back", 0, "set local session_replication_role = origin"),
    ] {
        let done = sqlx::raw_sql(sql).execute(&mut *tx).await.unwrap();
        assert!(
            laid == 0 || done.rows_affected() == laid,
            "{what}: {done:?}"
        );
    }
    sqlx::query(
        "select set_config('ledger.business_id', id::text, true), set_config('ledger.scope', 'all', true), \
                set_config('ledger.command', 'payout.record', true) from foundation.business",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let read = "select coalesce(sum(coalesce(seq_tup_read, 0) + coalesce(idx_tup_fetch, 0)), 0)::bigint from pg_stat_xact_user_tables \
                where (schemaname, relname) in (('kernel', 'document'), ('kernel', 'entry'), ('kernel', 'entry_line'))";
    let asked = |at: &str| json!({"location": "LOC-BUGIS", "moments": [at]});
    let row = json!({"kind": "charge", "order": "#1002", "amount": "109.00", "fee": "3.00", "platform_type": "charge",
                     "happened_at": "2026-12-15T10:00:00+08:00"});
    let payout = json!({"reference": "P1", "paid_on": "2026-12-16", "source": "web", "net": "106.00", "transactions": [row]});
    let mut counted = Vec::new();
    for (sql, about, says, most) in [
        (
            "select mod_sales.before_first_day($1)",
            asked("2026-12-15T10:00:00+08:00"),
            None,
            40,
        ),
        // two lines and an entry for each opening, looked at twice, for the shelf and for the books: not the thousand sales
        (
            "select mod_sales.before_first_day($1)",
            asked("2026-12-09T10:00:00+08:00"),
            Some("2026-12-14"),
            900,
        ),
        ("select mod_sales.payout($1)", payout, None, 100),
    ] {
        let before: i64 = sqlx::query_scalar(read).fetch_one(&mut *tx).await.unwrap();
        let said: Value = sqlx::query_scalar(sql)
            .bind(&about)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        let after: i64 = sqlx::query_scalar(read).fetch_one(&mut *tx).await.unwrap();
        assert_eq!(said["first_day"].as_str(), says, "{said}");
        counted.push((after - before, most));
    }
    assert!(
        counted.iter().all(|(rows, most)| rows <= most),
        "rows read, and the most there may be, with 41 openings and 1,001 sales: {counted:?}"
    );
}

/// A file of a hundred articles brought into a shop that knows three thousand: each row is found by its own codes, not by reading everybody's
/// (IMP-030). And two lines that differ in one word are two, each there once. The shop's articles and the file are laid by SQL.
#[tokio::test]
async fn a_file_finds_its_articles_without_reading_the_shop() {
    let s = first_day().await;
    let mut tx = admin(&s.db).await.begin().await.unwrap();
    for (what, laid, sql) in [
        (
            "no trigger",
            0,
            "set local session_replication_role = replica",
        ),
        (
            "articles",
            3000,
            "create temporary table many on commit drop as select uuidv7() as id, uuidv7() as item, g from generate_series(1, 3000) g",
        ),
        (
            "their items",
            3000,
            "insert into kernel.item select (jsonb_populate_record(i, jsonb_build_object('id', m.item, 'code', 'M-' || m.g))).* \
               from kernel.item i cross join many m where i.code = 'SHOE'",
        ),
        (
            "their names",
            3000,
            "insert into kernel.item_version select (jsonb_populate_record(n, jsonb_build_object('item_id', m.item))).* \
               from kernel.item_version n join kernel.item i on i.id = n.item_id cross join many m where i.code = 'SHOE'",
        ),
        (
            "their variants",
            3000,
            "insert into kernel.item_variant select (jsonb_populate_record(v, jsonb_build_object('id', m.id, 'item_id', m.item, 'sku', 'M-' || m.g))).* \
               from kernel.item_variant v cross join many m where v.sku = 'SHOE-42'",
        ),
        (
            "the platform's codes",
            3000,
            "insert into kernel.external_id (business_id, source, external_id, record_type, record_id, record_code, created_event_id) \
             select v.business_id, 'web.variant', 'm-' || m.g || ' - ' || m.g, 'variant', m.id, v.sku, v.created_event_id \
               from many m join kernel.item_variant v on v.id = m.id",
        ),
        (
            "a file",
            100,
            "insert into control.import_row (business_id, batch_code, row_no, cells) \
             select v.business_id, 'IMP-900001', m.g, jsonb_build_array('m-' || m.g, 'Shoe ' || m.g, m.g::text, 'M-' || m.g, '1') \
               from many m join kernel.item_variant v on v.id = m.id where m.g <= 100",
        ),
        (
            "and two lines with one SKU, or none",
            2,
            "insert into control.import_row (business_id, batch_code, row_no, cells) \
             select b.id, 'IMP-900002', x.n, x.cells from foundation.business b, \
                    (values (1, '[\"a\", \"Red\", null, null, \"1\"]'::jsonb), (2, '[\"a\", \"Blue\", null, null, \"1\"]')) x(n, cells)",
        ),
        ("the planner's figures", 0, "analyze"),
        ("back", 0, "set local session_replication_role = origin"),
        (
            "the session",
            1,
            "select set_config('ledger.business_id', id::text, true), set_config('ledger.scope', 'all', true) from foundation.business",
        ),
    ] {
        let done = sqlx::raw_sql(sql).execute(&mut *tx).await.unwrap();
        assert!(
            laid == 0 || done.rows_affected() == laid,
            "{what}: {done:?}"
        );
    }
    let asked = |batch: &str, more: Value| {
        let mut asked = json!({"batch": batch, "source": "web", "sku": 4});
        for (name, value) in more.as_object().unwrap() {
            asked[name] = value.clone();
        }
        asked
    };
    let lines = json!({"order": 1, "item_words": 2, "quantity": 5});
    let rows: Vec<i64> = (1..=100).collect();
    let products = json!({"handle": 1, "title": 2, "option1": 3, "rows": rows});
    let read = "select coalesce(sum(coalesce(seq_tup_read, 0) + coalesce(idx_tup_fetch, 0)), 0)::bigint from pg_stat_xact_user_tables \
                where schemaname = 'kernel' and relname in ('external_id', 'item_variant')";
    let mut counted = Vec::new();
    // what is asked, how many answers there are, and the most rows read. A page of products reads the platform's codes once as a whole
    for (sql, about, answers, most) in [
        (
            "select count(*) from mod_sales.file_items($1) where ours is not null",
            asked("IMP-900001", lines.clone()),
            100,
            1000,
        ),
        (
            "select count(*) from mod_sales.file_items($1)",
            asked("IMP-900002", lines),
            2,
            1000,
        ),
        (
            "select count(*) from jsonb_each(mod_sales.products_known($1) -> 'rows') r where r.value #>> '{known,sku}' = 'M-' || r.key",
            asked("IMP-900001", products),
            100,
            20_000,
        ),
        (
            "select count(*) from kernel.item_variant v join kernel.item i on i.business_id = v.business_id and i.id = v.item_id \
              where i.business_id = foundation.current_business() and upper(i.code) = $1 ->> 'item'",
            json!({"item": "M-7"}),
            1,
            10,
        ),
    ] {
        let before: i64 = sqlx::query_scalar(read).fetch_one(&mut *tx).await.unwrap();
        let there: i64 = sqlx::query_scalar(sql)
            .bind(&about)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        let after: i64 = sqlx::query_scalar(read).fetch_one(&mut *tx).await.unwrap();
        assert_eq!(there, answers, "{sql}");
        counted.push((after - before, most));
    }
    assert!(
        counted.iter().all(|(rows, most)| rows <= most),
        "rows read, and the most there may be, with three thousand articles: {counted:?}"
    );
}
