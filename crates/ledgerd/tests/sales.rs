//! A sale through the gate (milestone M8, task 5a; design `m8-shop-track.md`, section 21.3): the stock and sales
//! modules wired, the reference country packs (`ref-stock-country`, `ref-sales-country`: the accounts, the GST table and
//! the tax codes) and the stock and sales packs installed, as level 1 says. Cases SAL-001, SAL-002, SAL-009 to SAL-011,
//! STK-001 and STK-014 (sale halves). Written before the code.
//!
//! `sale.record` takes the location, the lines (`sku`, `quantity`, `unit_price`, `tax_code`, `discount`), an
//! `order_discount`, the `payments` (`method`, `amount`), a `party`, and an order's `source` and `outside_ref`. Prices
//! include tax. The kernel (`kernel.record_sale`) works out every share, tax and total: half up, the remainder on the
//! last line (21.2.2). The rule words: `sale.tax-code`, `sale.tax-code-side`, `sale.payments`, `sale.zero`,
//! `tax.rounding-unset`, `sale.lines-agree`; the kernel's `account.no-negative`, `document.outside-ref-taken`; the
//! stock module's `stock.not-a-location`; the sales pack's rule `sale-discount-limit` (held, exit 3).
#![cfg(all(feature = "mod-sales", feature = "mod-stock"))]

mod support;

use ledger_api::{CommandRequest, ErrorBody, ErrorCode, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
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

/// A shop that sells: the business, its four packs, two shops, the shoes (ten of each at 20.00 at LOC-BUGIS), two
/// customers, a supplier, `ana` (staff) and `max` (manager) at SHOP-BUGIS, and the sales settings.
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

/// Held for approval (exit 3): the request's number.
fn held(reply: &Reply) -> String {
    let e = error(reply);
    assert_eq!(e.code, ErrorCode::NeedsApproval, "{reply:?}");
    assert_eq!(reply.exit_code(), 3);
    e.facts["request"].as_str().unwrap().to_string()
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

/// The shop, with `tax.rounding` set to `rounding` (or left unset).
async fn shop_rounded(rounding: Option<&str>) -> Shop {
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
    for party in ["P-AMY", "P-AMY-2"] {
        ok(
            &g,
            "owner",
            "party.add",
            json!({"code": party, "kind": "person", "name": "Amy", "roles": ["customer"]}),
            &format!("p-{party}"),
        )
        .await;
    }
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
    // the sales pack's settings have no default: the business sets them (sales.method.bank stays unset)
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
        ("sales.method.card", "CARD-CLEARING"),
    ] {
        setting(&g, code, value).await;
    }
    if let Some(rounding) = rounding {
        setting(&g, "tax.rounding", rounding).await;
    }
    for sku in ["SHOE-43", "SHOE-44", "BAG-1"] {
        ok(
            &g,
            "owner",
            "stock.receive",
            json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
                   "lines": [{"sku": sku, "quantity": "10", "unit_cost": "20.00"}]}),
            &format!("r-{sku}"),
        )
        .await;
    }
    Shop { db, g }
}

/// The shop, tax rounded per line.
async fn shop() -> Shop {
    shop_rounded(Some("line")).await
}

/// A line of a sale, without a discount.
fn line(sku: &str, quantity: &str, price: &str, code: &str) -> Value {
    json!({"sku": sku, "quantity": quantity, "unit_price": price, "tax_code": code})
}

fn pay(method: &str, amount: &str) -> Value {
    json!({"method": method, "amount": amount})
}

/// A sale at LOC-BUGIS of these lines, paid so.
fn at_bugis(lines: Vec<Value>, payments: Vec<Value>) -> Value {
    json!({"location": "LOC-BUGIS", "lines": lines, "payments": payments})
}

async fn sell(s: &Shop, actor: &str, inputs: Value, key: &str) -> Reply {
    run(&s.g, actor, "sale.record", inputs, key).await
}

async fn sold(s: &Shop, actor: &str, inputs: Value, key: &str) -> Value {
    ok(&s.g, actor, "sale.record", inputs, key).await
}

async fn receive(s: &Shop, sku: &str, quantity: i64, cost: &str, key: &str) {
    ok(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
               "lines": [{"sku": sku, "quantity": quantity.to_string(), "unit_cost": cost}]}),
        key,
    )
    .await;
}

/// On hand in an account (a location or a boundary), in whole units.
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

/// How many sale documents the business holds.
async fn sales_count(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.document where doc_type = 'sale'")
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

/// A sale document: its status, total, tax, unit and party.
struct Doc {
    status: String,
    total: i64,
    tax: i64,
    unit: String,
    party: Option<String>,
    entries: i64,
}

async fn doc(db: &TestDb, number: &str) -> Doc {
    let row = sqlx::query(
        "select d.status, d.total_minor, d.tax_minor, u.code, p.code, \
                (select count(*) from kernel.entry e where e.business_id = d.business_id and e.document_id = d.id) \
           from kernel.document d \
           join foundation.org_unit u on u.business_id = d.business_id and u.id = d.org_unit_id \
           left join kernel.party p on p.business_id = d.business_id and p.id = d.party_id \
          where d.number = $1",
    )
    .bind(number)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    Doc {
        status: row.get(0),
        total: row.get(1),
        tax: row.get(2),
        unit: row.get(3),
        party: row.get(4),
        entries: row.get(5),
    }
}

/// A document line as the kernel wrote it.
#[derive(Debug, PartialEq)]
struct Kept {
    sku: String,
    total: i64,
    tax: i64,
    rate: Option<String>,
    code: String,
    discount: i64,
    share: i64,
}

async fn kept_lines(db: &TestDb, number: &str) -> Vec<Kept> {
    sqlx::query(
        "select v.sku, l.total_minor, l.tax_minor, pg_catalog.trim_scale(l.tax_rate)::text, l.tax_code, \
                l.discount_minor, l.order_discount_minor \
           from kernel.document_line l \
           join kernel.document d on d.business_id = l.business_id and d.id = l.document_id \
           join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id \
          where d.number = $1 order by l.line_no",
    )
    .bind(number)
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .into_iter()
    .map(|row| Kept {
        sku: row.get(0),
        total: row.get(1),
        tax: row.get(2),
        rate: row.get(3),
        code: row.get(4),
        discount: row.get(5),
        share: row.get(6),
    })
    .collect()
}

fn shares(lines: &[Kept]) -> Vec<i64> {
    lines.iter().map(|l| l.share).collect()
}

fn taxes(lines: &[Kept]) -> Vec<i64> {
    lines.iter().map(|l| l.tax).collect()
}

fn totals(lines: &[Kept]) -> Vec<i64> {
    lines.iter().map(|l| l.total).collect()
}

/// The money lines of a document's money entry, by account, in minor units (each account once).
async fn money_lines(db: &TestDb, number: &str) -> Vec<(String, i64)> {
    sqlx::query(
        "select a.code, l.amount_minor from kernel.entry_line l \
           join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id \
           join kernel.document d on d.business_id = e.business_id and d.id = e.document_id \
           join kernel.account a on a.business_id = l.business_id and a.id = l.account_id \
          where d.number = $1 and e.kind = 'money' order by l.line_no",
    )
    .bind(number)
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.get(0), row.get(1)))
    .collect()
}

