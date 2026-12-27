//! Refunds and exchanges through the gate (milestone M8, task 5c; design `m8-shop-track.md`, section 23.3): the stock
//! and sales modules wired, the reference country packs and the stock and sales packs installed, as tasks 5a and 5b's
//! tests (`sales.rs`, `invoices.rs`). Cases SAL-003, SAL-004, SAL-006, SAL-008, STK-003, SGP-003 (the credit half),
//! SIM-011, SIM-012, SIM-013 and SIM-019 at level 1. Written before the code.
//!
//! The commands: `refund.record` (`of`, `lines` [{`sku`, `quantity`, `unit_price`, `tax_code`, `line`}], `restock`,
//! `location`, `payments`, `effective_at`), `exchange.record` (`of`, `returns` [{`sku`, `quantity`, `line`}], `lines`,
//! `location`, `payments`: one, signed, `effective_at`), `refund.reverse` (`refund`), and `sale.record`'s new
//! `effective_at`. The rule words: `refund.over`, `refund.line-differs`, `refund.payments`, `refund.of-not-open`,
//! `exchange.payments`, `invoice.void-refunded`, `payment.reverse-refunded`, `refund.reverse-refunded`; the sales
//! pack's rules `refund-limit` and `sale-back-dated` (held, exit 3).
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
    e.message
}

fn forbidden(reply: &Reply) {
    assert_eq!(error(reply).code, ErrorCode::Forbidden, "{reply:?}");
}

/// Held for approval by this rule (exit 3): the request's number.
fn held(reply: &Reply, rule: &str) -> String {
    let e = error(reply);
    assert_eq!(e.code, ErrorCode::NeedsApproval, "{reply:?}");
    assert_eq!(reply.exit_code(), 3);
    assert!(format!("{e:?}").contains(rule), "held by {rule}: {e:?}");
    e.facts["request"].as_str().unwrap().to_string()
}

async fn approve_as(g: &Gate, actor: &str, number: &str, key: &str) -> Reply {
    let mut asked = request(json!({"request": number}));
    asked.reason = Some("checked".into());
    g.run_as(&who(actor), "approval.approve", &asked, Some(key), false)
        .await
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

/// Tasks 5a and 5b's shop (Bugis Shoes: two shops, ten of each of SHOE-43, SHOE-44 and BAG-1 at 20.00 at LOC-BUGIS,
/// P-AMY, `ana` staff and `max` manager at SHOP-BUGIS), the receivable and bank transfers set, tax rounded as
/// `rounding` says.
async fn shop_rounded(rounding: &str) -> Shop {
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
    for (code, unit) in [("LOC-BUGIS", "SHOP-BUGIS"), ("LOC-ORCHARD", "SHOP-ORCHARD")] {
        ok(
            &g,
            "owner",
            "location.add",
            json!({"code": code, "name": code, "kind": "shop", "unit": unit}),
            &format!("l-{code}"),
        )
        .await;
    }
    ok(
        &g,
        "owner",
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "kind": "good",
               "variants": [{"sku": "SHOE-43"}, {"sku": "SHOE-44"}, {"sku": "BAG-1"}]}),
        "i-shoe",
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
    ok(
        &g,
        "owner",
        "party.add",
        json!({"code": "P-AMY", "kind": "person", "name": "Amy", "roles": ["customer"]}),
        "p-amy",
    )
    .await;
    for (actor, role) in [("ana", "staff"), ("max", "manager")] {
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
            json!({"actor": actor, "role": role, "units": ["SHOP-BUGIS"]}),
            &format!("g-{actor}"),
        )
        .await;
    }
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
        ("sales.method.card", "CARD-CLEARING"),
        ("sales.method.bank", "BANK"),
        ("sales.receivable_account", "RECEIVABLE"),
        ("tax.rounding", rounding),
    ] {
        setting(&g, code, value).await;
    }
    let s = Shop { db, g };
    for sku in ["SHOE-43", "SHOE-44", "BAG-1"] {
        receive(&s, "LOC-BUGIS", sku, "10", "20.00", &format!("r-{sku}")).await;
    }
    s
}

async fn shop() -> Shop {
    shop_rounded("line").await
}

async fn receive(s: &Shop, location: &str, sku: &str, quantity: &str, cost: &str, key: &str) {
    ok(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": location, "supplier": "P-SUPPLY",
               "lines": [{"sku": sku, "quantity": quantity, "unit_cost": cost}]}),
        key,
    )
    .await;
}

/// SHOE-43 at an average of 23.00 (ten more received at 26.00).
async fn shoe_at_23(s: &Shop) {
    receive(s, "LOC-BUGIS", "SHOE-43", "10", "26.00", "r-26").await;
}

fn line(sku: &str, quantity: &str, price: &str, code: &str) -> Value {
    json!({"sku": sku, "quantity": quantity, "unit_price": price, "tax_code": code})
}

fn pay(method: &str, amount: &str) -> Value {
    json!({"method": method, "amount": amount})
}

/// A refund's line: the SKU and the units given back.
fn back(sku: &str, quantity: &str) -> Value {
    json!({"sku": sku, "quantity": quantity})
}

async fn sold_at(
    s: &Shop,
    location: &str,
    lines: Vec<Value>,
    payments: Vec<Value>,
    key: &str,
) -> String {
    let result = ok(
        &s.g,
        "owner",
        "sale.record",
        json!({"location": location, "lines": lines, "payments": payments}),
        key,
    )
    .await;
    number_of(&result)
}

async fn sold(s: &Shop, lines: Vec<Value>, payments: Vec<Value>, key: &str) -> String {
    sold_at(s, "LOC-BUGIS", lines, payments, key).await
}

/// SAL-003's sale: SHOE-43 1 × 60.00 and BAG-1 1 × 40.00, cash, 9 % included.
async fn sal_003_sale(s: &Shop) -> String {
    sold(
        s,
        vec![
            line("SHOE-43", "1", "60.00", "SR"),
            line("BAG-1", "1", "40.00", "SR"),
        ],
        vec![pay("cash", "100.00")],
        "s1",
    )
    .await
}

/// A refund's inputs; no payments (a credit note settled against what is owed alone) leaves the input out, as the
/// gate takes an optional list.
fn refunding(of: &str, lines: Vec<Value>, restock: bool, payments: Vec<Value>) -> Value {
    let mut inputs = json!({"of": of, "lines": lines, "restock": restock});
    if !payments.is_empty() {
        inputs["payments"] = json!(payments);
    }
    inputs
}

async fn refund_as(s: &Shop, actor: &str, inputs: Value, key: &str) -> Reply {
    run(&s.g, actor, "refund.record", inputs, key).await
}

async fn refund(s: &Shop, inputs: Value, key: &str) -> Reply {
    refund_as(s, "owner", inputs, key).await
}

async fn refunded(s: &Shop, inputs: Value, key: &str) -> Value {
    ok(&s.g, "owner", "refund.record", inputs, key).await
}

fn exchanging(of: &str, returns: Vec<Value>, lines: Vec<Value>, payment: Value) -> Value {
    json!({"of": of, "returns": returns, "lines": lines, "payments": [payment]})
}

async fn exchange(s: &Shop, inputs: Value, key: &str) -> Reply {
    run(&s.g, "owner", "exchange.record", inputs, key).await
}

async fn unrefund(s: &Shop, refund: &str, key: &str) -> Reply {
    run(
        &s.g,
        "owner",
        "refund.reverse",
        json!({"refund": refund}),
        key,
    )
    .await
}

fn number_of(result: &Value) -> String {
    result["document"]
        .as_str()
        .unwrap_or_else(|| panic!("no document: {result}"))
        .to_string()
}

