//! Payouts through the gate (milestone M8, task 5d; design `m8-shop-track.md`, section 24.3): the stock and sales
//! modules wired, the reference country packs and the stock and sales packs installed, as tasks 5a to 5c's tests.
//! Case SAL-012 at level 1. Written before the code.
//!
//! The command: `payout.record` (`reference`, `paid_on`, `transactions` [{`kind`, `order`, `amount`, `fee`, `net`}],
//! `net`, `source`, `currency`), in the sales module's group `payouts`, granted to managers and landing in the root
//! unit. The rule words, each refused (exit 2): `payout.line-differs` and `payout.net-differs`, naming the figures,
//! and `payout.duplicate`, naming the PO- and its status. The answer: `document`, `gross_minor`,
//! `fee_minor`, `fee_tax_minor`, `net_minor`, `clearing_after_minor`, `unmatched`, `fee_tax_code`, and
//! `fee_tax_code_from` when the fee's code starts after `paid_on`.
#![cfg(all(feature = "mod-sales", feature = "mod-stock"))]

mod support;

use ledger_api::{CommandRequest, ErrorBody, ErrorCode, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Value, json};
use sqlx::Row;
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

fn forbidden(reply: &Reply) {
    assert_eq!(error(reply).code, ErrorCode::Forbidden, "{reply:?}");
}

async fn installed(gate: &Gate, path: &str) {
    let manifest = Manifest::parse(&pack_text(path)).unwrap();
    let outcome = install(gate, &manifest, false, None).await;
    assert!(
        matches!(outcome, Outcome::Installed { .. }),
        "{path}: {outcome:?}"
    );
}

/// A gate over a pool of its own, as a second worker of the service has.
async fn own_gate(db: &TestDb) -> Gate {
    let env = db.env(Role::App);
    let settings = ledger_kernel::Settings::from_lookup(Role::App, |name| {
        env.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    })
    .unwrap();
    let pool = ledger_kernel::connect(&settings, 8).await.unwrap();
    Gate::open(pool).await.unwrap().with_modules(modules())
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

/// The shop of tasks 5a to 5c (Bugis Shoes: two shops, ten BAG-1 at 20.00 at LOC-BUGIS), with `ana` staff and
/// `mia` manager at SHOP-BUGIS and `max` manager at the root; the payout's accounts set, and the fee's code `TX` from
/// 2023-01-01. Two online sales from `shopee`, its orders 1001 (S-000001) and 1002 (S-000002).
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
               "lines": [{"sku": "BAG-1", "quantity": "10", "unit_cost": "20.00"}]}),
        "r-bag",
    )
    .await;
    let s = Shop { db, g };
    for (order, price) in [("1001", "120.00"), ("1002", "65.00")] {
        ok(
            &s.g,
            "owner",
            "sale.record",
            json!({"location": "LOC-BUGIS", "source": "shopee", "outside_ref": order,
                   "lines": [{"sku": "BAG-1", "quantity": "1", "unit_price": price, "tax_code": "SR"}],
                   "payments": [{"method": "card", "amount": price}]}),
            &format!("sale-{order}"),
        )
        .await;
    }
    s
}

/// A row of the platform's statement; `order` left out when "".
fn row(kind: &str, order: &str, amount: &str, fee: &str) -> Value {
    let mut r = json!({"kind": kind, "amount": amount, "fee": fee});
    if !order.is_empty() {
        r["order"] = json!(order);
    }
    r
}

fn payout(reference: &str, paid_on: &str, rows: Vec<Value>, net: &str) -> Value {
    json!({"reference": reference, "paid_on": paid_on, "transactions": rows, "net": net})
}

/// 24.2.3's payout: charges 120.00 (fee 3.60) and 65.00 (fee 1.95), a refund -60.00 (fee 0.00); net 119.45.
fn the_rows() -> Vec<Value> {
    vec![
        row("charge", "1001", "120.00", "3.60"),
        row("charge", "1002", "65.00", "1.95"),
        row("refund", "1001", "-60.00", "0.00"),
    ]
}

async fn record(s: &Shop, inputs: Value, key: &str) -> Reply {
    run(&s.g, "owner", "payout.record", inputs, key).await
}

async fn recorded(s: &Shop, inputs: Value, key: &str) -> Value {
    ok(&s.g, "owner", "payout.record", inputs, key).await
}