fn number_of(result: &Value) -> String {
    result["document"]
        .as_str()
        .unwrap_or_else(|| panic!("no document: {result}"))
        .to_string()
}

async fn business_id(db: &TestDb) -> String {
    sqlx::query_scalar("select id::text from foundation.business")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// A transaction as the gate opens one for a command, on the owner's pool: for calling the kernel directly.
async fn command_tx<'a>(pool: &'a PgPool, business: &str) -> sqlx::Transaction<'a, sqlx::Postgres> {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true), \
                set_config('ledger.command', 'test', true), set_config('ledger.actor', 'owner', true)",
    )
    .bind(business)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx
}

// ---------------------------------------------------------------- the cases

/// SAL-001: one document, two lines, two entries under it, one event.
#[tokio::test]
async fn sal_001_a_sale_of_two_variants() {
    let s = shop().await;
    let before = events(&s.db).await;
    let result = sold(
        &s,
        "owner",
        at_bugis(
            vec![
                line("SHOE-43", "1", "60.00", "SR"),
                line("SHOE-44", "2", "50.00", "SR"),
            ],
            vec![pay("cash", "160.00")],
        ),
        "s1",
    )
    .await;
    assert_eq!(number_of(&result), "S-000001", "{result}");
    assert_eq!(events(&s.db).await, before + 1, "one event");
    let d = doc(&s.db, "S-000001").await;
    assert_eq!(d.status, "posted");
    assert_eq!(d.unit, "SHOP-BUGIS", "the location's unit");
    // 6000 × 9 ÷ 109 = 495.41 → 495; 10000 × 9 ÷ 109 = 825.69 → 826
    assert_eq!((d.total, d.tax), (16_000, 1_321));
    assert_eq!(d.entries, 2, "a quantity entry and a money entry");
    let lines = kept_lines(&s.db, "S-000001").await;
    assert_eq!(lines.len(), 2);
    assert_eq!(totals(&lines), vec![6_000, 10_000]);
    assert_eq!(taxes(&lines), vec![495, 826]);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 9);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-44").await, 8);
    assert_eq!(on_hand(&s.db, "BND-CUSTOMERS", "SHOE-43").await, 1);
    assert_eq!(on_hand(&s.db, "BND-CUSTOMERS", "SHOE-44").await, 2);
    assert_eq!(money(&s.db, "CASH").await, 16_000);
    assert_eq!(money(&s.db, "SALES").await, -14_679);
    assert_eq!(money(&s.db, "GST-OUTPUT").await, -1_321);
    assert_eq!(money(&s.db, "COGS").await, 6_000);
    assert_eq!(money(&s.db, "INVENTORY").await, 60_000 - 6_000);
    // the cost of goods per line, in the event's result
    let costs: Vec<(String, i64)> = result["lines"]
        .as_array()
        .unwrap_or_else(|| panic!("{result}"))
        .iter()
        .map(|l| {
            (
                l["sku"].as_str().unwrap().to_string(),
                l["cost_minor"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        costs,
        vec![("SHOE-43".into(), 2_000), ("SHOE-44".into(), 4_000)]
    );
}

/// SAL-002: 2 × 60.00 at SR 9 %, GST included: tax 12000 × 9 ÷ 109 = 990.8 → 991.
#[tokio::test]
async fn sal_002_the_worked_sale() {
    let s = shop().await;
    let result = sold(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "2", "60.00", "SR")],
            vec![pay("cash", "120.00")],
        ),
        "s1",
    )
    .await;
    assert_eq!(result["total_minor"], 12_000, "{result}");
    assert_eq!(result["tax_minor"], 991, "{result}");
    assert_eq!(money(&s.db, "CASH").await, 12_000);
    assert_eq!(money(&s.db, "SALES").await, -11_009);
    assert_eq!(money(&s.db, "GST-OUTPUT").await, -991);
    let lines = kept_lines(&s.db, "S-000001").await;
    assert_eq!(lines[0].code, "SR");
    assert_eq!(lines[0].rate.as_deref(), Some("9"));
    assert_eq!(lines[0].tax, 991);
    assert_eq!(money(&s.db, "COGS").await, 4_000, "2 × the average 20.00");
    assert_eq!(money(&s.db, "INVENTORY").await, 60_000 - 4_000);
}

// ---------------------------------------------------------------- SAL-009: the discount limit

/// A line of 100.00 with a discount.
fn discounted(discount: &str) -> Value {
    json!({"sku": "SHOE-43", "quantity": "1", "unit_price": "100.00", "tax_code": "SR", "discount": discount})
}

async fn approve_as(g: &Gate, actor: &str, number: &str, key: &str) -> Reply {
    let mut asked = request(json!({"request": number}));
    asked.reason = Some("checked".into());
    g.run_as(&who(actor), "approval.approve", &asked, Some(key), false)
        .await
}