async fn on_hand(db: &TestDb, account: &str, sku: &str) -> i64 {
    sqlx::query_scalar(
        "select coalesce(sum(b.quantity_posted), 0)::bigint from kernel.balance b \
           join kernel.account a on a.business_id = b.business_id and a.id = b.account_id \
           join kernel.item_variant v on v.business_id = b.business_id and v.id = b.variant_id \
          where a.code = $1 and v.sku = $2",
    )
    .bind(account)
    .bind(sku)
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

/// A money account's balance, in minor units.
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

/// What a party owes: the receivable's balance under it.
async fn owes(db: &TestDb, party: &str) -> i64 {
    sqlx::query_scalar(
        "select coalesce(sum(b.amount_posted_minor), 0)::bigint from kernel.balance b \
           join kernel.account a on a.business_id = b.business_id and a.id = b.account_id \
           join kernel.party p on p.business_id = b.business_id and p.id = b.party_id \
          where a.code = 'RECEIVABLE' and p.code = $1",
    )
    .bind(party)
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

/// A variant's valuation: its amount and its last receipt's cost.
async fn valuation(db: &TestDb, sku: &str) -> (i64, Option<i64>) {
    sqlx::query_as(
        "select x.amount_minor, x.last_receipt_cost_minor from kernel.valuation x \
           join kernel.item_variant v on v.business_id = x.business_id and v.id = x.variant_id where v.sku = $1",
    )
    .bind(sku)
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

/// The links of a kind that start from a document: the numbers they lead to.
async fn links_from(db: &TestDb, number: &str, kind: &str) -> Vec<String> {
    sqlx::query_scalar(
        "select t.number from kernel.document_link l \
           join kernel.document f on f.business_id = l.business_id and f.id = l.from_document_id \
           join kernel.document t on t.business_id = l.business_id and t.id = l.to_document_id \
          where f.number = $1 and l.kind = $2 order by t.number",
    )
    .bind(number)
    .bind(kind)
    .fetch_all(&db.owner)
    .await
    .unwrap()
}

/// Every money line under a document, by entry then line: (account, party, amount).
async fn money_lines(db: &TestDb, number: &str) -> Vec<(String, Option<String>, i64)> {
    sqlx::query(
        "select a.code, p.code, l.amount_minor from kernel.entry_line l \
           join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id \
           join kernel.document d on d.business_id = e.business_id and d.id = e.document_id \
           join kernel.account a on a.business_id = l.business_id and a.id = l.account_id \
           left join kernel.party p on p.business_id = l.business_id and p.id = l.party_id \
          where d.number = $1 and e.kind = 'money' order by e.id, l.line_no",
    )
    .bind(number)
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.get(0), row.get(1), row.get(2)))
    .collect()
}

/// A document's money lines on one account, summed.
async fn on_account(db: &TestDb, number: &str, account: &str) -> i64 {
    money_lines(db, number)
        .await
        .into_iter()
        .filter(|(a, _, _)| a == account)
        .map(|(_, _, m)| m)
        .sum()
}

/// The events that wrote a document's first entry, and the entries of that event.
async fn event_of(db: &TestDb, number: &str) -> (String, i64) {
    let row = sqlx::query(
        "select v.idempotency_key, (select count(*) from kernel.entry x where x.business_id = v.business_id \
                                                                       and x.event_id = v.id) \
           from kernel.document d join kernel.event v on v.business_id = d.business_id and v.id = d.created_event_id \
          where d.number = $1",
    )
    .bind(number)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    (row.get(0), row.get(1))
}

/// A document's unit's code.
async fn unit_of(db: &TestDb, number: &str) -> String {
    sqlx::query_scalar(
        "select u.code from kernel.document d join foundation.org_unit u \
            on u.business_id = d.business_id and u.id = d.org_unit_id where d.number = $1",
    )
    .bind(number)
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

/// Yesterday and today in the business's zone.
async fn days(db: &TestDb) -> (String, String) {
    sqlx::query_as(
        "select (d - 1)::text, d::text from (select (now() at time zone 'Asia/Singapore')::date d) x",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

/// A 10 % row of the standard band from today.
async fn ten_percent_from_today(s: &Shop) {
    let (_, today) = days(&s.db).await;
    ok(
        &s.g,
        "owner",
        "raterow.set",
        json!({"table": "gst", "keys": {"band": "standard"}, "values": {"rate": "10"}, "valid_from": today}),
        "rate-10",
    )
    .await;
}

fn figures(result: &Value, i: usize) -> (i64, i64) {
    let l = &result["lines"][i];
    (
        l["total_minor"]
            .as_i64()
            .unwrap_or_else(|| panic!("{result}")),
        l["tax_minor"]
            .as_i64()
            .unwrap_or_else(|| panic!("{result}")),
    )
}

// ---------------------------------------------------------------- SAL-003 and STK-003: a line refunded, restocked

/// SAL-003 (23.2.3's figures): one line of two given back and restocked at its sale's cost, linked `refund_of`; one
/// event; 40.00 left.
#[tokio::test]
async fn sal_003_one_line_refunded_restocked() {
    let s = shop().await;
    shoe_at_23(&s).await;
    let sale = sal_003_sale(&s).await;
    assert_eq!(sale, "S-000001");
    let before = events(&s.db).await;
    let result = refunded(
        &s,
        refunding(
            &sale,
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("cash", "60.00")],
        ),
        "f1",
    )
    .await;
    assert_eq!(number_of(&result), "R-000001", "{result}");
    assert_eq!(result["status"], "posted", "{result}");
    assert_eq!(result["total_minor"], 6_000, "{result}");
    assert_eq!(result["tax_minor"], 495, "{result}");
    assert_eq!(result["left_minor"], 4_000, "{result}");
    assert_eq!(result["lines"][0]["cost_minor"], 2_300, "{result}");
    assert_eq!(events(&s.db).await, before + 1, "one event");
    assert_eq!(
        links_from(&s.db, "R-000001", "refund_of").await,
        vec!["S-000001"]
    );
    assert_eq!(on_account(&s.db, "R-000001", "CASH").await, -6_000);
    assert_eq!(on_account(&s.db, "R-000001", "SALES").await, 5_505);
    assert_eq!(on_account(&s.db, "R-000001", "GST-OUTPUT").await, 495);
    assert_eq!(on_account(&s.db, "R-000001", "INVENTORY").await, 2_300);
    assert_eq!(on_account(&s.db, "R-000001", "COGS").await, -2_300);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 20);
    assert_eq!(money(&s.db, "COGS").await, 2_000, "BAG-1's 20.00 alone");
    let (_, entries) = event_of(&s.db, "R-000001").await;
    assert_eq!(entries, 2, "a quantity entry and a money entry");
}

/// STK-003: sold 2 at 23.00, then 10 received at 30.00 (average 25.50): one refunded comes back at 23.00, not 25.50,
/// and is not a receipt (the last receipt's cost stays 30.00).
#[tokio::test]
async fn stk_003_the_sale_s_cost_comes_back() {
    let s = shop().await;
    shoe_at_23(&s).await;
    let sale = sold(
        &s,
        vec![line("SHOE-43", "2", "60.00", "SR")],
        vec![pay("cash", "120.00")],
        "s1",
    )
    .await;
    receive(&s, "LOC-BUGIS", "SHOE-43", "10", "30.00", "r-30").await;
    assert_eq!(valuation(&s.db, "SHOE-43").await, (71_400, Some(3_000)));
    let result = refunded(
        &s,
        refunding(
            &sale,
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("cash", "60.00")],
        ),
        "f1",
    )
    .await;
    assert_eq!(result["lines"][0]["cost_minor"], 2_300, "{result}");
    assert_eq!(valuation(&s.db, "SHOE-43").await, (73_700, Some(3_000)));
    assert_eq!(
        money(&s.db, "COGS").await,
        2_300,
        "net cost of the one kept"
    );
}

/// SIM-019 at level 1: kept or damaged, not restocked: money only; stock, valuation and cost of goods unchanged; no
/// valuation locked.
#[tokio::test]
async fn a_refund_without_restock() {
    let s = shop().await;
    let sale = sal_003_sale(&s).await;
    let value = valuation(&s.db, "SHOE-43").await;
    let result = refunded(
        &s,
        refunding(
            &sale,
            vec![back("SHOE-43", "1")],
            false,
            vec![pay("cash", "60.00")],
        ),
        "f1",
    )
    .await;
    assert_eq!(result["valuations_locked"], 0, "{result}");
    assert_eq!(on_account(&s.db, "R-000001", "CASH").await, -6_000);
    assert_eq!(on_account(&s.db, "R-000001", "SALES").await, 5_505);
    assert_eq!(on_account(&s.db, "R-000001", "GST-OUTPUT").await, 495);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 9);
    assert_eq!(valuation(&s.db, "SHOE-43").await, value);
    assert_eq!(money(&s.db, "COGS").await, 4_000);
    let (_, entries) = event_of(&s.db, "R-000001").await;
    assert_eq!(entries, 1, "a money entry only");
}

/// Restocked where the line left from, unless a location is given (within reach).
#[tokio::test]
async fn restock_to_the_sale_s_location() {
    let s = shop().await;
    receive(&s, "LOC-ORCHARD", "SHOE-43", "5", "20.00", "r-orchard").await;
    let sale = sold_at(
        &s,
        "LOC-ORCHARD",
        vec![line("SHOE-43", "2", "60.00", "SR")],
        vec![pay("cash", "120.00")],
        "s1",
    )
    .await;
    refunded(
        &s,
        refunding(
            &sale,
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("cash", "60.00")],
        ),
        "f1",
    )
    .await;
    assert_eq!(on_hand(&s.db, "LOC-ORCHARD", "SHOE-43").await, 4);
    let mut there = refunding(
        &sale,
        vec![back("SHOE-43", "1")],
        true,
        vec![pay("cash", "60.00")],
    );
    there["location"] = json!("LOC-BUGIS");
    refunded(&s, there, "f2").await;
    assert_eq!(on_hand(&s.db, "LOC-ORCHARD", "SHOE-43").await, 4);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 11);
}