async fn money(db: &TestDb, account: &str) -> i64 {
    sqlx::query_scalar(
        "select coalesce(sum(b.amount_posted_minor), 0)::bigint from kernel.balance b \
           join kernel.account a on a.business_id = b.business_id and a.id = b.account_id where a.code = $1",
    )
    .bind(account)
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

async fn events(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

async fn count_of(db: &TestDb, doc_type: &str) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.document where doc_type = $1")
        .bind(doc_type)
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

async fn status(db: &TestDb, number: &str) -> String {
    sqlx::query_scalar("select status from kernel.document where number = $1")
        .bind(number)
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// The money lines of a document's entries, first entry first: account and amount.
async fn money_lines(db: &TestDb, number: &str) -> Vec<(String, i64)> {
    sqlx::query(
        "select a.code, l.amount_minor from kernel.document d \
           join kernel.entry e on e.business_id = d.business_id and e.document_id = d.id \
           join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id \
           join kernel.account a on a.business_id = l.business_id and a.id = l.account_id \
          where d.number = $1 and e.kind = 'money' order by e.id, l.line_no",
    )
    .bind(number)
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|r| (r.get(0), r.get(1)))
    .collect()
}

/// The day of the entries of a document, in the business's zone, and whether each starts at midnight there.
async fn entry_days(db: &TestDb, number: &str) -> Vec<(String, bool)> {
    sqlx::query(
        "select (e.effective_at at time zone 'Asia/Singapore')::date::text, \
                (e.effective_at at time zone 'Asia/Singapore')::time = '00:00' \
           from kernel.document d join kernel.entry e on e.business_id = d.business_id and e.document_id = d.id \
          where d.number = $1 order by e.id",
    )
    .bind(number)
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|r| (r.get(0), r.get(1)))
    .collect()
}

/// A document's one line: description, quantity, total, code, rate, tax.
async fn fee_line(
    db: &TestDb,
    number: &str,
) -> (String, String, i64, Option<String>, Option<String>, i64) {
    let r = sqlx::query(
        "select l.description, l.quantity::text, l.total_minor, l.tax_code, l.tax_rate::text, l.tax_minor \
           from kernel.document d join kernel.document_line l on l.business_id = d.business_id and l.document_id = d.id \
          where d.number = $1 order by l.line_no",
    )
    .bind(number)
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(r.len(), 1, "one line");
    let r = &r[0];
    (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4), r.get(5))
}

/// A document's total and tax.
async fn totals(db: &TestDb, number: &str) -> (i64, i64) {
    let r = sqlx::query("select total_minor, tax_minor from kernel.document where number = $1")
        .bind(number)
        .fetch_one(&db.owner)
        .await
        .unwrap();
    (r.get(0), r.get(1))
}

/// The module's rows of a payout: line, kind, order, amount, fee, net, the document found.
async fn rows_of(
    db: &TestDb,
    number: &str,
) -> Vec<(i32, String, Option<String>, i64, i64, i64, Option<String>)> {
    sqlx::query(
        "select t.line_no, t.kind, t.order_ref, t.amount_minor, t.fee_minor, t.net_minor, o.number \
           from mod_sales.payout_transaction t \
           join kernel.document d on d.business_id = t.business_id and d.id = t.document_id \
           left join kernel.document o on o.business_id = t.business_id and o.id = t.order_document_id \
          where d.number = $1 order by t.line_no",
    )
    .bind(number)
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|r| {
        (
            r.get(0),
            r.get(1),
            r.get(2),
            r.get(3),
            r.get(4),
            r.get(5),
            r.get(6),
        )
    })
    .collect()
}