/// Staff, 25 % off a line: held, nothing written; approved by a manager, posted.
#[tokio::test]
async fn sal_009_a_discount_over_the_limit_is_held() {
    let s = shop().await;
    let reply = sell(
        &s,
        "ana",
        at_bugis(vec![discounted("25.00")], vec![pay("cash", "75.00")]),
        "s1",
    )
    .await;
    let number = held(&reply);
    assert_eq!(sales_count(&s.db).await, 0, "nothing written");
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 10);
    let done = approve_as(&s.g, "max", &number, "ok1").await;
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(sales_count(&s.db).await, 1);
    assert_eq!(
        money(&s.db, "SALES").await + money(&s.db, "GST-OUTPUT").await,
        -7_500
    );
    let lines = kept_lines(&s.db, "S-000001").await;
    assert_eq!(lines[0].discount, 2_500);
    assert_eq!(lines[0].total, 7_500);
}

/// 20 % is not over the limit.
#[tokio::test]
async fn sal_009_at_the_limit_is_not_held() {
    let s = shop().await;
    let result = sold(
        &s,
        "ana",
        at_bugis(vec![discounted("20.00")], vec![pay("cash", "80.00")]),
        "s1",
    )
    .await;
    assert_eq!(number_of(&result), "S-000001");
}

/// The rule names staff: the owner's 25 % is posted.
#[tokio::test]
async fn sal_009_the_owner_is_not_held() {
    let s = shop().await;
    let result = sold(
        &s,
        "owner",
        at_bugis(vec![discounted("25.00")], vec![pay("cash", "75.00")]),
        "s1",
    )
    .await;
    assert_eq!(number_of(&result), "S-000001");
}

/// An order discount of 25 % is held too.
#[tokio::test]
async fn sal_009_an_order_discount_over_the_limit() {
    let s = shop().await;
    let mut inputs = at_bugis(
        vec![
            line("SHOE-43", "1", "50.00", "SR"),
            line("SHOE-44", "1", "50.00", "SR"),
        ],
        vec![pay("cash", "75.00")],
    );
    inputs["order_discount"] = json!("25.00");
    held(&sell(&s, "ana", inputs.clone(), "s1").await);
    assert_eq!(sales_count(&s.db).await, 0);
    // at 20 %: posted
    inputs["order_discount"] = json!("20.00");
    inputs["payments"] = json!([pay("cash", "80.00")]);
    sold(&s, "ana", inputs, "s2").await;
}

// ---------------------------------------------------------------- SAL-010: the order discount

/// SAL-010: three lines of 10.00, 10.00 off the order: 333, 333, the last 334.
#[tokio::test]
async fn sal_010_an_order_discount_over_three_lines() {
    let s = shop().await;
    let mut inputs = at_bugis(
        vec![
            line("SHOE-43", "1", "10.00", "SR"),
            line("SHOE-44", "1", "10.00", "SR"),
            line("BAG-1", "1", "10.00", "SR"),
        ],
        vec![pay("card", "20.00")],
    );
    inputs["order_discount"] = json!("10.00");
    let result = sold(&s, "owner", inputs, "s1").await;
    let lines = kept_lines(&s.db, &number_of(&result)).await;
    assert_eq!(shares(&lines), vec![333, 333, 334]);
    assert_eq!(totals(&lines), vec![667, 667, 666]);
    // 667 × 9 ÷ 109 = 55.07 → 55; 666 × 9 ÷ 109 = 54.99 → 55
    assert_eq!(taxes(&lines), vec![55, 55, 55]);
    let d = doc(&s.db, "S-000001").await;
    assert_eq!((d.total, d.tax), (2_000, 165), "the lines add up");
    assert_eq!(money(&s.db, "GST-OUTPUT").await, -165);
    assert_eq!(money(&s.db, "CARD-CLEARING").await, 2_000);
}

/// The spread is by the lines' value: 10.00, 20.00 and 70.00 take 1.00, 2.00 and 7.00 of 10.00.
#[tokio::test]
async fn sal_010_the_spread_is_by_value() {
    let s = shop().await;
    let mut inputs = at_bugis(
        vec![
            line("SHOE-43", "1", "10.00", "SR"),
            line("SHOE-44", "1", "20.00", "SR"),
            line("BAG-1", "1", "70.00", "SR"),
        ],
        vec![pay("cash", "90.00")],
    );
    inputs["order_discount"] = json!("10.00");
    sold(&s, "owner", inputs, "s1").await;
    let lines = kept_lines(&s.db, "S-000001").await;
    assert_eq!(shares(&lines), vec![100, 200, 700]);
    assert_eq!(totals(&lines), vec![900, 1_800, 6_300]);
}

/// A sale of these line prices (one each, SR) with this order discount, paid in cash: its lines' shares.
async fn spread(s: &Shop, prices: &[&str], discount: &str, paid: &str, key: &str) -> Vec<Kept> {
    let skus = ["SHOE-43", "SHOE-44", "BAG-1"];
    let lines = prices
        .iter()
        .enumerate()
        .map(|(i, price)| line(skus[i % 3], "1", price, "SR"))
        .collect();
    let mut inputs = at_bugis(lines, vec![pay("cash", paid)]);
    inputs["order_discount"] = json!(discount);
    let result = sold(s, "owner", inputs, key).await;
    kept_lines(&s.db, &number_of(&result)).await
}

/// Nearly the whole order off: every line keeps its share between zero and its own value, and the shares add up to
/// the discount exactly. When the rounded shares before the last leave it below zero or above its value, the cents it
/// can't take go to, or come from, the lines before it, from the first (21.2.2, step 2).
#[tokio::test]
async fn sal_010_nearly_the_whole_order() {
    let s = shop().await;
    // the whole order but a cent: 999.9 → 1000, 1999.8 → 2000, the last 9999 − 3000 = 6999
    let lines = spread(&s, &["10.00", "20.00", "70.00"], "99.99", "0.01", "s1").await;
    assert_eq!(shares(&lines), vec![1_000, 2_000, 6_999]);
    assert_eq!(totals(&lines), vec![0, 0, 1]);
    // the last would go below zero: 2, 2, 2, 2 rounded up (7 × 2 ÷ 9 = 1.56) leave −1; it takes 0 and the first gives
    // back the cent
    let lines = spread(
        &s,
        &["0.02", "0.02", "0.02", "0.02", "0.01"],
        "0.07",
        "0.02",
        "s2",
    )
    .await;
    assert_eq!(shares(&lines), vec![1, 2, 2, 2, 0]);
    // the last would go above its value: 2, 2, 2 rounded down (8 × 3 ÷ 10 = 2.4) leave 2 for a line of 1; it takes 1
    // and the first takes the cent over
    let lines = spread(&s, &["0.03", "0.03", "0.03", "0.01"], "0.08", "0.02", "s3").await;
    assert_eq!(shares(&lines), vec![3, 2, 2, 1]);
    assert_eq!(totals(&lines), vec![0, 1, 1, 0]);
}