/// The refund lands in the sale's unit: staff of Bugis can't refund an Orchard sale, which is not there for them; nor
/// can they once a second role lets them read it, for it lands outside their selling role's unit. The owner's R- is
/// Orchard's.
#[tokio::test]
async fn a_refund_lands_in_the_sale_s_unit() {
    let s = shop().await;
    receive(&s, "LOC-ORCHARD", "SHOE-43", "5", "20.00", "r-orchard").await;
    let sale = sold_at(
        &s,
        "LOC-ORCHARD",
        vec![line("SHOE-43", "1", "60.00", "SR")],
        vec![pay("cash", "60.00")],
        "s1",
    )
    .await;
    let inputs = refunding(
        &sale,
        vec![back("SHOE-43", "1")],
        true,
        vec![pay("cash", "60.00")],
    );
    let words = invalid(&refund_as(&s, "ana", inputs.clone(), "f1").await);
    assert!(words.starts_with("there is no sale or invoice"), "{words}");
    ok(
        &s.g,
        "owner",
        "role.grant",
        json!({"actor": "ana", "role": "accountant"}),
        "g-ana-reads",
    )
    .await;
    forbidden(&refund_as(&s, "ana", inputs.clone(), "f1b").await);
    assert_eq!(count_of(&s.db, "refund").await, 0);
    let result = refunded(&s, inputs, "f2").await;
    assert_eq!(unit_of(&s.db, &number_of(&result)).await, "SHOP-ORCHARD");
}

// ---------------------------------------------------------------- the line's own figures

/// The tax given back is the sale's: after a 10 % row from today, a 9 % sale's refund gives back 4.95, not 5.45.
#[tokio::test]
async fn the_tax_given_back_is_the_sale_s() {
    let s = shop().await;
    let sale = sal_003_sale(&s).await;
    ten_percent_from_today(&s).await;
    let result = refunded(
        &s,
        refunding(
            &sale,
            vec![back("SHOE-43", "1")],
            false,
            vec![pay("cash", "60.00")],
        ),
        "f1",
    )
    .await;
    assert_eq!(figures(&result, 0), (6_000, 495), "{result}");
    assert_eq!(on_account(&s.db, "R-000001", "SALES").await, 5_505);
}

/// A sale rounded by document keeps its rounding: three lines of 1.28 (tax 11, 11, 10); the setting switched to
/// line; the third line's refund gives back 0.10, not 0.11.
#[tokio::test]
async fn a_refund_keeps_the_rounding_of_its_sale() {
    let s = shop_rounded("document").await;
    let sale = sold(
        &s,
        vec![
            line("SHOE-43", "1", "1.28", "SR"),
            line("SHOE-44", "1", "1.28", "SR"),
            line("BAG-1", "1", "1.28", "SR"),
        ],
        vec![pay("cash", "3.84")],
        "s1",
    )
    .await;
    setting(&s.g, "tax.rounding", "line").await;
    let result = refunded(
        &s,
        refunding(
            &sale,
            vec![back("BAG-1", "1")],
            false,
            vec![pay("cash", "1.28")],
        ),
        "f1",
    )
    .await;
    assert_eq!(figures(&result, 0), (128, 10), "{result}");
}

/// A discounted line, with its share of an order discount, gives back its own total pro rata, not units × price:
/// SHOE-43 2 × 50.00 less 10.00 and 9.00 of the order's 12.00 → 81.00, tax 6.69; one unit: 40.50, tax 3.35.
#[tokio::test]
async fn a_discounted_line_refunded() {
    let s = shop().await;
    let result = ok(
        &s.g,
        "owner",
        "sale.record",
        json!({"location": "LOC-BUGIS",
               "lines": [{"sku": "SHOE-43", "quantity": "2", "unit_price": "50.00", "tax_code": "SR", "discount": "10.00"},
                         line("BAG-1", "1", "30.00", "SR")],
               "order_discount": "12.00", "payments": [pay("cash", "108.00")]}),
        "s1",
    )
    .await;
    assert_eq!(result["lines"][0]["total_minor"], 8_100, "{result}");
    assert_eq!(result["lines"][0]["tax_minor"], 669, "{result}");
    let refund = refunded(
        &s,
        refunding(
            "S-000001",
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("cash", "40.50")],
        ),
        "f1",
    )
    .await;
    assert_eq!(figures(&refund, 0), (4_050, 335), "{refund}");
}

/// Part of a line rounds cumulatively: a 3-unit line of 10.00 (tax 0.83, cost 60.00) refunded 1 + 1 + 1 gives back
/// 3.33, 3.34, 3.33 (tax 0.28, 0.27, 0.28; cost 20.00 each); 2 then 1 gives back 6.67 then 3.33.
#[tokio::test]
async fn part_of_a_line_rounds_cumulatively() {
    let s = shop().await;
    let a_line = || {
        vec![
            json!({"sku": "BAG-1", "quantity": "3", "unit_price": "10.00", "tax_code": "SR", "discount": "20.00"}),
        ]
    };
    let sale = sold(&s, a_line(), vec![pay("cash", "10.00")], "s1").await;
    let mut given = Vec::new();
    for (n, amount) in ["3.33", "3.34", "3.33"].iter().enumerate() {
        let result = refunded(
            &s,
            refunding(
                &sale,
                vec![back("BAG-1", "1")],
                true,
                vec![pay("cash", amount)],
            ),
            &format!("f{n}"),
        )
        .await;
        given.push((
            figures(&result, 0),
            result["lines"][0]["cost_minor"].clone(),
        ));
    }
    assert_eq!(
        given,
        vec![
            ((333, 28), json!(2_000)),
            ((334, 27), json!(2_000)),
            ((333, 28), json!(2_000))
        ]
    );
    let other = sold(&s, a_line(), vec![pay("cash", "10.00")], "s2").await;
    let two = refunded(
        &s,
        refunding(
            &other,
            vec![back("BAG-1", "2")],
            false,
            vec![pay("cash", "6.67")],
        ),
        "g1",
    )
    .await;
    assert_eq!(figures(&two, 0), (667, 55), "{two}");
    let one = refunded(
        &s,
        refunding(
            &other,
            vec![back("BAG-1", "1")],
            false,
            vec![pay("cash", "3.33")],
        ),
        "g2",
    )
    .await;
    assert_eq!(figures(&one, 0), (333, 28), "{one}");
}

/// An exact half of a cent rounds up: part of a line is worked out multiplying first, `round(F × (r + q) ÷ Q)`, never
/// with a fraction cut short. 14 × 0.06 (0.84, tax 0.07): one unit gives back 0.06 and round(7 × 1 ÷ 14) = 0.01 of
/// tax; the other 13 the rest, 0.78 and 0.06, so the line comes back whole.
#[tokio::test]
async fn part_of_a_line_rounds_a_half_up() {
    let s = shop().await;
    receive(&s, "LOC-BUGIS", "BAG-1", "4", "20.00", "more-bags").await;
    let sale = sold(
        &s,
        vec![json!({"sku": "BAG-1", "quantity": "14", "unit_price": "0.06", "tax_code": "SR"})],
        vec![pay("cash", "0.84")],
        "s1",
    )
    .await;
    let one = refunded(
        &s,
        refunding(
            &sale,
            vec![back("BAG-1", "1")],
            true,
            vec![pay("cash", "0.06")],
        ),
        "h1",
    )
    .await;
    assert_eq!(figures(&one, 0), (6, 1), "{one}");
    let rest = refunded(
        &s,
        refunding(
            &sale,
            vec![back("BAG-1", "13")],
            true,
            vec![pay("cash", "0.78")],
        ),
        "h2",
    )
    .await;
    assert_eq!(figures(&rest, 0), (78, 6), "{rest}");
    assert_eq!(rest["left_minor"], 0, "{rest}");
}

/// A refund line's price or tax code given must be the line's: `refund.line-differs`, naming both; nothing written.
#[tokio::test]
async fn a_refund_line_that_differs() {
    let s = shop().await;
    let sale = sal_003_sale(&s).await;
    let before = events(&s.db).await;
    let e = refused(
        &refund(
            &s,
            refunding(
                &sale,
                vec![line("SHOE-43", "1", "59.00", "SR")],
                true,
                vec![pay("cash", "60.00")],
            ),
            "f1",
        )
        .await,
        "refund.line-differs",
    );
    assert!(
        e.message.contains("60.00") && e.message.contains("59.00"),
        "{}",
        e.message
    );
    let e = refused(
        &refund(
            &s,
            refunding(
                &sale,
                vec![line("SHOE-43", "1", "60.00", "ZR")],
                true,
                vec![pay("cash", "60.00")],
            ),
            "f2",
        )
        .await,
        "refund.line-differs",
    );
    assert!(
        e.message.contains("SR") && e.message.contains("ZR"),
        "{}",
        e.message
    );
    assert_eq!(events(&s.db).await, before, "nothing written");
    // the line as sold is taken
    refunded(
        &s,
        refunding(
            &sale,
            vec![line("SHOE-43", "1", "60.00", "SR")],
            true,
            vec![pay("cash", "60.00")],
        ),
        "f3",
    )
    .await;
}