async fn unit_of(db: &TestDb, number: &str) -> String {
    sqlx::query_scalar(
        "select u.code from kernel.document d join foundation.org_unit u on u.business_id = d.business_id \
           and u.id = d.org_unit_id where d.number = $1",
    )
    .bind(number)
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

/// The business's day today and tomorrow, in its zone.
async fn days(db: &TestDb) -> (String, String, String) {
    let r = sqlx::query(
        "select (d - 7)::text, d::text, (d + 1)::text \
           from (select (now() at time zone 'Asia/Singapore')::date d) x",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    (r.get(0), r.get(1), r.get(2))
}

/// 24.2.3's figures: one event, PO-000001 in the root unit; clearing -125.00, bank +119.45, fees +5.09, input tax
/// +0.46, dated the start of paid_on; the fee line; the PO-'s total the fee and its GST; three rows kept.
#[tokio::test]
async fn the_payout_s_entries() {
    let s = shop().await;
    let clearing = money(&s.db, "PLATFORM-CLEARING").await;
    let before = events(&s.db).await;
    let mut inputs = payout("PAY-1", "2024-03-01", the_rows(), "119.45");
    inputs["source"] = json!("shopee");
    let result = recorded(&s, inputs, "p1").await;
    assert_eq!(result["document"], "PO-000001", "{result}");
    assert_eq!(
        (
            &result["gross_minor"],
            &result["fee_minor"],
            &result["fee_tax_minor"],
            &result["net_minor"]
        ),
        (&json!(12_500), &json!(555), &json!(46), &json!(11_945)),
        "{result}"
    );
    assert_eq!(result["fee_tax_code"], "TX", "{result}");
    assert_eq!(result["unmatched"], json!([]), "{result}");
    assert_eq!(
        result["clearing_after_minor"],
        json!(clearing - 12_500),
        "{result}"
    );
    assert_eq!(events(&s.db).await, before + 1);
    assert_eq!(
        money_lines(&s.db, "PO-000001").await,
        vec![
            ("PLATFORM-CLEARING".to_string(), -12_500),
            ("BANK".to_string(), 11_945),
            ("FEES".to_string(), 509),
            ("GST-INPUT".to_string(), 46),
        ]
    );
    assert_eq!(
        entry_days(&s.db, "PO-000001").await,
        vec![("2024-03-01".to_string(), true)]
    );
    assert_eq!(
        fee_line(&s.db, "PO-000001").await,
        (
            "platform fees".to_string(),
            "1.0000".to_string(),
            555,
            Some("TX".to_string()),
            Some("9.0000".to_string()),
            46
        )
    );
    assert_eq!(totals(&s.db, "PO-000001").await, (555, 46));
    assert_eq!(unit_of(&s.db, "PO-000001").await, "ROOT");
    assert_eq!(
        rows_of(&s.db, "PO-000001").await,
        vec![
            (
                1,
                "charge".into(),
                Some("1001".into()),
                12_000,
                360,
                11_640,
                Some("S-000001".into())
            ),
            (
                2,
                "charge".into(),
                Some("1002".into()),
                6_500,
                195,
                6_305,
                Some("S-000002".into())
            ),
            (
                3,
                "refund".into(),
                Some("1001".into()),
                -6_000,
                0,
                -6_000,
                Some("S-000001".into())
            ),
        ]
    );
}

/// SAL-012: a net that is not the rows' is refused, naming the difference; nothing is written, no number taken.
#[tokio::test]
async fn sal_012_a_net_that_differs() {
    let s = shop().await;
    let before = events(&s.db).await;
    let e = refused(
        &record(
            &s,
            payout("PAY-1", "2024-03-01", the_rows(), "118.45"),
            "p1",
        )
        .await,
        "payout.net-differs",
    );
    assert_eq!(e.facts["difference_minor"], json!(-100), "{e:?}");
    assert_eq!(e.facts["net_minor"], json!(11_845), "{e:?}");
    assert_eq!(e.facts["rows_net_minor"], json!(11_945), "{e:?}");
    assert!(e.message.contains("1.00"), "{}", e.message);
    assert_eq!(events(&s.db).await, before);
    assert_eq!(count_of(&s.db, "payout").await, 0);
    let result = recorded(
        &s,
        payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
        "p2",
    )
    .await;
    assert_eq!(result["document"], "PO-000001");
}

/// A row's net given must be its amount less its fee: refused, naming the row and both figures.
#[tokio::test]
async fn a_row_whose_net_differs() {
    let s = shop().await;
    let mut rows = the_rows();
    rows[1]["net"] = json!("63.00");
    let e = refused(
        &record(&s, payout("PAY-1", "2024-03-01", rows, "119.45"), "p1").await,
        "payout.line-differs",
    );
    assert_eq!(e.facts["row"], json!(2), "{e:?}");
    assert_eq!(e.facts["net_minor"], json!(6_300), "{e:?}");
    assert_eq!(e.facts["worked_out_minor"], json!(6_305), "{e:?}");
    assert_eq!(count_of(&s.db, "payout").await, 0);
}

/// A row without its net: worked out, and kept so.
#[tokio::test]
async fn a_row_without_its_net() {
    let s = shop().await;
    let mut rows = the_rows();
    rows[0]["net"] = json!("116.40");
    recorded(&s, payout("PAY-1", "2024-03-01", rows, "119.45"), "p1").await;
    let kept: Vec<i64> = rows_of(&s.db, "PO-000001")
        .await
        .iter()
        .map(|r| r.5)
        .collect();
    assert_eq!(kept, vec![11_640, 6_305, -6_000]);
}

/// A reference taken twice: `payout.duplicate`, naming the PO- and its status; still taken once it is reversed.
#[tokio::test]
async fn a_payout_twice() {
    let s = shop().await;
    recorded(
        &s,
        payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
        "p1",
    )
    .await;
    let e = refused(
        &record(
            &s,
            payout("PAY-1", "2024-03-02", the_rows(), "119.45"),
            "p2",
        )
        .await,
        "payout.duplicate",
    );
    assert_eq!(
        (&e.facts["document"], &e.facts["status"]),
        (&json!("PO-000001"), &json!("posted")),
        "{e:?}"
    );
    ok(
        &s.g,
        "owner",
        "event.reverse",
        json!({"event": "p1"}),
        "undo",
    )
    .await;
    let e = refused(
        &record(
            &s,
            payout("PAY-1", "2024-03-02", the_rows(), "119.45"),
            "p3",
        )
        .await,
        "document.outside-ref-undone",
    );
    assert_eq!(e.facts["document"], json!("PO-000001"), "{e:?}");
    assert_eq!(count_of(&s.db, "payout").await, 1);
    // who means it names the one it takes the place of
    let mut again = payout("PAY-1", "2024-03-02", the_rows(), "119.45");
    again["again"] = json!("PO-000001");
    let made = recorded(&s, again, "p4").await;
    assert_eq!(made["document"], "PO-000002", "{made}");
}

/// The fee's GST at the rate of paid_on: 8 % on 2023-12-31, 9 % on 2024-01-01.
#[tokio::test]
async fn the_fee_s_gst_at_the_rate_of_paid_on() {
    let s = shop().await;
    let old = recorded(
        &s,
        payout("PAY-1", "2023-12-31", the_rows(), "119.45"),
        "p1",
    )
    .await;
    assert_eq!(old["fee_tax_minor"], json!(41), "{old}");
    assert_eq!(
        money_lines(&s.db, "PO-000001").await[2..],
        [("FEES".to_string(), 514), ("GST-INPUT".to_string(), 41)]
    );
    let new = recorded(
        &s,
        payout("PAY-2", "2024-01-01", the_rows(), "119.45"),
        "p2",
    )
    .await;
    assert_eq!(new["fee_tax_minor"], json!(46), "{new}");
}

/// The fee's code set from a later day: unset on paid_on, the whole fee to fees and no input tax; the answer names no
/// code and the day it starts. From that day, the code.
#[tokio::test]
async fn no_fee_code_on_paid_on() {
    // a business not registered until 2024-06-01: no code before it
    let fresh = shop_with(&[], None).await;
    setting_from(&fresh.g, "sales.fee_tax_code", "TX", "2024-06-01").await;
    let before = recorded(
        &fresh,
        payout("PAY-1", "2024-05-31", the_rows(), "119.45"),
        "p1",
    )
    .await;
    assert_eq!(before["fee_tax_minor"], json!(0), "{before}");
    assert_eq!(before["fee_tax_code"], Value::Null, "{before}");
    assert_eq!(before["fee_tax_code_from"], "2024-06-01", "{before}");
    assert_eq!(
        money_lines(&fresh.db, "PO-000001").await,
        vec![
            ("PLATFORM-CLEARING".to_string(), -12_500),
            ("BANK".to_string(), 11_945),
            ("FEES".to_string(), 555),
        ]
    );
    assert_eq!(
        fee_line(&fresh.db, "PO-000001").await,
        (
            "platform fees".to_string(),
            "1.0000".to_string(),
            555,
            None,
            None,
            0
        )
    );
    let from = recorded(
        &fresh,
        payout("PAY-2", "2024-06-01", the_rows(), "119.45"),
        "p2",
    )
    .await;
    assert_eq!(
        (&from["fee_tax_minor"], &from["fee_tax_code"]),
        (&json!(46), &json!("TX")),
        "{from}"
    );
    assert_eq!(from.get("fee_tax_code_from"), None, "{from}");
}

/// The fee's code set today, with no day of its own: an earlier payout has no GST, and the answer says from when.
#[tokio::test]
async fn a_fee_code_set_from_today() {
    let s = shop_with(&[], None).await;
    let (week_ago, today, _) = days(&s.db).await;
    setting(&s.g, "sales.fee_tax_code", "TX").await;
    let result = recorded(&s, payout("PAY-1", &week_ago, the_rows(), "119.45"), "p1").await;
    assert_eq!(result["fee_tax_minor"], json!(0), "{result}");
    assert_eq!(result["fee_tax_code"], Value::Null, "{result}");
    assert_eq!(result["fee_tax_code_from"], json!(today), "{result}");
}

/// A blocked code (`BL`): the line keeps its code, rate and GST; no input tax; the whole fee to fees.
#[tokio::test]
async fn a_blocked_fee_code() {
    let s = shop().await;
    setting_from(&s.g, "sales.fee_tax_code", "BL", "2024-01-01").await;
    let result = recorded(
        &s,
        payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
        "p1",
    )
    .await;
    assert_eq!(result["fee_tax_code"], "BL", "{result}");
    assert_eq!(
        money_lines(&s.db, "PO-000001").await,
        vec![
            ("PLATFORM-CLEARING".to_string(), -12_500),
            ("BANK".to_string(), 11_945),
            ("FEES".to_string(), 555),
        ]
    );
    assert_eq!(
        fee_line(&s.db, "PO-000001").await,
        (
            "platform fees".to_string(),
            "1.0000".to_string(),
            555,
            Some("BL".to_string()),
            Some("9.0000".to_string()),
            46
        )
    );
    assert_eq!(totals(&s.db, "PO-000001").await, (555, 46));
}

/// Orders are looked up, never required: by the source's outside reference or by number; one not found is taken
/// and listed.
#[tokio::test]
async fn an_order_not_found() {
    let s = shop().await;
    let mut inputs = payout(
        "PAY-1",
        "2024-03-01",
        vec![
            row("charge", "1001", "120.00", "3.60"),
            row("charge", "S-000002", "65.00", "1.95"),
            row("adjustment", "9999", "-5.00", "0.00"),
            row("adjustment", "", "1.00", "0.00"),
        ],
        "175.45",
    );
    inputs["source"] = json!("shopee");
    let result = recorded(&s, inputs, "p1").await;
    assert_eq!(result["unmatched"], json!(["9999"]), "{result}");
    let found: Vec<Option<String>> = rows_of(&s.db, "PO-000001")
        .await
        .into_iter()
        .map(|r| r.6)
        .collect();
    assert_eq!(
        found,
        vec![Some("S-000001".into()), Some("S-000002".into()), None, None]
    );
}

/// With no source, orders are found by number only.
#[tokio::test]
async fn orders_without_a_source() {
    let s = shop().await;
    let result = recorded(
        &s,
        payout(
            "PAY-1",
            "2024-03-01",
            vec![
                row("charge", "s-000001", "120.00", "3.60"),
                row("charge", "1002", "65.00", "1.95"),
            ],
            "179.45",
        ),
        "p1",
    )
    .await;
    assert_eq!(result["unmatched"], json!(["1002"]), "{result}");
}

/// The clearing account may go below zero: a payout may hold charges not yet recorded.
#[tokio::test]
async fn the_clearing_account_below_zero() {
    let s = shop().await;
    let result = recorded(
        &s,
        payout(
            "PAY-1",
            "2024-03-01",
            vec![row("charge", "7777", "500.00", "10.00")],
            "490.00",
        ),
        "p1",
    )
    .await;
    let after = result["clearing_after_minor"].as_i64().unwrap();
    assert!(after < 0, "{result}");
    assert_eq!(after, money(&s.db, "PLATFORM-CLEARING").await);
}

/// A payout that takes money back: the bank credited, the clearing account debited; no fee lines.
#[tokio::test]
async fn a_payout_that_takes_money_back() {
    let s = shop().await;
    recorded(
        &s,
        payout(
            "PAY-1",
            "2024-03-01",
            vec![row("refund", "1001", "-20.00", "0.00")],
            "-20.00",
        ),
        "p1",
    )
    .await;
    assert_eq!(
        money_lines(&s.db, "PO-000001").await,
        vec![
            ("PLATFORM-CLEARING".to_string(), 2_000),
            ("BANK".to_string(), -2_000)
        ]
    );
}

/// Every fee 0.00: no fee or input-tax line in the entry; the fee line at 0.00.
#[tokio::test]
async fn a_payout_without_a_fee() {
    let s = shop().await;
    recorded(
        &s,
        payout(
            "PAY-1",
            "2024-03-01",
            vec![row("charge", "1001", "120.00", "0.00")],
            "120.00",
        ),
        "p1",
    )
    .await;
    assert_eq!(
        money_lines(&s.db, "PO-000001").await,
        vec![
            ("PLATFORM-CLEARING".to_string(), -12_000),
            ("BANK".to_string(), 12_000)
        ]
    );
    assert_eq!(fee_line(&s.db, "PO-000001").await.2, 0);
}

/// A payout that moves nothing (gross, fee and net 0.00) is invalid.
#[tokio::test]
async fn a_payout_of_nothing() {
    let s = shop().await;
    let words = invalid(
        &record(
            &s,
            payout(
                "PAY-1",
                "2024-03-01",
                vec![
                    row("adjustment", "", "5.00", "0.00"),
                    row("adjustment", "", "-5.00", "0.00"),
                ],
                "0.00",
            ),
            "p1",
        )
        .await,
    );
    assert!(words.contains("moves nothing"), "{words}");
}

/// No transactions: invalid.
#[tokio::test]
async fn a_payout_with_no_transactions() {
    let s = shop().await;
    invalid(&record(&s, payout("PAY-1", "2024-03-01", vec![], "0.00"), "p1").await);
}

/// paid_on in the future is invalid, naming it; today is taken, at the start of the day.
#[tokio::test]
async fn paid_on_in_the_future() {
    let s = shop().await;
    let (_, today, tomorrow) = days(&s.db).await;
    let words = invalid(&record(&s, payout("PAY-1", &tomorrow, the_rows(), "119.45"), "p1").await);
    assert!(words.contains("paid_on"), "{words}");
    recorded(&s, payout("PAY-1", &today, the_rows(), "119.45"), "p2").await;
    assert_eq!(entry_days(&s.db, "PO-000001").await, vec![(today, true)]);
}

/// Another currency than the business's is invalid, naming it; the business's is taken.
#[tokio::test]
async fn another_currency() {
    let s = shop().await;
    let mut usd = payout("PAY-1", "2024-03-01", the_rows(), "119.45");
    usd["currency"] = json!("USD");
    let words = invalid(&record(&s, usd, "p1").await);
    assert!(
        words.contains("currency") && words.contains("USD"),
        "{words}"
    );
    let mut sgd = payout("PAY-1", "2024-03-01", the_rows(), "119.45");
    sgd["currency"] = json!("SGD");
    recorded(&s, sgd, "p2").await;
}

/// Amounts in whole cents: more than two places is invalid, naming the field and the row.
#[tokio::test]
async fn more_than_two_places() {
    let s = shop().await;
    for (n, (field, value)) in [("amount", "1.005"), ("fee", "0.001"), ("net", "1.004")]
        .iter()
        .enumerate()
    {
        let mut rows = vec![row("charge", "1001", "120.00", "3.60")];
        rows[0][*field] = json!(value);
        let words = invalid(
            &record(
                &s,
                payout("PAY-1", "2024-03-01", rows, "116.40"),
                &format!("p{n}"),
            )
            .await,
        );
        assert!(words.contains(field) && words.contains("1"), "{words}");
    }
    let words = invalid(
        &record(
            &s,
            payout(
                "PAY-1",
                "2024-03-01",
                vec![row("charge", "1001", "120.00", "3.60")],
                "116.401",
            ),
            "pn",
        )
        .await,
    );
    assert!(words.contains("net"), "{words}");
}

/// event.reverse undoes a payout: its entry reversed exactly, the PO- reversed, the clearing account back; its rows
/// stay.
#[tokio::test]
async fn a_payout_reversed() {
    let s = shop().await;
    let clearing = money(&s.db, "PLATFORM-CLEARING").await;
    recorded(
        &s,
        payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
        "p1",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "event.reverse",
        json!({"event": "p1"}),
        "undo",
    )
    .await;
    assert_eq!(status(&s.db, "PO-000001").await, "reversed");
    let lines = money_lines(&s.db, "PO-000001").await;
    assert_eq!(lines.len(), 8, "{lines:?}");
    for (written, reversed) in lines[..4].iter().zip(&lines[4..]) {
        assert_eq!((&written.0, -written.1), (&reversed.0, reversed.1));
    }
    assert_eq!(money(&s.db, "PLATFORM-CLEARING").await, clearing);
    assert_eq!(money(&s.db, "GST-INPUT").await, 0);
    assert_eq!(rows_of(&s.db, "PO-000001").await.len(), 3);
}

/// Staff are refused (no grant); a shop's manager is refused (a payout lands in the root unit); a manager at the
/// root is taken.
#[tokio::test]
async fn staff_may_not_record_a_payout() {
    let s = shop().await;
    forbidden(
        &run(
            &s.g,
            "ana",
            "payout.record",
            payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
            "p1",
        )
        .await,
    );
    forbidden(
        &run(
            &s.g,
            "mia",
            "payout.record",
            payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
            "p2",
        )
        .await,
    );
    ok(
        &s.g,
        "max",
        "payout.record",
        payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
        "p3",
    )
    .await;
}

/// A fault after the kernel's part, before the module's rows (a trigger the test adds): nothing written, no number
/// taken.
#[tokio::test]
async fn a_fault_after_the_kernel_s_part() {
    let s = shop().await;
    let before = events(&s.db).await;
    sqlx::raw_sql(
        "create function mod_sales.test_fault() returns trigger language plpgsql as \
           $$ begin raise exception 'a fault before the rows'; end; $$; \
         create trigger test_fault before insert on mod_sales.payout_transaction \
           for each row execute function mod_sales.test_fault();",
    )
    .execute(&s.db.owner)
    .await
    .unwrap();
    let reply = record(
        &s,
        payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
        "p1",
    )
    .await;
    assert!(!reply.is_ok(), "{reply:?}");
    assert_eq!(events(&s.db).await, before);
    assert_eq!(count_of(&s.db, "payout").await, 0);
    sqlx::raw_sql("drop trigger test_fault on mod_sales.payout_transaction")
        .execute(&s.db.owner)
        .await
        .unwrap();
    let result = recorded(
        &s,
        payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
        "p2",
    )
    .await;
    assert_eq!(result["document"], "PO-000001");
}

/// With a source, the reference is kept under `<source>-payouts`: the same reference without one is another payout;
/// a payout id that is an order id of the same number is taken.
#[tokio::test]
async fn a_payout_named_by_its_source() {
    let s = shop().await;
    let mut from_shopee = payout("1001", "2024-03-01", the_rows(), "119.45");
    from_shopee["source"] = json!("shopee");
    recorded(&s, from_shopee, "p1").await;
    recorded(&s, payout("1001", "2024-03-01", the_rows(), "119.45"), "p2").await;
    let kept: Vec<(String, String)> = sqlx::query(
        "select source, outside_ref from kernel.document where doc_type = 'payout' order by number",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap()
    .iter()
    .map(|r| (r.get(0), r.get(1)))
    .collect();
    assert_eq!(
        kept,
        vec![
            ("shopee-payouts".to_string(), "1001".to_string()),
            ("payouts".to_string(), "1001".to_string())
        ]
    );
}

/// A source of more than 23 characters is invalid, naming it; 23 are taken.
#[tokio::test]
async fn a_source_too_long() {
    let s = shop().await;
    let mut long = payout("PAY-1", "2024-03-01", the_rows(), "119.45");
    long["source"] = json!("a".repeat(24));
    let words = invalid(&record(&s, long, "p1").await);
    assert!(words.contains("source"), "{words}");
    let mut fits = payout("PAY-1", "2024-03-01", the_rows(), "119.45");
    fits["source"] = json!("a".repeat(23));
    recorded(&s, fits, "p2").await;
}

/// A fee refunded (a negative fee): its GST rounds half away from zero, as a positive one.
#[tokio::test]
async fn a_negative_fee() {
    let s = shop().await;
    let result = recorded(
        &s,
        payout(
            "PAY-1",
            "2024-03-01",
            vec![
                row("charge", "1001", "120.00", "3.60"),
                row("adjustment", "", "0.00", "-1.09"),
            ],
            "117.49",
        ),
        "p1",
    )
    .await;
    // fee 2.51: round(251 × 9 ÷ 109) = round(20.72) = 21
    assert_eq!(result["fee_tax_minor"], json!(21), "{result}");
    let alone = recorded(
        &s,
        payout(
            "PAY-2",
            "2024-03-01",
            vec![row("adjustment", "", "0.00", "-1.09")],
            "1.09",
        ),
        "p2",
    )
    .await;
    // round(-109 × 9 ÷ 109) = -9
    assert_eq!(alone["fee_tax_minor"], json!(-9), "{alone}");
    assert_eq!(
        money_lines(&s.db, "PO-000002").await,
        vec![
            ("BANK".to_string(), 109),
            ("FEES".to_string(), -100),
            ("GST-INPUT".to_string(), -9)
        ]
    );
}

/// The fee's code must be a purchase code with a rate on paid_on: an unknown code, a sale code and a day with no
/// rate are invalid, naming them.
#[tokio::test]
async fn fee_codes_that_are_not() {
    let s = shop().await;
    setting_from(&s.g, "sales.fee_tax_code", "XX", "2024-02-01").await;
    let words = invalid(
        &record(
            &s,
            payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
            "p1",
        )
        .await,
    );
    assert!(words.contains("XX"), "{words}");
    setting_from(&s.g, "sales.fee_tax_code", "SR", "2024-02-01").await;
    let words = invalid(
        &record(
            &s,
            payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
            "p2",
        )
        .await,
    );
    assert!(words.contains("SR"), "{words}");
    setting_from(&s.g, "sales.fee_tax_code", "TX", "2022-12-01").await;
    let words = invalid(
        &record(
            &s,
            payout("PAY-1", "2022-12-31", the_rows(), "119.45"),
            "p3",
        )
        .await,
    );
    assert!(
        words.contains("TX") && words.contains("2022-12-31"),
        "{words}"
    );
}

/// Each account unset is invalid, naming its setting; tax.input_account is needed only for a claimable code.
#[tokio::test]
async fn settings_unset() {
    for code in [
        "sales.payout_clearing_account",
        "sales.payout_account",
        "sales.fee_account",
        "tax.input_account",
    ] {
        let s = shop_with(&[code], Some("2023-01-01")).await;
        let words = invalid(
            &record(
                &s,
                payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
                "p1",
            )
            .await,
        );
        assert!(words.contains(code), "{code}: {words}");
        if code == "tax.input_account" {
            setting_from(&s.g, "sales.fee_tax_code", "BL", "2024-01-01").await;
            recorded(
                &s,
                payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
                "p2",
            )
            .await;
        }
    }
}

/// The accounts are read on the day the payout is recorded: an account changed today takes a payout of last month.
#[tokio::test]
async fn the_accounts_on_the_day_recorded() {
    let s = shop().await;
    setting(&s.g, "sales.payout_account", "CASH").await;
    recorded(
        &s,
        payout("PAY-1", "2024-03-01", the_rows(), "119.45"),
        "p1",
    )
    .await;
    assert_eq!(money_lines(&s.db, "PO-000001").await[1].0, "CASH");
}

/// Two payouts of one reference at once, 200 rounds: one taken, the other `payout.duplicate`; no gap in the numbers.
#[tokio::test]
async fn two_payouts_at_once() {
    let s = shop().await;
    let other = own_gate(&s.db).await;
    for n in 0..200 {
        let reference = format!("PAY-{n}");
        let (k1, k2) = (format!("a{n}"), format!("b{n}"));
        let (a, b) = tokio::join!(
            run(
                &s.g,
                "owner",
                "payout.record",
                payout(&reference, "2024-03-01", the_rows(), "119.45"),
                &k1
            ),
            run(
                &other,
                "owner",
                "payout.record",
                payout(&reference, "2024-03-01", the_rows(), "119.45"),
                &k2
            ),
        );
        let taken = [&a, &b].iter().filter(|r| r.is_ok()).count();
        assert_eq!(taken, 1, "round {n}: {a:?} {b:?}");
        let lost = if a.is_ok() { &b } else { &a };
        refused(lost, "payout.duplicate");
    }
    let numbers: Vec<String> = sqlx::query_scalar(
        "select number from kernel.document where doc_type = 'payout' order by number",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    let expected: Vec<String> = (1..=200).map(|n| format!("PO-{n:06}")).collect();
    assert_eq!(numbers, expected);
}