/// SAL-011: part cash, part card: two payment lines under one document.
#[tokio::test]
async fn sal_011_part_cash_part_card() {
    let s = shop().await;
    let result = sold(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "1", "100.00", "SR")],
            vec![pay("cash", "40.00"), pay("card", "60.00")],
        ),
        "s1",
    )
    .await;
    let number = number_of(&result);
    assert_eq!(doc(&s.db, &number).await.entries, 2);
    let lines = money_lines(&s.db, &number).await;
    assert!(lines.contains(&("CASH".into(), 4_000)), "{lines:?}");
    assert!(
        lines.contains(&("CARD-CLEARING".into(), 6_000)),
        "{lines:?}"
    );
    assert_eq!(money(&s.db, "CASH").await, 4_000);
    assert_eq!(money(&s.db, "CARD-CLEARING").await, 6_000);
}

// ---------------------------------------------------------------- tax and rounding

fn pens() -> Vec<Value> {
    vec![
        line("SHOE-43", "1", "1.28", "SR"),
        line("SHOE-44", "1", "1.28", "SR"),
        line("BAG-1", "1", "1.28", "SR"),
    ]
}

/// Per line: 128 × 9 ÷ 109 = 10.57 → 11 on each.
#[tokio::test]
async fn tax_per_line_inclusive_by_line() {
    let s = shop().await;
    sold(
        &s,
        "owner",
        at_bugis(pens(), vec![pay("cash", "3.84")]),
        "s1",
    )
    .await;
    let lines = kept_lines(&s.db, "S-000001").await;
    assert_eq!(taxes(&lines), vec![11, 11, 11]);
    assert_eq!(money(&s.db, "GST-OUTPUT").await, -33);
}

/// Per document: 384 × 9 ÷ 109 = 31.71 → 32, spread back by total: 11, 11, the last 10.
#[tokio::test]
async fn tax_per_document_inclusive() {
    let s = shop_rounded(Some("document")).await;
    sold(
        &s,
        "owner",
        at_bugis(pens(), vec![pay("cash", "3.84")]),
        "s1",
    )
    .await;
    let lines = kept_lines(&s.db, "S-000001").await;
    assert_eq!(taxes(&lines), vec![11, 11, 10]);
    assert_eq!(doc(&s.db, "S-000001").await.tax, 32);
    assert_eq!(money(&s.db, "GST-OUTPUT").await, -32);
}

/// Per document, by code: the SR lines' tax from their own sum (256 × 9 ÷ 109 = 21.14 → 21: 10.5 → 11, the last 10);
/// the zero-rated line none.
#[tokio::test]
async fn tax_by_document_groups_by_code() {
    let s = shop_rounded(Some("document")).await;
    sold(
        &s,
        "owner",
        at_bugis(
            vec![
                line("SHOE-43", "1", "1.28", "SR"),
                line("BAG-1", "1", "5.00", "ZR"),
                line("SHOE-44", "1", "1.28", "SR"),
            ],
            vec![pay("cash", "7.56")],
        ),
        "s1",
    )
    .await;
    let lines = kept_lines(&s.db, "S-000001").await;
    assert_eq!(taxes(&lines), vec![11, 0, 10]);
    assert_eq!(money(&s.db, "GST-OUTPUT").await, -21);
}

/// Zero-rated: rate 0, tax 0. Exempt: no rate, tax 0. Neither writes a tax line.
#[tokio::test]
async fn zero_rated_and_exempt() {
    let s = shop().await;
    sold(
        &s,
        "owner",
        at_bugis(
            vec![
                line("SHOE-43", "1", "50.00", "ZR"),
                line("SHOE-44", "1", "30.00", "ES"),
            ],
            vec![pay("cash", "80.00")],
        ),
        "s1",
    )
    .await;
    let lines = kept_lines(&s.db, "S-000001").await;
    assert_eq!(taxes(&lines), vec![0, 0]);
    assert_eq!(lines[0].rate.as_deref(), Some("0"));
    assert_eq!(lines[1].rate, None);
    assert_eq!(money(&s.db, "SALES").await, -8_000);
    let money_lines = money_lines(&s.db, "S-000001").await;
    assert!(
        money_lines
            .iter()
            .all(|(account, _)| account != "GST-OUTPUT"),
        "{money_lines:?}"
    );
}

/// The rate on the sale's own day: rows of 8 % from yesterday, 9 % from today, 10 % from tomorrow. A sale now takes
/// 9 %; the orders import's sale of yesterday (`kernel.record_sale` with its `effective_at`) takes 8 %.
#[tokio::test]
async fn the_rate_on_the_sale_s_date() {
    let s = shop().await;
    let (yesterday, today, tomorrow): (String, String, String) = sqlx::query_as(
        "select (d - 1)::text, d::text, (d + 1)::text from (select (now() at time zone 'Asia/Singapore')::date d) x",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    for (day, rate) in [(&yesterday, "8"), (&today, "9"), (&tomorrow, "10")] {
        ok(
            &s.g,
            "owner",
            "raterow.set",
            json!({"table": "gst", "keys": {"band": "standard"}, "values": {"rate": rate}, "valid_from": day}),
            &format!("rate-{rate}"),
        )
        .await;
    }
    sold(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "1", "109.00", "SR")],
            vec![pay("cash", "109.00")],
        ),
        "s1",
    )
    .await;
    let lines = kept_lines(&s.db, "S-000001").await;
    assert_eq!(lines[0].rate.as_deref(), Some("9"));
    assert_eq!(lines[0].tax, 900);
    // the import's sale of yesterday: 10900 × 8 ÷ 108 = 807.4 → 807
    let business = business_id(&s.db).await;
    let mut tx = command_tx(&s.db.owner, &business).await;
    sqlx::query("select kernel.record_sale($1)")
        .bind(json!({"location": "LOC-BUGIS", "effective_at": format!("{yesterday}T15:00:00+08:00"),
                     "lines": [line("SHOE-44", "1", "109.00", "SR")], "payments": [pay("cash", "109.00")]}))
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("select kernel.append_event($1)")
        .bind(
            json!({"command": "sale.test", "inputs": {}, "result": {}, "actor": "owner",
                     "idempotency_key": "import-1", "correlation_id": "import-1"}),
        )
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let lines = kept_lines(&s.db, "S-000002").await;
    assert_eq!(lines[0].rate.as_deref(), Some("8"));
    assert_eq!(lines[0].tax, 807);
}