/// A SKU sold on two lines is named by its line: without one, invalid naming the lines; with `line` 2, that line.
#[tokio::test]
async fn two_lines_of_one_sku_need_line() {
    let s = shop().await;
    let sale = sold(
        &s,
        vec![
            line("SHOE-43", "1", "60.00", "SR"),
            line("SHOE-43", "1", "50.00", "SR"),
        ],
        vec![pay("cash", "110.00")],
        "s1",
    )
    .await;
    let words = invalid(
        &refund(
            &s,
            refunding(
                &sale,
                vec![back("SHOE-43", "1")],
                true,
                vec![pay("cash", "50.00")],
            ),
            "f1",
        )
        .await,
    );
    assert!(words.contains('1') && words.contains('2'), "{words}");
    let result = refunded(
        &s,
        refunding(
            &sale,
            vec![json!({"sku": "SHOE-43", "quantity": "1", "line": 2})],
            true,
            vec![pay("cash", "50.00")],
        ),
        "f2",
    )
    .await;
    assert_eq!(figures(&result, 0).0, 5_000, "{result}");
}

/// What a refund needs: lines; `restock` said; SKUs of the sale.
#[tokio::test]
async fn a_refund_names_its_lines_and_restock() {
    let s = shop().await;
    let sale = sal_003_sale(&s).await;
    invalid(
        &refund(
            &s,
            refunding(&sale, vec![], true, vec![pay("cash", "1.00")]),
            "f1",
        )
        .await,
    );
    let words = invalid(
        &refund(
            &s,
            json!({"of": sale, "lines": [back("SHOE-43", "1")], "payments": [pay("cash", "60.00")]}),
            "f2",
        )
        .await,
    );
    assert!(words.contains("restock"), "{words}");
    let words = invalid(
        &refund(
            &s,
            refunding(
                &sale,
                vec![back("SHOE-44", "1")],
                true,
                vec![pay("cash", "60.00")],
            ),
            "f3",
        )
        .await,
    );
    assert!(words.contains("SHOE-44"), "{words}");
    assert_eq!(count_of(&s.db, "refund").await, 0);
}

// ---------------------------------------------------------------- what is left

/// SAL-006: a sale of 100.00 (BAG-1 10 × 10.00); 80.00 refunded, then 30.00 more: `refund.over`, naming 2 units and
/// 20.00 left; nothing written; then the 20.00 left is taken, its tax the rest (8.26 − 6.61).
#[tokio::test]
async fn sal_006_more_than_is_left() {
    let s = shop().await;
    let sale = sold(
        &s,
        vec![line("BAG-1", "10", "10.00", "SR")],
        vec![pay("cash", "100.00")],
        "s1",
    )
    .await;
    let eight = refunded(
        &s,
        refunding(
            &sale,
            vec![back("BAG-1", "8")],
            false,
            vec![pay("cash", "80.00")],
        ),
        "f1",
    )
    .await;
    assert_eq!(figures(&eight, 0), (8_000, 661), "{eight}");
    assert_eq!(eight["left_minor"], 2_000, "{eight}");
    let before = events(&s.db).await;
    let e = refused(
        &refund(
            &s,
            refunding(
                &sale,
                vec![back("BAG-1", "3")],
                false,
                vec![pay("cash", "30.00")],
            ),
            "f2",
        )
        .await,
        "refund.over",
    );
    assert_eq!(e.facts["left_minor"], 2_000, "{e:?}");
    assert!(
        e.message.contains("20.00") && e.message.contains(&sale),
        "{}",
        e.message
    );
    assert_eq!(events(&s.db).await, before, "nothing written");
    let rest = refunded(
        &s,
        refunding(
            &sale,
            vec![back("BAG-1", "2")],
            false,
            vec![pay("cash", "20.00")],
        ),
        "f3",
    )
    .await;
    assert_eq!(
        number_of(&rest),
        "R-000002",
        "the refused one took no number"
    );
    assert_eq!(figures(&rest, 0), (2_000, 165), "{rest}");
    assert_eq!(rest["left_minor"], 0, "{rest}");
}

/// What is left is per line too: two lines of one unit; two units of the first refused, naming its line.
#[tokio::test]
async fn left_is_per_line() {
    let s = shop().await;
    let sale = sold(
        &s,
        vec![
            line("SHOE-43", "1", "50.00", "SR"),
            line("BAG-1", "1", "50.00", "SR"),
        ],
        vec![pay("cash", "100.00")],
        "s1",
    )
    .await;
    let e = refused(
        &refund(
            &s,
            refunding(
                &sale,
                vec![back("SHOE-43", "2")],
                false,
                vec![pay("cash", "100.00")],
            ),
            "f1",
        )
        .await,
        "refund.over",
    );
    assert!(e.message.contains("SHOE-43"), "{}", e.message);
}

// ---------------------------------------------------------------- payments and what a refund names

/// The payments must be what is given back; any of the business's ways: a card refund of a cash sale is recorded.
#[tokio::test]
async fn the_payments_of_a_refund() {
    let s = shop().await;
    let sale = sal_003_sale(&s).await;
    let e = refused(
        &refund(
            &s,
            refunding(
                &sale,
                vec![back("SHOE-43", "1")],
                true,
                vec![pay("cash", "59.99")],
            ),
            "f1",
        )
        .await,
        "refund.payments",
    );
    assert_eq!(e.facts["difference_minor"], -1, "{e:?}");
    assert!(
        e.message.contains("60.00") && e.message.contains("59.99"),
        "{}",
        e.message
    );
    refunded(
        &s,
        refunding(
            &sale,
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("card", "60.00")],
        ),
        "f2",
    )
    .await;
    assert_eq!(money(&s.db, "CARD-CLEARING").await, -6_000);
    assert_eq!(money(&s.db, "CASH").await, 10_000);
}

/// A refund named by its sale's command's key; an unknown key is invalid, naming it.
#[tokio::test]
async fn a_refund_named_by_its_sale_s_key() {
    let s = shop().await;
    sal_003_sale(&s).await;
    let result = refunded(
        &s,
        refunding(
            "s1",
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("cash", "60.00")],
        ),
        "f1",
    )
    .await;
    assert_eq!(
        links_from(&s.db, &number_of(&result), "refund_of").await,
        vec!["S-000001"]
    );
    let words = invalid(
        &refund(
            &s,
            refunding(
                "no-such-key",
                vec![back("BAG-1", "1")],
                true,
                vec![pay("cash", "40.00")],
            ),
            "f2",
        )
        .await,
    );
    assert!(words.contains("no-such-key"), "{words}");
}

/// A reversed sale takes no refund, nor does a refund (undone by `refund.reverse`): `refund.of-not-open`.
#[tokio::test]
async fn a_refund_of_what_is_not_open() {
    let s = shop().await;
    let sale = sal_003_sale(&s).await;
    ok(&s.g, "owner", "event.reverse", json!({"event": "s1"}), "x1").await;
    let e = refused(
        &refund(
            &s,
            refunding(
                &sale,
                vec![back("SHOE-43", "1")],
                true,
                vec![pay("cash", "60.00")],
            ),
            "f1",
        )
        .await,
        "refund.of-not-open",
    );
    assert_eq!(e.facts["status"], "reversed", "{e:?}");
    let other = sold(
        &s,
        vec![line("SHOE-44", "1", "60.00", "SR")],
        vec![pay("cash", "60.00")],
        "s2",
    )
    .await;
    let first = refunded(
        &s,
        refunding(
            &other,
            vec![back("SHOE-44", "1")],
            true,
            vec![pay("cash", "60.00")],
        ),
        "f2",
    )
    .await;
    let e = refused(
        &refund(
            &s,
            refunding(
                &number_of(&first),
                vec![back("SHOE-44", "1")],
                true,
                vec![pay("cash", "60.00")],
            ),
            "f3",
        )
        .await,
        "refund.of-not-open",
    );
    assert!(e.message.contains("refund.reverse"), "{}", e.message);
}

/// `event.reverse` refuses a refund and its refunded sale: both are linked.
#[tokio::test]
async fn event_reverse_of_a_refund_or_its_sale() {
    let s = shop().await;
    let sale = sal_003_sale(&s).await;
    refunded(
        &s,
        refunding(
            &sale,
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("cash", "60.00")],
        ),
        "f1",
    )
    .await;
    for (event, key) in [("f1", "x1"), ("s1", "x2")] {
        let e = refused(
            &run(&s.g, "owner", "event.reverse", json!({"event": event}), key).await,
            "event.reverse-linked",
        );
        assert_eq!(e.facts["kind"], "refund_of", "{e:?}");
    }
}