/// No rounding set: a taxed line is refused, naming the setting; a sale with no taxed line is taken.
#[tokio::test]
async fn tax_rounding_unset_refuses() {
    let s = shop_rounded(None).await;
    let reply = sell(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "1", "60.00", "SR")],
            vec![pay("cash", "60.00")],
        ),
        "s1",
    )
    .await;
    let e = refused(&reply, "tax.rounding-unset");
    assert!(e.message.contains("tax.rounding"), "{}", e.message);
    assert_eq!(sales_count(&s.db).await, 0);
    sold(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "1", "60.00", "ES")],
            vec![pay("cash", "60.00")],
        ),
        "s2",
    )
    .await;
}

// ---------------------------------------------------------------- payments

/// The payments must equal the total: short or over, refused, naming the total, the payments and the difference.
#[tokio::test]
async fn payments_short_or_over() {
    let s = shop().await;
    let lines = vec![line("SHOE-43", "2", "60.00", "SR")];
    let short = sell(
        &s,
        "owner",
        at_bugis(lines.clone(), vec![pay("cash", "100.00")]),
        "s1",
    )
    .await;
    let e = refused(&short, "sale.payments");
    for words in ["120.00", "100.00", "20.00"] {
        assert!(e.message.contains(words), "{words}: {}", e.message);
    }
    let over = sell(
        &s,
        "owner",
        at_bugis(lines, vec![pay("cash", "150.00")]),
        "s2",
    )
    .await;
    let e = refused(&over, "sale.payments");
    for words in ["120.00", "150.00", "30.00"] {
        assert!(e.message.contains(words), "{words}: {}", e.message);
    }
    assert_eq!(sales_count(&s.db).await, 0, "nothing written");
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 10);
}

/// Two payments of one method: one line on its account.
#[tokio::test]
async fn two_payments_of_one_method() {
    let s = shop().await;
    sold(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "2", "60.00", "SR")],
            vec![pay("cash", "60.00"), pay("cash", "60.00")],
        ),
        "s1",
    )
    .await;
    let lines = money_lines(&s.db, "S-000001").await;
    let cash: Vec<_> = lines.iter().filter(|(a, _)| a == "CASH").collect();
    assert_eq!(cash, vec![&("CASH".to_string(), 12_000)], "{lines:?}");
}

/// A method the business has no setting for: invalid, naming it and the methods the business has.
#[tokio::test]
async fn an_unknown_method() {
    let s = shop().await;
    let words = invalid(
        &sell(
            &s,
            "owner",
            at_bugis(
                vec![line("SHOE-43", "1", "60.00", "SR")],
                vec![pay("cheque", "60.00")],
            ),
            "s1",
        )
        .await,
    );
    for named in ["cheque", "cash", "card", "paynow"] {
        assert!(words.contains(named), "{named}: {words}");
    }
    assert_eq!(money(&s.db, "CASH").await, 0, "no fall back to cash");
}

/// A method whose setting has no account (bank: the pack's, never set): invalid, naming the setting.
#[tokio::test]
async fn a_method_with_no_account() {
    let s = shop().await;
    let words = invalid(
        &sell(
            &s,
            "owner",
            at_bugis(
                vec![line("SHOE-43", "1", "60.00", "SR")],
                vec![pay("bank", "60.00")],
            ),
            "s1",
        )
        .await,
    );
    assert!(words.contains("sales.method.bank"), "{words}");
}

/// The country's own method, from the country pack's setting: PayNow.
#[tokio::test]
async fn paid_by_the_country_s_method() {
    let s = shop().await;
    sold(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "1", "60.00", "SR")],
            vec![pay("paynow", "60.00")],
        ),
        "s1",
    )
    .await;
    assert_eq!(money(&s.db, "PAYNOW-CLEARING").await, 6_000);
}

/// A sale is paid at once: no payment, or no tax code, is invalid input.
#[tokio::test]
async fn no_payment_or_no_tax_code() {
    let s = shop().await;
    invalid(
        &sell(
            &s,
            "owner",
            at_bugis(vec![line("SHOE-43", "1", "60.00", "SR")], vec![]),
            "s1",
        )
        .await,
    );
    let e = refused(
        &sell(
            &s,
            "owner",
            at_bugis(
                vec![json!({"sku": "SHOE-43", "quantity": "1", "unit_price": "60.00"})],
                vec![pay("cash", "60.00")],
            ),
            "s2",
        )
        .await,
        "sale.tax-code",
    );
    assert!(e.message.contains("line 1 names no tax code"), "{e:?}");
}

// ---------------------------------------------------------------- tax codes, lines and items

/// A code the business doesn't have: `sale.tax-code`, naming it and the business's codes.
#[tokio::test]
async fn an_unknown_tax_code() {
    let s = shop().await;
    let reply = sell(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "1", "60.00", "XX")],
            vec![pay("cash", "60.00")],
        ),
        "s1",
    )
    .await;
    let e = refused(&reply, "sale.tax-code");
    for named in ["XX", "SR", "ZR", "ES"] {
        assert!(e.message.contains(named), "{named}: {}", e.message);
    }
}

/// A code for purchases only: `sale.tax-code-side`.
#[tokio::test]
async fn a_purchase_code_on_a_sale() {
    let s = shop().await;
    let reply = sell(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "1", "60.00", "TX")],
            vec![pay("cash", "60.00")],
        ),
        "s1",
    )
    .await;
    let e = refused(&reply, "sale.tax-code-side");
    assert!(e.message.contains("TX"), "{}", e.message);
}

/// Lines a sale can't take: each invalid, naming what is wrong; nothing written.
#[tokio::test]
async fn lines_a_sale_cannot_take() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "item.add",
        json!({"code": "OLD", "name": "Old", "kind": "good",
        "variants": [{"sku": "OLD-1"}]}),
        "i-old",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "variant.close",
        json!({"sku": "OLD-1"}),
        "close-old",
    )
    .await;
    let cases: Vec<(Value, &str, &str)> = vec![
        (line("NO-SUCH", "1", "60.00", "SR"), "60.00", "NO-SUCH"),
        (line("OLD-1", "1", "60.00", "SR"), "60.00", "OLD-1"),
        (line("SHOE-43", "0", "60.00", "SR"), "0.00", "quantity"),
        (line("SHOE-43", "-1", "60.00", "SR"), "-60.00", "quantity"),
        (line("SHOE-43", "1", "-1.00", "SR"), "-1.00", "price"),
        (line("SHOE-43", "1", "1.005", "SR"), "1.01", "unit_price"),
        (
            json!({"sku": "SHOE-43", "quantity": "1", "unit_price": "50.00", "tax_code": "SR", "discount": "60.00"}),
            "-10.00",
            "line 1",
        ),
    ];
    for (n, (asked, paid, named)) in cases.into_iter().enumerate() {
        let words = invalid(
            &sell(
                &s,
                "owner",
                at_bugis(vec![asked.clone()], vec![pay("cash", paid)]),
                &format!("bad-{n}"),
            )
            .await,
        );
        assert!(words.contains(named), "{asked}: {named}: {words}");
    }
    assert_eq!(sales_count(&s.db).await, 0);
}

/// An order discount above the order: invalid.
#[tokio::test]
async fn an_order_discount_bigger_than_the_order() {
    let s = shop().await;
    let mut inputs = at_bugis(
        vec![line("SHOE-43", "1", "50.00", "SR")],
        vec![pay("cash", "0.01")],
    );
    inputs["order_discount"] = json!("50.01");
    let words = invalid(&sell(&s, "owner", inputs, "s1").await);
    assert!(words.contains("order_discount"), "{words}");
}

/// A SKU on two lines: two lines kept as given.
#[tokio::test]
async fn a_line_given_twice() {
    let s = shop().await;
    sold(
        &s,
        "owner",
        at_bugis(
            vec![
                line("SHOE-43", "1", "60.00", "SR"),
                line("SHOE-43", "2", "55.00", "SR"),
            ],
            vec![pay("cash", "170.00")],
        ),
        "s1",
    )
    .await;
    let lines = kept_lines(&s.db, "S-000001").await;
    assert_eq!(totals(&lines), vec![6_000, 11_000]);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 7);
    assert_eq!(money(&s.db, "COGS").await, 6_000);
}

/// A sale of 0.00 is refused (a give-away is a stock adjustment).
#[tokio::test]
async fn a_zero_sale_is_refused() {
    let s = shop().await;
    let reply = sell(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "1", "0.00", "SR")],
            vec![pay("cash", "0.00")],
        ),
        "s1",
    )
    .await;
    refused(&reply, "sale.zero");
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 10);
}

/// A line at 0.00 inside a paid sale: its stock leaves, its cost goes to cost of goods, nothing of it to sales.
#[tokio::test]
async fn a_free_line_in_a_paid_sale() {
    let s = shop().await;
    sold(
        &s,
        "owner",
        at_bugis(
            vec![
                line("SHOE-43", "1", "60.00", "SR"),
                line("BAG-1", "1", "0.00", "SR"),
            ],
            vec![pay("cash", "60.00")],
        ),
        "s1",
    )
    .await;
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "BAG-1").await, 9);
    assert_eq!(money(&s.db, "COGS").await, 4_000, "both lines' cost");
    assert_eq!(money(&s.db, "SALES").await, -(6_000 - 495));
    let lines = kept_lines(&s.db, "S-000001").await;
    assert_eq!(totals(&lines), vec![6_000, 0]);
    assert_eq!(taxes(&lines), vec![495, 0]);
}

// ---------------------------------------------------------------- stock

/// Back-orders off (the default): no more than is on hand leaves.
#[tokio::test]
async fn back_orders_off_refuses_beyond_on_hand() {
    let s = shop().await;
    let reply = sell(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "11", "10.00", "SR")],
            vec![pay("cash", "110.00")],
        ),
        "s1",
    )
    .await;
    let e = refused(&reply, "account.no-negative");
    for named in ["LOC-BUGIS", "SHOE-43"] {
        assert!(e.message.contains(named), "{named}: {}", e.message);
    }
    assert_eq!(sales_count(&s.db).await, 0);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 10);
}

/// Back-orders on: a location sells below zero; with nothing on hand in the business, at the last receipt's cost
/// (STK-014's sale half).
#[tokio::test]
async fn back_orders_on_sells_below_zero() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "location.set",
        json!({"location": "LOC-ORCHARD", "back_orders": true}),
        "bo",
    )
    .await;
    receive(&s, "SHOE-43", 10, "26.00", "r2").await;
    // all twenty sold at Bugis: nothing left in the business
    sold(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "20", "50.00", "SR")],
            vec![pay("cash", "1000.00")],
        ),
        "s1",
    )
    .await;
    let result = sold(
        &s,
        "owner",
        json!({"location": "LOC-ORCHARD", "lines": [line("SHOE-43", "2", "50.00", "SR")],
               "payments": [pay("cash", "100.00")]}),
        "s2",
    )
    .await;
    assert_eq!(on_hand(&s.db, "LOC-ORCHARD", "SHOE-43").await, -2);
    assert_eq!(result["lines"][0]["cost_minor"], 5_200, "{result}");
    assert_eq!(doc(&s.db, &number_of(&result)).await.unit, "SHOP-ORCHARD");
}

/// STK-001: 10 at 20.00 and 10 at 26.00, 4 sold: the average of the moment, 23.00: 92.00.
#[tokio::test]
async fn sold_at_the_average_of_the_moment() {
    let s = shop().await;
    receive(&s, "SHOE-43", 10, "26.00", "r2").await;
    let result = sold(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "4", "50.00", "SR")],
            vec![pay("cash", "200.00")],
        ),
        "s1",
    )
    .await;
    assert_eq!(result["lines"][0]["cost_minor"], 9_200, "{result}");
    assert_eq!(money(&s.db, "COGS").await, 9_200);
}