/// A refund is one event: a fault in its money entry (output tax in another currency) leaves nothing, and the next
/// refund is R-000001.
#[tokio::test]
async fn a_refund_is_one_event() {
    let s = shop().await;
    let sale = sal_003_sale(&s).await;
    ok(
        &s.g,
        "owner",
        "account.add",
        json!({"code": "GST-USD", "name": "Output tax in dollars", "kind": "money", "currency": "USD",
               "allow_negative": true}),
        "a-usd",
    )
    .await;
    setting(&s.g, "tax.output_account", "GST-USD").await;
    let before = events(&s.db).await;
    let reply = refund(
        &s,
        refunding(
            &sale,
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("cash", "60.00")],
        ),
        "f1",
    )
    .await;
    assert_eq!(
        error(&reply).rule.map(|r| r.id).as_deref(),
        Some("entry.balances"),
        "{reply:?}"
    );
    assert_eq!(events(&s.db).await, before);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 9);
    setting(&s.g, "tax.output_account", "GST-OUTPUT").await;
    let result = refunded(
        &s,
        refunding(
            &sale,
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("cash", "60.00")],
        ),
        "f2",
    )
    .await;
    assert_eq!(number_of(&result), "R-000001");
}

// ---------------------------------------------------------------- refund.reverse

/// A refund reversed: every line negated (the restock out at the cost written, not today's average); `reversed`; what
/// is left grows back, and a new refund is worked from the posted ones only.
#[tokio::test]
async fn a_refund_reversed() {
    let s = shop().await;
    let sale = sold(
        &s,
        vec![line("BAG-1", "10", "10.00", "SR")],
        vec![pay("cash", "100.00")],
        "s1",
    )
    .await;
    refunded(
        &s,
        refunding(
            &sale,
            vec![back("BAG-1", "8")],
            true,
            vec![pay("cash", "80.00")],
        ),
        "f1",
    )
    .await;
    receive(&s, "LOC-BUGIS", "BAG-1", "8", "50.00", "r-dear").await;
    let cogs = money(&s.db, "COGS").await;
    let done = unrefund(&s, "R-000001", "x1").await;
    assert!(done.is_ok(), "{done:?}");
    let result = done.result_value().unwrap().clone();
    assert_eq!(result["status"], "reversed", "{result}");
    assert_eq!(result["left_minor"], 10_000, "{result}");
    assert_eq!(status(&s.db, "R-000001").await, "reversed");
    let lines = money_lines(&s.db, "R-000001").await;
    let (made, undone) = lines.split_at(lines.len() / 2);
    let negated: Vec<_> = made
        .iter()
        .map(|(a, p, m)| (a.clone(), p.clone(), -m))
        .collect();
    assert_eq!(undone.to_vec(), negated, "every line negated");
    assert_eq!(
        money(&s.db, "COGS").await,
        cogs + 16_000,
        "out at 20.00, as written"
    );
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "BAG-1").await, 8);
    // left is 10 units again: 3 give back round(826 × 3 ÷ 10) = 2.48
    let three = refunded(
        &s,
        refunding(
            &sale,
            vec![back("BAG-1", "3")],
            false,
            vec![pay("cash", "30.00")],
        ),
        "f2",
    )
    .await;
    assert_eq!(figures(&three, 0), (3_000, 248), "{three}");
    assert!(
        !unrefund(&s, "R-000001", "x2").await.is_ok(),
        "reversed once"
    );
}

// ---------------------------------------------------------------- SIM-013: the refund limit

/// SIM-013: staff's refund paying out more than 150.00 waits for approval; 150.00 does not; the owner is not held.
#[tokio::test]
async fn sim_013_a_refund_over_the_limit() {
    let s = shop().await;
    let first = sold(
        &s,
        vec![line("SHOE-43", "1", "150.00", "SR")],
        vec![pay("cash", "150.00")],
        "s1",
    )
    .await;
    let second = sold(
        &s,
        vec![line("SHOE-44", "1", "150.01", "SR")],
        vec![pay("cash", "150.01")],
        "s2",
    )
    .await;
    let third = sold(
        &s,
        vec![line("BAG-1", "1", "200.00", "SR")],
        vec![pay("cash", "200.00")],
        "s3",
    )
    .await;
    let at = refund_as(
        &s,
        "ana",
        refunding(
            &first,
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("cash", "150.00")],
        ),
        "f1",
    )
    .await;
    assert!(at.is_ok(), "{at:?}");
    let over = refund_as(
        &s,
        "ana",
        refunding(
            &second,
            vec![back("SHOE-44", "1")],
            true,
            vec![pay("cash", "150.01")],
        ),
        "f2",
    )
    .await;
    let number = held(&over, "refund-limit");
    assert_eq!(count_of(&s.db, "refund").await, 1, "nothing written");
    let done = approve_as(&s.g, "max", &number, "ok1").await;
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(count_of(&s.db, "refund").await, 2);
    refunded(
        &s,
        refunding(
            &third,
            vec![back("BAG-1", "1")],
            true,
            vec![pay("cash", "200.00")],
        ),
        "f3",
    )
    .await;
}

// ---------------------------------------------------------------- SIM-011: a back-dated sale

/// SIM-011: staff's sale dated yesterday waits for approval with its date; approved, it is posted on that day, at that
/// day's rate (9 %, under a 10 % row from today). The owner's is not held. A sale in the future is invalid.
#[tokio::test]
async fn sim_011_a_back_dated_sale() {
    let s = shop().await;
    ten_percent_from_today(&s).await;
    let (yesterday, today) = days(&s.db).await;
    let dated = |sku: &str| {
        json!({"location": "LOC-BUGIS", "lines": [line(sku, "1", "109.00", "SR")],
               "payments": [pay("cash", "109.00")], "effective_at": format!("{yesterday}T15:00:00+08:00")})
    };
    let reply = run(&s.g, "ana", "sale.record", dated("SHOE-43"), "s1").await;
    let number = held(&reply, "sale-back-dated");
    assert_eq!(count_of(&s.db, "sale").await, 0, "nothing written");
    let done = approve_as(&s.g, "max", &number, "ok1").await;
    assert!(done.is_ok(), "{done:?}");
    let (day, tax): (String, i64) = sqlx::query_as(
        "select (effective_at at time zone 'Asia/Singapore')::date::text, tax_minor from kernel.document \
          where number = 'S-000001'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(
        (day.as_str(), tax),
        (yesterday.as_str(), 900),
        "its own day, 9 %"
    );
    // today's sale by staff is not back-dated: dated this moment, the business's today and never in the future (a
    // fixed hour of today is in the future until that hour)
    let this_moment: String = sqlx::query_scalar(
        "select to_char(now() at time zone 'Asia/Singapore', 'YYYY-MM-DD\"T\"HH24:MI:SS\"+08:00\"')",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert!(this_moment.starts_with(&today), "{this_moment}");
    let now = run(
        &s.g,
        "ana",
        "sale.record",
        json!({"location": "LOC-BUGIS", "lines": [line("SHOE-44", "1", "110.00", "SR")],
               "payments": [pay("cash", "110.00")], "effective_at": this_moment}),
        "s2",
    )
    .await;
    assert!(now.is_ok(), "{now:?}");
    ok(&s.g, "owner", "sale.record", dated("BAG-1"), "s3").await;
    let words = invalid(
        &run(
            &s.g,
            "owner",
            "sale.record",
            json!({"location": "LOC-BUGIS", "lines": [line("BAG-1", "1", "10.00", "SR")],
                   "payments": [pay("cash", "10.00")], "effective_at": "2999-01-01T10:00:00+08:00"}),
            "s4",
        )
        .await,
    );
    assert!(words.contains("future"), "{words}");
}

// ---------------------------------------------------------------- credit notes

/// SAL-007's shape: I-000001 to P-AMY, 2 × 250.00 SR (500.00, tax 41.28); 200.00 paid, 300.00 owed.
async fn half_paid_invoice(s: &Shop) -> String {
    let result = ok(
        &s.g,
        "owner",
        "invoice.issue",
        json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [line("SHOE-43", "2", "250.00", "SR")]}),
        "i1",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "payment.record",
        json!({"invoice": "I-000001", "method": "bank", "amount": "200.00"}),
        "p1",
    )
    .await;
    number_of(&result)
}