/// The location must be a location.
#[tokio::test]
async fn the_location_must_be_one() {
    let s = shop().await;
    let reply = sell(
        &s,
        "owner",
        json!({"location": "BND-CUSTOMERS", "lines": [line("SHOE-43", "1", "60.00", "SR")],
               "payments": [pay("cash", "60.00")]}),
        "s1",
    )
    .await;
    refused(&reply, "stock.not-a-location");
}

/// Staff sell at their own shop: the sale lands in the location's unit.
#[tokio::test]
async fn staff_sell_in_their_shop_only() {
    let s = shop().await;
    // stock at Orchard too, so only the reach refuses
    ok(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-BUGIS", "to": "LOC-ORCHARD", "lines": [{"sku": "SHOE-43", "quantity": "2"}]}),
        "m1",
    )
    .await;
    forbidden(
        &sell(
            &s,
            "ana",
            json!({"location": "LOC-ORCHARD", "lines": [line("SHOE-43", "1", "60.00", "SR")],
                   "payments": [pay("cash", "60.00")]}),
            "s1",
        )
        .await,
    );
    let result = sold(
        &s,
        "ana",
        at_bugis(
            vec![line("SHOE-43", "1", "60.00", "SR")],
            vec![pay("cash", "60.00")],
        ),
        "s2",
    )
    .await;
    assert_eq!(doc(&s.db, &number_of(&result)).await.unit, "SHOP-BUGIS");
}

// ---------------------------------------------------------------- the customer and the document

fn one_sale() -> Value {
    at_bugis(
        vec![line("SHOE-43", "1", "60.00", "SR")],
        vec![pay("cash", "60.00")],
    )
}

/// A walk-in sale has no party; a customer's sale names the customer.
#[tokio::test]
async fn a_walk_in_sale_has_no_party() {
    let s = shop().await;
    sold(&s, "owner", one_sale(), "s1").await;
    assert_eq!(doc(&s.db, "S-000001").await.party, None);
    let mut inputs = one_sale();
    inputs["party"] = json!("P-AMY");
    sold(&s, "owner", inputs, "s2").await;
    assert_eq!(doc(&s.db, "S-000002").await.party.as_deref(), Some("P-AMY"));
}

/// A merged customer's sale names the survivor (19.6 item 2).
#[tokio::test]
async fn a_merged_customer_is_the_survivor() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "party.merge",
        json!({"survivor": "P-AMY", "duplicate": "P-AMY-2"}),
        "merge",
    )
    .await;
    let mut inputs = one_sale();
    inputs["party"] = json!("P-AMY-2");
    let result = sold(&s, "owner", inputs, "s1").await;
    assert_eq!(doc(&s.db, "S-000001").await.party.as_deref(), Some("P-AMY"));
    assert_eq!(result["party"], "P-AMY", "{result}");
}

/// A party that doesn't exist: invalid, naming it.
#[tokio::test]
async fn an_unknown_customer() {
    let s = shop().await;
    let mut inputs = one_sale();
    inputs["party"] = json!("P-NOBODY");
    let words = invalid(&sell(&s, "owner", inputs, "s1").await);
    assert!(words.contains("P-NOBODY"), "{words}");
}

/// The document starts in its numbering's first status.
#[tokio::test]
async fn the_first_status_from_the_numbering() {
    let s = shop().await;
    sqlx::query("update kernel.numbering set first_status = 'draft' where doc_type = 'sale'")
        .execute(&s.db.owner)
        .await
        .unwrap();
    let result = sold(&s, "owner", one_sale(), "s1").await;
    assert_eq!(doc(&s.db, "S-000001").await.status, "draft");
    assert_eq!(result["status"], "draft", "{result}");
}

/// An outside order is recorded once.
#[tokio::test]
async fn the_same_order_twice() {
    let s = shop().await;
    let mut inputs = one_sale();
    inputs["source"] = json!("shop-export");
    inputs["outside_ref"] = json!("#1042");
    sold(&s, "owner", inputs.clone(), "s1").await;
    let e = refused(
        &sell(&s, "owner", inputs, "s2").await,
        "document.outside-ref-taken",
    );
    assert!(e.message.contains("#1042"), "{}", e.message);
    assert_eq!(sales_count(&s.db).await, 1);
}

/// One key twice: the second is the first's answer again.
#[tokio::test]
async fn the_same_key_twice() {
    let s = shop().await;
    let first = sold(&s, "owner", one_sale(), "s1").await;
    let again = sold(&s, "owner", one_sale(), "s1").await;
    assert_eq!(first["document"], again["document"]);
    assert_eq!(sales_count(&s.db).await, 1);
}

/// A refused sale takes no number.
#[tokio::test]
async fn numbers_without_gaps() {
    let s = shop().await;
    sold(&s, "owner", one_sale(), "s1").await;
    let mut short = one_sale();
    short["payments"] = json!([pay("cash", "1.00")]);
    refused(&sell(&s, "owner", short, "s2").await, "sale.payments");
    let third = sold(&s, "owner", one_sale(), "s3").await;
    assert_eq!(number_of(&third), "S-000002");
}

/// A fault in the money entry, after the document, its lines and the quantity entry are written: nothing of the sale
/// stays, and the counter is where it was. The fault: the output tax account in another currency, so the money entry
/// does not balance.
#[tokio::test]
async fn the_sale_is_one_event() {
    let s = shop().await;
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
    let reply = sell(&s, "owner", one_sale(), "s1").await;
    // the money entry's own refusal, not a later check's: nothing of the sale outlived it
    assert_eq!(
        error(&reply).rule.map(|r| r.id).as_deref(),
        Some("entry.balances"),
        "{reply:?}"
    );
    assert_eq!(events(&s.db).await, before, "no event");
    assert_eq!(sales_count(&s.db).await, 0);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 10);
    ok(
        &s.g,
        "owner",
        "setting.set",
        json!({"code": "tax.output_account", "value": "GST-OUTPUT"}),
        "set-back",
    )
    .await;
    let result = sold(&s, "owner", one_sale(), "s2").await;
    assert_eq!(number_of(&result), "S-000001", "the counter unmoved");
}

/// A kernel refusal's words and its rule (the error's detail), as one text.
fn said_by_kernel(error: &sqlx::Error) -> String {
    let e = error
        .as_database_error()
        .unwrap_or_else(|| panic!("{error}"))
        .downcast_ref::<sqlx::postgres::PgDatabaseError>();
    format!("{} {}", e.message(), e.detail().unwrap_or_default())
}

/// The kernel's own check (step 6): the lines' totals equal the payments, and their tax the tax line, or
/// `sale.lines-agree`, naming both sums.
#[tokio::test]
async fn the_lines_must_agree() {
    let s = shop().await;
    let business = business_id(&s.db).await;
    let lines =
        json!([{"total_minor": 1000, "tax_minor": 83}, {"total_minor": 1000, "tax_minor": 83}]);
    let mut tx = command_tx(&s.db.owner, &business).await;
    sqlx::query("select kernel.sale_lines_agree($1, $2, $3)")
        .bind(&lines)
        .bind(2_000_i64)
        .bind(166_i64)
        .execute(&mut *tx)
        .await
        .unwrap();
    let error = sqlx::query("select kernel.sale_lines_agree($1, $2, $3)")
        .bind(&lines)
        .bind(2_000_i64)
        .bind(165_i64)
        .execute(&mut *tx)
        .await
        .unwrap_err();
    let error = said_by_kernel(&error);
    assert!(error.contains("sale.lines-agree"), "{error}");
    assert!(error.contains("166") && error.contains("165"), "{error}");
    tx.rollback().await.unwrap();
    let mut tx = command_tx(&s.db.owner, &business).await;
    let error = sqlx::query("select kernel.sale_lines_agree($1, $2, $3)")
        .bind(&lines)
        .bind(1_999_i64)
        .bind(166_i64)
        .execute(&mut *tx)
        .await
        .unwrap_err();
    let error = said_by_kernel(&error);
    assert!(error.contains("sale.lines-agree"), "{error}");
    assert!(error.contains("2000") && error.contains("1999"), "{error}");
}

/// The service can't call the kernel's function: only the sales module's does.
#[tokio::test]
async fn ledger_app_cannot_call_record_sale() {
    let s = shop().await;
    let error = sqlx::query("select kernel.record_sale('{}'::jsonb)")
        .execute(&s.db.app)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("permission denied"), "{error}");
}

// ---------------------------------------------------------------- concurrency

/// The last pair at two tills at once, 200 times: one sale passes, the other is refused; never a deadlock.
#[tokio::test]
async fn two_sales_of_the_last_pair() {
    let s = shop().await;
    // nine of the ten sold first: one left
    sold(
        &s,
        "owner",
        at_bugis(
            vec![line("SHOE-43", "9", "10.00", "SR")],
            vec![pay("cash", "90.00")],
        ),
        "s0",
    )
    .await;
    let (one, two) = (own_gate(&s.db).await, own_gate(&s.db).await);
    let last = || {
        at_bugis(
            vec![line("SHOE-43", "1", "10.00", "SR")],
            vec![pay("cash", "10.00")],
        )
    };
    for round in 0..200 {
        let (key_a, key_b) = (format!("a-{round}"), format!("b-{round}"));
        let (a, b) = tokio::join!(
            run(&one, "owner", "sale.record", last(), &key_a),
            run(&two, "owner", "sale.record", last(), &key_b),
        );
        let passed = [&a, &b].iter().filter(|r| r.is_ok()).count();
        assert_eq!(passed, 1, "round {round}: {a:?} {b:?}");
        let other = if a.is_ok() { &b } else { &a };
        refused(other, "account.no-negative");
        receive(&s, "SHOE-43", 1, "20.00", &format!("r-{round}")).await;
    }
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 1);
}

/// A sale and a receipt of the same two variants, named in opposite orders, 200 times at once: no deadlock, and the
/// valuation as the book says.
#[tokio::test]
async fn a_sale_and_a_receipt_in_opposite_orders() {
    let s = shop().await;
    let (one, two) = (own_gate(&s.db).await, own_gate(&s.db).await);
    for round in 0..200 {
        let (key_s, key_r) = (format!("s-{round}"), format!("r-{round}"));
        let (a, b) = tokio::join!(
            run(
                &one,
                "owner",
                "sale.record",
                at_bugis(
                    vec![
                        line("SHOE-43", "1", "50.00", "SR"),
                        line("SHOE-44", "1", "50.00", "SR")
                    ],
                    vec![pay("cash", "100.00")],
                ),
                &key_s,
            ),
            run(
                &two,
                "owner",
                "stock.receive",
                json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
                       "lines": [{"sku": "SHOE-44", "quantity": "1", "unit_cost": "20.00"},
                                 {"sku": "SHOE-43", "quantity": "1", "unit_cost": "20.00"}]}),
                &key_r,
            ),
        );
        assert!(a.is_ok() && b.is_ok(), "round {round}: {a:?} {b:?}");
    }
    for sku in ["SHOE-43", "SHOE-44"] {
        assert_eq!(on_hand(&s.db, "LOC-BUGIS", sku).await, 10);
        let amount: i64 = sqlx::query_scalar(
            "select x.amount_minor from kernel.valuation x join kernel.item_variant v \
               on v.business_id = x.business_id and v.id = x.variant_id where v.sku = $1",
        )
        .bind(sku)
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
        assert_eq!(amount, 20_000, "{sku}: ten at 20.00");
    }
}

/// Yesterday's sale entered today with a quarter off: two rules of the pack hold it, and a manager approves it once
/// (M8). Before, the second rule stopped the approval and the request closed as refused: it could not be recorded.
#[tokio::test]
async fn yesterday_s_sale_with_a_large_discount_is_approved_once() {
    let s = shop().await;
    let yesterday: String = sqlx::query_scalar(
        "select ((now() at time zone 'Asia/Singapore')::date - 1)::text || 'T10:00:00+08:00'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    let mut inputs = at_bugis(vec![discounted("25.00")], vec![pay("cash", "75.00")]);
    inputs["effective_at"] = json!(yesterday);
    let reply = sell(&s, "ana", inputs, "s1").await;
    let number = held(&reply);
    let done = approve_as(&s.g, "max", &number, "ok1").await;
    assert!(done.is_ok(), "one approval is enough: {done:?}");
    assert_eq!(sales_count(&s.db).await, 1);
    let rules = json!(reply.error_body().unwrap().facts["rules"]).to_string();
    assert!(
        rules.contains("sale-discount-limit") && rules.contains("sale-back-dated"),
        "{rules}"
    );
}