/// A credit note settles what is owed first: one unit (250.00) all to the receivable, nothing paid back, owed 50.00;
/// the other unit: 50.00 to the receivable, 200.00 paid back; the invoice `credited`, taking no payment.
#[tokio::test]
async fn a_credit_note_first_settles_what_is_owed() {
    let s = shop().await;
    let invoice = half_paid_invoice(&s).await;
    let first = refunded(
        &s,
        refunding(&invoice, vec![back("SHOE-43", "1")], true, vec![]),
        "c1",
    )
    .await;
    assert_eq!(figures(&first, 0), (25_000, 2_064), "{first}");
    assert_eq!(first["owed_minor"], 5_000, "{first}");
    assert_eq!(first["invoice_status"], "part_paid", "{first}");
    assert_eq!(owes(&s.db, "P-AMY").await, 5_000);
    assert_eq!(
        on_account(&s.db, "R-000001", "RECEIVABLE").await,
        -25_000,
        "to the receivable, under the party"
    );
    let e = refused(
        &run(
            &s.g,
            "owner",
            "payment.record",
            json!({"invoice": invoice, "method": "bank", "amount": "50.01"}),
            "p2",
        )
        .await,
        "payment.over",
    );
    assert_eq!(e.facts["owed_minor"], 5_000, "{e:?}");
    // the rest: 250.00, of which 50.00 settles what is owed and 200.00 is paid back
    let e = refused(
        &refund(
            &s,
            refunding(
                &invoice,
                vec![back("SHOE-43", "1")],
                true,
                vec![pay("cash", "250.00")],
            ),
            "c2",
        )
        .await,
        "refund.payments",
    );
    assert!(e.message.contains("200.00"), "{}", e.message);
    let second = refunded(
        &s,
        refunding(
            &invoice,
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("cash", "200.00")],
        ),
        "c3",
    )
    .await;
    assert_eq!(second["owed_minor"], 0, "{second}");
    assert_eq!(second["invoice_status"], "credited", "{second}");
    assert_eq!(status(&s.db, &invoice).await, "credited");
    assert_eq!(owes(&s.db, "P-AMY").await, 0);
    assert_eq!(money(&s.db, "CASH").await, -20_000);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 10);
    let e = refused(
        &run(
            &s.g,
            "owner",
            "payment.record",
            json!({"invoice": invoice, "method": "bank", "amount": "1.00"}),
            "p3",
        )
        .await,
        "payment.invoice-not-open",
    );
    assert_eq!(e.facts["status"], "credited", "{e:?}");
}

/// A refunded invoice is not voided, and its payments are not reversed: each refusal names the refund.
#[tokio::test]
async fn a_refunded_invoice_is_not_voided_nor_its_payment_reversed() {
    let s = shop().await;
    let invoice = half_paid_invoice(&s).await;
    refunded(
        &s,
        refunding(&invoice, vec![back("SHOE-43", "1")], true, vec![]),
        "c1",
    )
    .await;
    let before = events(&s.db).await;
    let e = refused(
        &run(
            &s.g,
            "owner",
            "invoice.void",
            json!({"invoice": invoice}),
            "v1",
        )
        .await,
        "invoice.void-refunded",
    );
    assert!(e.message.contains("R-000001"), "{}", e.message);
    let e = refused(
        &run(
            &s.g,
            "owner",
            "payment.reverse",
            json!({"payment": "P-000001"}),
            "u1",
        )
        .await,
        "payment.reverse-refunded",
    );
    assert!(e.message.contains("R-000001"), "{}", e.message);
    assert_eq!(events(&s.db).await, before, "nothing written");
}

/// A credit note reversed: the receivable owes it again; a credited invoice moves back by what is owed.
#[tokio::test]
async fn a_credit_note_reversed() {
    let s = shop().await;
    let invoice = half_paid_invoice(&s).await;
    refunded(
        &s,
        refunding(&invoice, vec![back("SHOE-43", "1")], true, vec![]),
        "c1",
    )
    .await;
    refunded(
        &s,
        refunding(
            &invoice,
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("cash", "200.00")],
        ),
        "c2",
    )
    .await;
    let done = unrefund(&s, "R-000002", "x1").await;
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(status(&s.db, &invoice).await, "part_paid");
    assert_eq!(owes(&s.db, "P-AMY").await, 5_000);
    assert_eq!(money(&s.db, "CASH").await, 0);
}

/// SGP-003's credit half: each credit note gives back its invoice's own figures, after the setting is switched. By
/// document (tax 35, 35, 34): whole 12.56 / 1.04, line 3 alone 4.18 / 0.34; by line: whole 12.57 / 1.05.
#[tokio::test]
async fn sgp_003_credit_notes_by_their_invoice_s_rounding() {
    for (rounding, switched, total, tax) in [
        ("document", "line", 1_256, 104),
        ("line", "document", 1_257, 105),
    ] {
        let s = shop_rounded(rounding).await;
        let three = || {
            vec![
                line("SHOE-43", "1", "3.84", "SR"),
                line("SHOE-44", "1", "3.84", "SR"),
                line("BAG-1", "1", "3.84", "SR"),
            ]
        };
        for key in ["i1", "i2"] {
            ok(
                &s.g,
                "owner",
                "invoice.issue",
                json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": three(), "prices_include_tax": false}),
                key,
            )
            .await;
        }
        setting(&s.g, "tax.rounding", switched).await;
        let whole = refunded(
            &s,
            refunding(
                "I-000001",
                vec![
                    back("SHOE-43", "1"),
                    back("SHOE-44", "1"),
                    back("BAG-1", "1"),
                ],
                true,
                vec![],
            ),
            "c1",
        )
        .await;
        assert_eq!(
            (whole["total_minor"].clone(), whole["tax_minor"].clone()),
            (json!(total), json!(tax)),
            "{rounding}: {whole}"
        );
        assert_eq!(status(&s.db, "I-000001").await, "credited");
        if rounding == "document" {
            let third = refunded(
                &s,
                refunding("I-000002", vec![back("BAG-1", "1")], true, vec![]),
                "c2",
            )
            .await;
            assert_eq!(figures(&third, 0), (418, 34), "{third}");
        }
    }
}

// ---------------------------------------------------------------- exchanges

/// SIM-012's sale: SHOE-43 1 × 60.00 cash at an average of 23.00, SHOE-44 at 26.00.
async fn sim_012_shop() -> Shop {
    let s = shop().await;
    shoe_at_23(&s).await;
    receive(&s, "LOC-BUGIS", "SHOE-44", "10", "32.00", "r-32").await;
    sold(
        &s,
        vec![line("SHOE-43", "1", "60.00", "SR")],
        vec![pay("cash", "60.00")],
        "s1",
    )
    .await;
    s
}

/// SIM-012: SHOE-43 exchanged for SHOE-44 at 65.00, cash 5.00: one event of four entries; R-000001 (`refund_of`)
/// gives back 60.00 and 23.00 of cost; S-000002 (`exchange_of`) takes 65.00 (tax 5.37) and 26.00 of cost.
#[tokio::test]
async fn sim_012_an_exchange_to_a_dearer_size() {
    let s = sim_012_shop().await;
    let before = events(&s.db).await;
    let reply = exchange(
        &s,
        exchanging(
            "S-000001",
            vec![back("SHOE-43", "1")],
            vec![line("SHOE-44", "1", "65.00", "SR")],
            pay("cash", "5.00"),
        ),
        "e1",
    )
    .await;
    assert!(reply.is_ok(), "{reply:?}");
    let result = reply.result_value().unwrap().clone();
    assert_eq!(result["refund"], "R-000001", "{result}");
    assert_eq!(result["sale"], "S-000002", "{result}");
    assert_eq!(result["difference_minor"], 500, "{result}");
    assert_eq!(events(&s.db).await, before + 1, "one event");
    let (key, entries) = event_of(&s.db, "R-000001").await;
    assert_eq!((key.as_str(), entries), ("e1", 4));
    assert_eq!(event_of(&s.db, "S-000002").await.0, "e1");
    assert_eq!(
        links_from(&s.db, "R-000001", "refund_of").await,
        vec!["S-000001"]
    );
    assert_eq!(
        links_from(&s.db, "S-000002", "exchange_of").await,
        vec!["S-000001"]
    );
    assert_eq!(on_account(&s.db, "R-000001", "CASH").await, -6_000);
    assert_eq!(on_account(&s.db, "R-000001", "INVENTORY").await, 2_300);
    assert_eq!(on_account(&s.db, "S-000002", "CASH").await, 6_500);
    assert_eq!(on_account(&s.db, "S-000002", "GST-OUTPUT").await, -537);
    assert_eq!(on_account(&s.db, "S-000002", "INVENTORY").await, -2_600);
    assert_eq!(money(&s.db, "CASH").await, 6_500, "60.00 then 5.00 net");
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 20);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-44").await, 19);
}

/// Cheaper: the shop pays back 5.00 (−5.00); the same price: 0.00. Another amount: `exchange.payments`, naming both
/// totals and the difference.
#[tokio::test]
async fn an_exchange_paying_back_or_at_the_same_price() {
    let s = shop().await;
    sold(
        &s,
        vec![line("SHOE-44", "1", "65.00", "SR")],
        vec![pay("cash", "65.00")],
        "s1",
    )
    .await;
    sold(
        &s,
        vec![line("SHOE-44", "1", "65.00", "SR")],
        vec![pay("cash", "65.00")],
        "s2",
    )
    .await;
    let e = refused(
        &exchange(
            &s,
            exchanging(
                "S-000001",
                vec![back("SHOE-44", "1")],
                vec![line("SHOE-43", "1", "60.00", "SR")],
                pay("cash", "5.00"),
            ),
            "e0",
        )
        .await,
        "exchange.payments",
    );
    assert!(
        e.message.contains("65.00") && e.message.contains("60.00") && e.message.contains("-5.00"),
        "{}",
        e.message
    );
    let cash = money(&s.db, "CASH").await;
    let back_five = exchange(
        &s,
        exchanging(
            "S-000001",
            vec![back("SHOE-44", "1")],
            vec![line("SHOE-43", "1", "60.00", "SR")],
            pay("cash", "-5.00"),
        ),
        "e1",
    )
    .await;
    assert!(back_five.is_ok(), "{back_five:?}");
    assert_eq!(money(&s.db, "CASH").await, cash - 500);
    let same = exchange(
        &s,
        exchanging(
            "S-000002",
            vec![back("SHOE-44", "1")],
            vec![line("BAG-1", "1", "65.00", "SR")],
            pay("cash", "0.00"),
        ),
        "e2",
    )
    .await;
    assert!(same.is_ok(), "{same:?}");
    assert_eq!(money(&s.db, "CASH").await, cash - 500);
}

/// SAL-004: a fault between the two documents (the new size short: back-orders off) leaves nothing written and no
/// number taken; the next refund is R-000001.
#[tokio::test]
async fn sal_004_a_fault_between_the_two_documents() {
    let s = sim_012_shop().await;
    let before = events(&s.db).await;
    let reply = exchange(
        &s,
        exchanging(
            "S-000001",
            vec![back("SHOE-43", "1")],
            vec![line("SHOE-44", "21", "65.00", "SR")],
            pay("cash", "1305.00"),
        ),
        "e1",
    )
    .await;
    refused(&reply, "account.no-negative");
    assert_eq!(events(&s.db).await, before, "no event");
    assert_eq!(count_of(&s.db, "refund").await, 0);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 19);
    let result = refunded(
        &s,
        refunding(
            "S-000001",
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("cash", "60.00")],
        ),
        "f1",
    )
    .await;
    assert_eq!(number_of(&result), "R-000001");
}

/// The returns of an exchange count as refunded: the only unit exchanged, a refund of it is over.
#[tokio::test]
async fn an_exchange_s_returns_count_as_refunded() {
    let s = sim_012_shop().await;
    let done = exchange(
        &s,
        exchanging(
            "S-000001",
            vec![back("SHOE-43", "1")],
            vec![line("SHOE-44", "1", "65.00", "SR")],
            pay("cash", "5.00"),
        ),
        "e1",
    )
    .await;
    assert!(done.is_ok(), "{done:?}");
    refused(
        &refund(
            &s,
            refunding(
                "S-000001",
                vec![back("SHOE-43", "1")],
                true,
                vec![pay("cash", "60.00")],
            ),
            "f1",
        )
        .await,
        "refund.over",
    );
}

/// An exchange reversed whole by its R-: both documents `reversed`, stock and cash back. Refused while its S- has a
/// posted refund of its own.
#[tokio::test]
async fn an_exchange_reversed_whole() {
    let s = sim_012_shop().await;
    let done = exchange(
        &s,
        exchanging(
            "S-000001",
            vec![back("SHOE-43", "1")],
            vec![line("SHOE-44", "1", "65.00", "SR")],
            pay("cash", "5.00"),
        ),
        "e1",
    )
    .await;
    assert!(done.is_ok(), "{done:?}");
    refunded(
        &s,
        refunding(
            "S-000002",
            vec![back("SHOE-44", "1")],
            true,
            vec![pay("cash", "65.00")],
        ),
        "f1",
    )
    .await;
    let e = refused(
        &unrefund(&s, "R-000001", "x1").await,
        "refund.reverse-refunded",
    );
    assert!(e.message.contains("R-000002"), "{}", e.message);
    let undo = unrefund(&s, "R-000002", "x2").await;
    assert!(undo.is_ok(), "{undo:?}");
    let whole = unrefund(&s, "R-000001", "x3").await;
    assert!(whole.is_ok(), "{whole:?}");
    assert_eq!(status(&s.db, "R-000001").await, "reversed");
    assert_eq!(status(&s.db, "S-000002").await, "reversed");
    assert_eq!(status(&s.db, "S-000001").await, "posted");
    assert_eq!(money(&s.db, "CASH").await, 6_000);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 19);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-44").await, 20);
}

// ---------------------------------------------------------------- concurrency

/// SAL-008: an exchange and a sale of the same two variants at once, 200 times: never a deadlock; the numbers of each
/// type without gaps.
#[tokio::test]
async fn sal_008_exchanges_and_a_sale_at_once() {
    let s = shop().await;
    receive(&s, "LOC-BUGIS", "SHOE-44", "400", "20.00", "r-many").await;
    let (one, two) = (own_gate(&s.db).await, own_gate(&s.db).await);
    for round in 0..200 {
        let sale = sold(
            &s,
            vec![line("SHOE-43", "1", "60.00", "SR")],
            vec![pay("cash", "60.00")],
            &format!("s-{round}"),
        )
        .await;
        let (key_e, key_t) = (format!("e-{round}"), format!("t-{round}"));
        let (a, b) = tokio::join!(
            run(
                &one,
                "owner",
                "exchange.record",
                exchanging(
                    &sale,
                    vec![back("SHOE-43", "1")],
                    vec![line("SHOE-44", "1", "60.00", "SR")],
                    pay("cash", "0.00"),
                ),
                &key_e,
            ),
            run(
                &two,
                "owner",
                "sale.record",
                json!({"location": "LOC-BUGIS",
                       "lines": [line("SHOE-44", "1", "60.00", "SR"), line("SHOE-43", "1", "60.00", "SR")],
                       "payments": [pay("cash", "120.00")]}),
                &key_t,
            ),
        );
        assert!(a.is_ok() && b.is_ok(), "round {round}: {a:?} {b:?}");
        receive(
            &s,
            "LOC-BUGIS",
            "SHOE-43",
            "1",
            "20.00",
            &format!("r-{round}"),
        )
        .await;
    }
    for (doc_type, count) in [("sale", 600), ("refund", 200)] {
        let (n, last): (i64, String) =
            sqlx::query_as("select count(*), max(number) from kernel.document where doc_type = $1")
                .bind(doc_type)
                .fetch_one(&s.db.owner)
                .await
                .unwrap();
        assert_eq!(n, count, "{doc_type}");
        assert!(last.ends_with(&format!("{count:06}")), "{doc_type}: {last}");
    }
}

/// Two refunds of the last units at once, 200 times: one passes, the other is `refund.over`; never a deadlock.
#[tokio::test]
async fn two_refunds_of_the_last_units_at_once() {
    let s = shop().await;
    receive(&s, "LOC-BUGIS", "BAG-1", "600", "20.00", "r-many").await;
    let (one, two) = (own_gate(&s.db).await, own_gate(&s.db).await);
    for round in 0..200 {
        let sale = sold(
            &s,
            vec![line("BAG-1", "3", "10.00", "SR")],
            vec![pay("cash", "30.00")],
            &format!("s-{round}"),
        )
        .await;
        let two_back = || {
            refunding(
                &sale,
                vec![back("BAG-1", "2")],
                false,
                vec![pay("cash", "20.00")],
            )
        };
        let (key_a, key_b) = (format!("a-{round}"), format!("b-{round}"));
        let (a, b) = tokio::join!(
            run(&one, "owner", "refund.record", two_back(), &key_a),
            run(&two, "owner", "refund.record", two_back(), &key_b),
        );
        let passed = [&a, &b].iter().filter(|r| r.is_ok()).count();
        assert_eq!(passed, 1, "round {round}: {a:?} {b:?}");
        refused(if a.is_ok() { &b } else { &a }, "refund.over");
    }
}

// ---------------------------------------------------------------- the line's cost

/// The line's cost, kept from now on, and backfilled from an older sale's valued lines in line order where the variant
/// and the units match; a line left without one is refused at refund, naming the sale.
#[tokio::test]
async fn the_line_cost_backfilled() {
    let s = shop().await;
    shoe_at_23(&s).await;
    let sale = sal_003_sale(&s).await;
    let costs = || async {
        sqlx::query_scalar::<_, Option<i64>>(
            "select l.cost_minor from kernel.document_line l join kernel.document d \
                on d.business_id = l.business_id and d.id = l.document_id where d.number = $1 order by l.line_no",
        )
        .bind("S-000001")
        .fetch_all(&s.db.owner)
        .await
        .unwrap()
    };
    assert_eq!(costs().await, vec![Some(2_300), Some(2_000)], "kept");
    // as before the column: no cost; the backfill finds both
    let mut tx = s.db.owner.begin().await.unwrap();
    for statement in [
        "alter table kernel.document_line disable trigger document_line_unchangeable",
        "update kernel.document_line set cost_minor = null",
        "select kernel.backfill_line_costs()",
        "alter table kernel.document_line enable trigger document_line_unchangeable",
    ] {
        sqlx::query(statement).execute(&mut *tx).await.unwrap();
    }
    tx.commit().await.unwrap();
    assert_eq!(costs().await, vec![Some(2_300), Some(2_000)], "backfilled");
    // a line whose units don't match its valued line is left without one
    let mut tx = s.db.owner.begin().await.unwrap();
    for statement in [
        "alter table kernel.document_line disable trigger document_line_unchangeable",
        "update kernel.document_line set cost_minor = null",
        "update kernel.document_line set quantity = 2 where line_no = 1 and document_id = \
         (select id from kernel.document where number = 'S-000001')",
        "select kernel.backfill_line_costs()",
        "update kernel.document_line set quantity = 1 where line_no = 1 and document_id = \
         (select id from kernel.document where number = 'S-000001')",
        "alter table kernel.document_line enable trigger document_line_unchangeable",
    ] {
        sqlx::query(statement).execute(&mut *tx).await.unwrap();
    }
    tx.commit().await.unwrap();
    assert_eq!(costs().await, vec![None, Some(2_000)], "the check");
    let words = invalid(
        &refund(
            &s,
            refunding(
                &sale,
                vec![back("SHOE-43", "1")],
                true,
                vec![pay("cash", "60.00")],
            ),
            "f1",
        )
        .await,
    );
    assert!(words.contains(&sale) && words.contains("cost"), "{words}");
}

/// The tasks to order more, open and done, by article.
async fn to_order(s: &Shop) -> Vec<(String, String)> {
    sqlx::query_as(
        "select v.sku, t.status from control.task t join kernel.item_variant v on t.subject_key like v.id || '/%' \
          where t.kind = 'reorder' order by t.id, v.sku",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap()
}

/// The job that watches for low stock, round after round until it has read everything.
async fn low_runs(s: &Shop) {
    for _ in 0..20 {
        match s.g.run_job("stock.low", "test").await.unwrap() {
            ledger_gate::jobs::JobRun::Ran {
                status, outcome, ..
            } => {
                assert_eq!(status, "done", "{outcome}");
                if outcome["read"] == 0 {
                    return;
                }
            }
            other => panic!("{other:?}"),
        }
    }
    panic!("it reads on and on");
}

async fn watched(s: &Shop, sku: &str) {
    ok(
        &s.g,
        "owner",
        "reorder.set",
        json!({"sku": sku, "location": "LOC-BUGIS", "min_qty": "8", "target_qty": "12"}),
        &format!("rp-{sku}"),
    )
    .await;
}

/// STK-020: a shop runs low by what it sells. A sale, a refund whose goods come back, an exchange and a refund undone are read
/// as a loss or a delivery is: the task opens and closes at the next round, not at three in the morning.
#[tokio::test]
async fn stk_020_a_sale_tells_at_once_what_runs_low() {
    let s = shop().await;
    // ten of each stand on the shelf
    watched(&s, "SHOE-43").await;
    // what came before the sale is read before it: a delivery read late would tell of today's shelf too
    low_runs(&s).await;
    assert!(to_order(&s).await.is_empty());
    let task = |sku: &str, status: &str| (sku.to_string(), status.to_string());
    let three = |sku: &str| {
        (
            vec![line(sku, "3", "60.00", "SR")],
            vec![pay("cash", "180.00")],
        )
    };
    let (lines, paid) = three("SHOE-43");
    let first = sold(&s, lines, paid, "low-1").await;
    low_runs(&s).await;
    assert_eq!(to_order(&s).await, [task("SHOE-43", "open")], "sold to 7");
    // one comes back to the shelf: 8, the minimum
    refunded(
        &s,
        refunding(
            &first,
            vec![back("SHOE-43", "1")],
            true,
            vec![pay("cash", "60.00")],
        ),
        "low-2",
    )
    .await;
    low_runs(&s).await;
    assert_eq!(to_order(&s).await, [task("SHOE-43", "closed")], "8 again");
    // a 44 is swapped for a 43: 7
    let other = {
        let (lines, paid) = three("SHOE-44");
        sold(&s, lines, paid, "low-3").await
    };
    let swapped = exchange(
        &s,
        exchanging(
            &other,
            vec![back("SHOE-44", "1")],
            vec![line("SHOE-43", "1", "60.00", "SR")],
            pay("cash", "0.00"),
        ),
        "low-4",
    )
    .await;
    assert!(swapped.is_ok(), "{swapped:?}");
    low_runs(&s).await;
    let now = to_order(&s).await;
    assert_eq!(now, [task("SHOE-43", "closed"), task("SHOE-43", "open")]);
    // the exchange undone: 8; and the first refund undone, whose pair goes off the shelf again: 7
    let reply = unrefund(&s, "R-000002", "low-5").await;
    assert!(reply.is_ok(), "{reply:?}");
    low_runs(&s).await;
    let now = to_order(&s).await;
    assert_eq!(now, [task("SHOE-43", "closed"), task("SHOE-43", "closed")]);
    let reply = unrefund(&s, "R-000001", "low-6").await;
    assert!(reply.is_ok(), "{reply:?}");
    low_runs(&s).await;
    let now = to_order(&s).await;
    assert_eq!(now.len(), 3, "{now:?}");
    assert_eq!(now[2], task("SHOE-43", "open"));
}

/// One sale makes two articles low, and the consumer stops between the two: the second is told of at the next round. Numbered
/// by its place among those still to do, it had the first one's key, and the consumer stood still at that sale (STK-020).
#[tokio::test]
async fn stk_020_what_was_done_first_does_not_stop_the_second() {
    let s = shop().await;
    // ten of each stand on the shelf
    watched(&s, "SHOE-43").await;
    watched(&s, "SHOE-44").await;
    low_runs(&s).await;
    sold(
        &s,
        vec![
            line("SHOE-43", "3", "60.00", "SR"),
            line("SHOE-44", "3", "60.00", "SR"),
        ],
        vec![pay("cash", "360.00")],
        "low-1",
    )
    .await;
    let seq: i64 =
        sqlx::query_scalar("select seq from kernel.event where idempotency_key = 'low-1'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    // the first of the two was done, and then the machine went off
    s.g.feed_command(
        "stock.low",
        seq,
        0,
        "reorder.flag",
        json!({"sku": "SHOE-43", "location": "LOC-BUGIS"}),
    )
    .await
    .unwrap();
    low_runs(&s).await;
    let mut now = to_order(&s).await;
    now.sort();
    let open = |sku: &str| (sku.to_string(), "open".to_string());
    assert_eq!(now, [open("SHOE-43"), open("SHOE-44")]);
    // the sale read once more, as after a crash before the cursor moved: nothing twice
    let moved = sqlx::query(
        "update control.feed_cursor set last_event_no = $1 where consumer = 'stock.low'",
    )
    .bind(seq - 1)
    .execute(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(moved.rows_affected(), 1);
    low_runs(&s).await;
    assert_eq!(to_order(&s).await.len(), 2);
    // one delivery ends both; and the night, which looks at every article, tells of both in one run
    let line = |sku: &str| json!({"sku": sku, "quantity": "5", "unit_cost": "26.00"});
    ok(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY", "lines": [line("SHOE-43"), line("SHOE-44")]}),
        "low-2",
    )
    .await;
    low_runs(&s).await;
    let now = to_order(&s).await;
    assert!(now.iter().all(|(_, status)| status == "closed"), "{now:?}");
    ok(
        &s.g,
        "owner",
        "stock.adjust",
        json!({"location": "LOC-BUGIS", "reason": "lost", "lines": [{"sku": "SHOE-43", "quantity": "6"}, {"sku": "SHOE-44", "quantity": "6"}]}),
        "low-3",
    )
    .await;
    let night = s.g.run_job("stock.reorder-night", "test").await.unwrap();
    assert!(
        matches!(night, ledger_gate::jobs::JobRun::Ran { ref status, .. } if status == "done"),
        "{night:?}"
    );
    let now = to_order(&s).await;
    let open = now.iter().filter(|(_, status)| status == "open").count();
    assert_eq!(open, 2, "{now:?}");
}
