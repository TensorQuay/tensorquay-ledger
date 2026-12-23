//! Invoices, payments and quotes through the gate (milestone M8, task 5b; design `m8-shop-track.md`, section 22.3):
//! the stock and sales modules wired, the reference country packs and the stock and sales packs installed, as task
//! 5a's tests (`sales.rs`). Cases SAL-007, SAL-013 (the void half), SGP-003 (prices before tax). Written before the
//! code.
//!
//! The commands: `invoice.issue` (`party`, `location`, `lines`, `order_discount`, `prices_include_tax`, `due_on`),
//! `payment.record` (`invoice`, `method`, `amount`), `payment.reverse` (`payment`), `invoice.void` (`invoice`),
//! `quote.create` (`lines`, `order_discount`, `prices_include_tax`, `party`, `valid_until`, `location`) and
//! `quote.accept` (`quote`, `as`, `location`, `payments`, `party`, `due_on`). The rule words: `payment.over`,
//! `payment.invoice-not-open`, `invoice.void-paid`, `invoice.party-redacted`, `quote.expired`, `quote.not-open`; the
//! kernel's `event.reverse-linked`, `event.reverse-by-command`, `event.reversed-once`; the sales pack's rules
//! `invoice-discount-limit` and `quote-discount-limit` (held, exit 3).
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
const SALES: &str = "domain/sales-1.1.toml";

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

/// Held for approval (exit 3).
fn held(reply: &Reply) {
    let e = error(reply);
    assert_eq!(e.code, ErrorCode::NeedsApproval, "{reply:?}");
    assert_eq!(reply.exit_code(), 3);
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

/// Task 5a's shop (Bugis Shoes: two shops, ten of each shoe at 20.00 at LOC-BUGIS, P-AMY and P-AMY-2, `ana` staff and
/// `max` manager at SHOP-BUGIS), with the receivable and bank transfers set, tax rounded as `rounding` says.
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

async fn shop() -> Shop {
    shop_rounded("line").await
}

fn line(sku: &str, quantity: &str, price: &str, code: &str) -> Value {
    json!({"sku": sku, "quantity": quantity, "unit_price": price, "tax_code": code})
}

fn pay(method: &str, amount: &str) -> Value {
    json!({"method": method, "amount": amount})
}

/// An invoice to P-AMY at LOC-BUGIS of these lines (prices with tax, unless said).
fn to_amy(lines: Vec<Value>) -> Value {
    json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": lines})
}

/// SAL-007's invoice: one SHOE-43 at 500.00 `SR`, tax included.
fn sal_007() -> Value {
    to_amy(vec![line("SHOE-43", "1", "500.00", "SR")])
}

async fn issue(s: &Shop, inputs: Value, key: &str) -> Reply {
    run(&s.g, "owner", "invoice.issue", inputs, key).await
}

async fn issued(s: &Shop, inputs: Value, key: &str) -> Value {
    ok(&s.g, "owner", "invoice.issue", inputs, key).await
}

fn paying(invoice: &str, method: &str, amount: &str) -> Value {
    json!({"invoice": invoice, "method": method, "amount": amount})
}

async fn pays(s: &Shop, invoice: &str, amount: &str, key: &str) -> Reply {
    run(
        &s.g,
        "owner",
        "payment.record",
        paying(invoice, "bank", amount),
        key,
    )
    .await
}

async fn paid(s: &Shop, invoice: &str, amount: &str, key: &str) -> Value {
    ok(
        &s.g,
        "owner",
        "payment.record",
        paying(invoice, "bank", amount),
        key,
    )
    .await
}

async fn unpay(s: &Shop, payment: &str, key: &str) -> Reply {
    run(
        &s.g,
        "owner",
        "payment.reverse",
        json!({"payment": payment}),
        key,
    )
    .await
}

async fn void(s: &Shop, invoice: &str, key: &str) -> Reply {
    run(
        &s.g,
        "owner",
        "invoice.void",
        json!({"invoice": invoice}),
        key,
    )
    .await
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

/// What a party owes: the receivable's balance under it (by its own id, merged or not).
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

/// A document's statuses, in order.
async fn history(db: &TestDb, number: &str) -> Vec<String> {
    sqlx::query_scalar(
        "select s.status from kernel.document_status s \
           join kernel.document d on d.business_id = s.business_id and d.id = s.document_id \
          where d.number = $1 order by s.seq",
    )
    .bind(number)
    .fetch_all(&db.owner)
    .await
    .unwrap()
}

/// A document's total, tax and party.
async fn doc(db: &TestDb, number: &str) -> (i64, i64, Option<String>) {
    let row = sqlx::query(
        "select d.total_minor, d.tax_minor, p.code from kernel.document d \
           left join kernel.party p on p.business_id = d.business_id and p.id = d.party_id where d.number = $1",
    )
    .bind(number)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    (row.get(0), row.get(1), row.get(2))
}

/// The links of a kind that lead to a document: the numbers they start from.
async fn links_to(db: &TestDb, number: &str, kind: &str) -> Vec<String> {
    sqlx::query_scalar(
        "select f.number from kernel.document_link l \
           join kernel.document f on f.business_id = l.business_id and f.id = l.from_document_id \
           join kernel.document t on t.business_id = l.business_id and t.id = l.to_document_id \
          where t.number = $1 and l.kind = $2 order by f.number",
    )
    .bind(number)
    .bind(kind)
    .fetch_all(&db.owner)
    .await
    .unwrap()
}

/// A document's lines: (tax, total).
async fn line_figures(db: &TestDb, number: &str) -> Vec<(i64, i64)> {
    sqlx::query(
        "select l.tax_minor, l.total_minor from kernel.document_line l \
           join kernel.document d on d.business_id = l.business_id and d.id = l.document_id \
          where d.number = $1 order by l.line_no",
    )
    .bind(number)
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.get(0), row.get(1)))
    .collect()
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

fn number_of(result: &Value) -> String {
    result["document"]
        .as_str()
        .unwrap_or_else(|| panic!("no document: {result}"))
        .to_string()
}

/// Today, yesterday and tomorrow in the business's zone.
async fn days(db: &TestDb) -> (String, String, String) {
    sqlx::query_as(
        "select (d - 1)::text, d::text, (d + 1)::text from (select (now() at time zone 'Asia/Singapore')::date d) x",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

// ---------------------------------------------------------------- SAL-007: an invoice paid in two parts

/// SAL-007 (22.2.3's figures): issued, part paid, paid; two `P-` linked `payment_for`; three events.
#[tokio::test]
async fn sal_007_paid_in_two() {
    let s = shop().await;
    let before = events(&s.db).await;
    let result = issued(&s, sal_007(), "i1").await;
    assert_eq!(number_of(&result), "I-000001", "{result}");
    assert_eq!(result["status"], "issued", "{result}");
    assert_eq!(result["total_minor"], 50_000, "{result}");
    assert_eq!(result["tax_minor"], 4_128, "{result}");
    assert_eq!(result["owed_minor"], 50_000, "{result}");
    assert_eq!(owes(&s.db, "P-AMY").await, 50_000);
    assert_eq!(money(&s.db, "SALES").await, -45_872);
    assert_eq!(money(&s.db, "GST-OUTPUT").await, -4_128);
    assert_eq!(money(&s.db, "COGS").await, 2_000);
    assert_eq!(money(&s.db, "INVENTORY").await, 60_000 - 2_000);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 9);
    assert_eq!(
        doc(&s.db, "I-000001").await,
        (50_000, 4_128, Some("P-AMY".into()))
    );

    let first = paid(&s, "I-000001", "200.00", "p1").await;
    assert_eq!(number_of(&first), "P-000001", "{first}");
    assert_eq!(first["owed_minor"], 30_000, "{first}");
    assert_eq!(first["invoice_status"], "part_paid", "{first}");
    assert_eq!(status(&s.db, "I-000001").await, "part_paid");
    assert_eq!(money(&s.db, "BANK").await, 20_000);
    assert_eq!(owes(&s.db, "P-AMY").await, 30_000);
    assert_eq!(
        money_lines(&s.db, "P-000001").await,
        vec![
            ("BANK".to_string(), None, 20_000),
            ("RECEIVABLE".to_string(), Some("P-AMY".to_string()), -20_000)
        ]
    );

    let second = paid(&s, "I-000001", "300.00", "p2").await;
    assert_eq!(number_of(&second), "P-000002", "{second}");
    assert_eq!(second["owed_minor"], 0, "{second}");
    assert_eq!(second["invoice_status"], "paid", "{second}");
    assert_eq!(owes(&s.db, "P-AMY").await, 0);
    assert_eq!(money(&s.db, "BANK").await, 50_000);
    assert_eq!(
        history(&s.db, "I-000001").await,
        vec!["issued", "part_paid", "paid"]
    );
    assert_eq!(
        links_to(&s.db, "I-000001", "payment_for").await,
        vec!["P-000001", "P-000002"]
    );
    assert_eq!(status(&s.db, "P-000001").await, "posted");
    assert_eq!(events(&s.db).await, before + 3, "three events");
}

/// Paid in one: `issued` to `paid`, no `part_paid` between.
#[tokio::test]
async fn sal_007_paid_at_once_skips_part_paid() {
    let s = shop().await;
    issued(&s, sal_007(), "i1").await;
    let done = paid(&s, "I-000001", "500.00", "p1").await;
    assert_eq!(done["invoice_status"], "paid", "{done}");
    assert_eq!(history(&s.db, "I-000001").await, vec!["issued", "paid"]);
}

// ---------------------------------------------------------------- SAL-013 (the void half) and the void

/// SAL-013: a paid invoice is not voided (refund it instead): exit 2, naming what was paid; nothing written.
#[tokio::test]
async fn sal_013_a_paid_invoice_is_not_voided() {
    let s = shop().await;
    issued(&s, sal_007(), "i1").await;
    paid(&s, "I-000001", "200.00", "p1").await;
    let before = events(&s.db).await;
    let e = refused(&void(&s, "I-000001", "v1").await, "invoice.void-paid");
    assert_eq!(e.facts["paid_minor"], 20_000, "{e:?}");
    assert!(e.message.contains("200.00"), "{}", e.message);
    assert!(e.message.contains("refund"), "{}", e.message);
    assert_eq!(events(&s.db).await, before, "nothing written");
    assert_eq!(status(&s.db, "I-000001").await, "part_paid");
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 9);
}

/// A void is the exact opposite of the invoice: every money line negated, the stock back at the cost written;
/// `voided`; owed 0.
#[tokio::test]
async fn a_void_reverses_exactly() {
    let s = shop().await;
    issued(&s, sal_007(), "i1").await;
    // the average moves after the invoice: the void takes the goods back at the cost written (20.00), not 26.00
    ok(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
               "lines": [{"sku": "SHOE-43", "quantity": "9", "unit_cost": "32.00"}]}),
        "r-more",
    )
    .await;
    let cogs = money(&s.db, "COGS").await;
    let result = ok(
        &s.g,
        "owner",
        "invoice.void",
        json!({"invoice": "I-000001"}),
        "v1",
    )
    .await;
    assert_eq!(result["status"], "voided", "{result}");
    assert_eq!(status(&s.db, "I-000001").await, "voided");
    assert_eq!(history(&s.db, "I-000001").await, vec!["issued", "voided"]);
    let lines = money_lines(&s.db, "I-000001").await;
    let (issue, undo) = lines.split_at(lines.len() / 2);
    let negated: Vec<_> = issue
        .iter()
        .map(|(a, p, m)| (a.clone(), p.clone(), -m))
        .collect();
    assert_eq!(undo.to_vec(), negated, "every line of the issue negated");
    assert_eq!(owes(&s.db, "P-AMY").await, 0);
    assert_eq!(money(&s.db, "SALES").await, 0);
    assert_eq!(money(&s.db, "GST-OUTPUT").await, 0);
    assert_eq!(money(&s.db, "COGS").await, cogs - 2_000, "back at 20.00");
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 19);
    // the void's event points to the invoice's
    let points: Option<String> = sqlx::query_scalar(
        "select f.idempotency_key from kernel.event v join kernel.event f \
            on f.business_id = v.business_id and f.id = v.reverses_event_id where v.idempotency_key = 'v1'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(points.as_deref(), Some("i1"));
    // voided: no payment, no second void
    let e = refused(
        &pays(&s, "I-000001", "1.00", "p1").await,
        "payment.invoice-not-open",
    );
    assert_eq!(e.facts["status"], "voided", "{e:?}");
    assert!(!void(&s, "I-000001", "v2").await.is_ok());
}

/// A void keeps the invoice's own rounding: the setting changed after issue, the void's tax is the invoice's.
#[tokio::test]
async fn a_void_keeps_its_own_rounding() {
    let s = shop_rounded("document").await;
    let three = to_amy(vec![
        line("SHOE-43", "1", "3.84", "SR"),
        line("SHOE-44", "1", "3.84", "SR"),
        line("BAG-1", "1", "3.84", "SR"),
    ]);
    let mut before_tax = three;
    before_tax["prices_include_tax"] = json!(false);
    let result = issued(&s, before_tax, "i1").await;
    assert_eq!(result["tax_minor"], 104, "{result}");
    setting(&s.g, "tax.rounding", "line").await;
    ok(
        &s.g,
        "owner",
        "invoice.void",
        json!({"invoice": "I-000001"}),
        "v1",
    )
    .await;
    let lines = money_lines(&s.db, "I-000001").await;
    assert!(
        lines.contains(&("GST-OUTPUT".to_string(), None, 104)),
        "the invoice's 1.04 taken back, not 1.05: {lines:?}"
    );
    assert!(
        lines.contains(&("RECEIVABLE".to_string(), Some("P-AMY".to_string()), -1_256)),
        "{lines:?}"
    );
    assert_eq!(money(&s.db, "GST-OUTPUT").await, 0);
}

/// A payment made and reversed allows the void.
#[tokio::test]
async fn a_void_after_the_payment_is_undone() {
    let s = shop().await;
    issued(&s, sal_007(), "i1").await;
    paid(&s, "I-000001", "200.00", "p1").await;
    let undone = unpay(&s, "P-000001", "x1").await;
    assert!(undone.is_ok(), "{undone:?}");
    let result = void(&s, "I-000001", "v1").await;
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(status(&s.db, "I-000001").await, "voided");
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 10);
    assert_eq!(owes(&s.db, "P-AMY").await, 0);
    assert_eq!(money(&s.db, "BANK").await, 0);
}

// ---------------------------------------------------------------- payments

/// More than is owed: `payment.over`, naming owed 300.00, asked 300.01, over by 0.01; nothing written, no number.
#[tokio::test]
async fn a_payment_over_what_is_owed() {
    let s = shop().await;
    issued(&s, sal_007(), "i1").await;
    paid(&s, "I-000001", "200.00", "p1").await;
    let before = events(&s.db).await;
    let e = refused(&pays(&s, "I-000001", "300.01", "p2").await, "payment.over");
    assert_eq!(e.facts["invoice"], "I-000001", "{e:?}");
    assert_eq!(e.facts["owed_minor"], 30_000, "{e:?}");
    assert_eq!(e.facts["amount_minor"], 30_001, "{e:?}");
    assert_eq!(e.facts["over_minor"], 1, "{e:?}");
    for said in ["I-000001", "300.00", "300.01", "0.01"] {
        assert!(e.message.contains(said), "{said}: {}", e.message);
    }
    assert_eq!(events(&s.db).await, before);
    assert_eq!(count_of(&s.db, "payment").await, 1);
    let next = paid(&s, "I-000001", "300.00", "p3").await;
    assert_eq!(
        number_of(&next),
        "P-000002",
        "a refused payment takes no number"
    );
}

/// A paid invoice takes no payment: `payment.invoice-not-open`, naming `paid`.
#[tokio::test]
async fn a_payment_of_a_paid_invoice() {
    let s = shop().await;
    issued(&s, sal_007(), "i1").await;
    paid(&s, "I-000001", "500.00", "p1").await;
    let e = refused(
        &pays(&s, "I-000001", "0.01", "p2").await,
        "payment.invoice-not-open",
    );
    assert_eq!(e.facts["status"], "paid", "{e:?}");
    assert!(e.message.contains("paid"), "{}", e.message);
}

/// What a payment can't be: of nothing, of a sale, of an invoice that doesn't exist, by an unknown method.
#[tokio::test]
async fn payments_that_are_not() {
    let s = shop().await;
    issued(&s, sal_007(), "i1").await;
    for amount in ["0.00", "-1.00", "1.001"] {
        invalid(&pays(&s, "I-000001", amount, &format!("z{amount}")).await);
    }
    ok(
        &s.g,
        "owner",
        "sale.record",
        json!({"location": "LOC-BUGIS", "lines": [line("SHOE-44", "1", "60.00", "SR")],
               "payments": [pay("cash", "60.00")]}),
        "s1",
    )
    .await;
    let words = invalid(&pays(&s, "S-000001", "1.00", "ps").await);
    assert!(words.contains("S-000001"), "{words}");
    let words = invalid(&pays(&s, "I-999999", "1.00", "pn").await);
    assert!(words.contains("I-999999"), "{words}");
    let words = invalid(
        &run(
            &s.g,
            "owner",
            "payment.record",
            paying("I-000001", "cheque", "1.00"),
            "pc",
        )
        .await,
    );
    assert!(words.contains("cheque"), "{words}");
    assert_eq!(count_of(&s.db, "payment").await, 0);
}

/// Two payments of 300.00 on 500.00 owed at once, 200 times: one passes, the other is refused; no deadlock.
#[tokio::test]
async fn two_payments_at_once() {
    let s = shop().await;
    let (one, two) = (own_gate(&s.db).await, own_gate(&s.db).await);
    for round in 0..200 {
        let invoice = number_of(&issued(&s, sal_007(), &format!("i-{round}")).await);
        let (key_a, key_b) = (format!("a-{round}"), format!("b-{round}"));
        let (a, b) = tokio::join!(
            run(
                &one,
                "owner",
                "payment.record",
                paying(&invoice, "bank", "300.00"),
                &key_a
            ),
            run(
                &two,
                "owner",
                "payment.record",
                paying(&invoice, "bank", "300.00"),
                &key_b
            ),
        );
        let passed = [&a, &b].iter().filter(|r| r.is_ok()).count();
        assert_eq!(passed, 1, "round {round}: {a:?} {b:?}");
        let other = if a.is_ok() { &b } else { &a };
        let e = refused(other, "payment.over");
        assert_eq!(e.facts["owed_minor"], 20_000, "round {round}: {e:?}");
        assert_eq!(status(&s.db, &invoice).await, "part_paid");
        ok(
            &s.g,
            "owner",
            "stock.receive",
            json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
                   "lines": [{"sku": "SHOE-43", "quantity": "1", "unit_cost": "20.00"}]}),
            &format!("r-{round}"),
        )
        .await;
    }
    assert_eq!(owes(&s.db, "P-AMY").await, 200 * 20_000);
}

/// A payment and a void of an invoice with nothing paid, at once, 200 times: exactly one passes; no deadlock.
#[tokio::test]
async fn a_payment_and_a_void_at_once() {
    let s = shop().await;
    let (one, two) = (own_gate(&s.db).await, own_gate(&s.db).await);
    for round in 0..200 {
        let invoice = number_of(&issued(&s, sal_007(), &format!("i-{round}")).await);
        let (key_a, key_b) = (format!("a-{round}"), format!("b-{round}"));
        let (a, b) = tokio::join!(
            run(
                &one,
                "owner",
                "payment.record",
                paying(&invoice, "bank", "500.00"),
                &key_a
            ),
            run(
                &two,
                "owner",
                "invoice.void",
                json!({"invoice": invoice}),
                &key_b
            ),
        );
        let passed = [&a, &b].iter().filter(|r| r.is_ok()).count();
        assert_eq!(passed, 1, "round {round}: {a:?} {b:?}");
        if a.is_ok() {
            refused(&b, "invoice.void-paid");
            assert_eq!(status(&s.db, &invoice).await, "paid");
            // the pair sold: one more for the next round
            ok(
                &s.g,
                "owner",
                "stock.receive",
                json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
                       "lines": [{"sku": "SHOE-43", "quantity": "1", "unit_cost": "20.00"}]}),
                &format!("r-{round}"),
            )
            .await;
        } else {
            refused(&a, "payment.invoice-not-open");
            assert_eq!(status(&s.db, &invoice).await, "voided");
        }
    }
}

/// A payment reversed: owed again; the invoice back a step; the money lines the opposite of the payment's; once only.
#[tokio::test]
async fn a_payment_reversed() {
    let s = shop().await;
    issued(&s, sal_007(), "i1").await;
    paid(&s, "I-000001", "200.00", "p1").await;
    paid(&s, "I-000001", "300.00", "p2").await;
    let before = events(&s.db).await;
    let undone = unpay(&s, "P-000002", "x2").await;
    assert!(undone.is_ok(), "{undone:?}");
    let undone = undone.result_value().unwrap();
    assert_eq!(undone["owed_minor"], 30_000, "{undone}");
    assert_eq!(undone["invoice_status"], "part_paid", "{undone}");
    assert_eq!(events(&s.db).await, before + 1, "one event");
    assert_eq!(status(&s.db, "P-000002").await, "reversed");
    assert_eq!(status(&s.db, "I-000001").await, "part_paid");
    assert_eq!(owes(&s.db, "P-AMY").await, 30_000);
    assert_eq!(money(&s.db, "BANK").await, 20_000);
    assert_eq!(
        money_lines(&s.db, "P-000002").await,
        vec![
            ("BANK".to_string(), None, 30_000),
            ("RECEIVABLE".to_string(), Some("P-AMY".to_string()), -30_000),
            ("BANK".to_string(), None, -30_000),
            ("RECEIVABLE".to_string(), Some("P-AMY".to_string()), 30_000),
        ]
    );
    let undone = unpay(&s, "P-000001", "x1").await;
    assert_eq!(
        undone.result_value().unwrap()["invoice_status"],
        "issued",
        "{undone:?}"
    );
    assert_eq!(status(&s.db, "I-000001").await, "issued");
    assert_eq!(owes(&s.db, "P-AMY").await, 50_000);
    assert_eq!(
        history(&s.db, "I-000001").await,
        vec!["issued", "part_paid", "paid", "part_paid", "issued"]
    );
    refused(&unpay(&s, "P-000002", "x3").await, "event.reversed-once");
    // paid in full again from issued, once more
    let done = paid(&s, "I-000001", "500.00", "p3").await;
    assert_eq!(done["invoice_status"], "paid", "{done}");
    let undone = unpay(&s, "P-000003", "x4").await;
    assert_eq!(
        undone.result_value().unwrap()["invoice_status"],
        "issued",
        "paid back to issued: {undone:?}"
    );
}

// ---------------------------------------------------------------- event.reverse

/// `event.reverse` of an event whose document has a link: refused, naming the link; nothing written.
#[tokio::test]
async fn event_reverse_of_a_linked_document() {
    let s = shop().await;
    issued(&s, sal_007(), "i1").await;
    paid(&s, "I-000001", "200.00", "p1").await;
    let before = events(&s.db).await;
    let e = refused(
        &run(&s.g, "owner", "event.reverse", json!({"event": "p1"}), "x1").await,
        "event.reverse-linked",
    );
    assert_eq!(e.facts["document"], "P-000001", "{e:?}");
    assert_eq!(e.facts["kind"], "payment_for", "{e:?}");
    for said in ["P-000001", "payment_for", "I-000001"] {
        assert!(e.message.contains(said), "{said}: {}", e.message);
    }
    // the invoice, linked to: the same
    refused(
        &run(&s.g, "owner", "event.reverse", json!({"event": "i1"}), "x2").await,
        "event.reverse-linked",
    );
    assert_eq!(events(&s.db).await, before, "nothing written");
    assert_eq!(status(&s.db, "P-000001").await, "posted");
    assert_eq!(money(&s.db, "BANK").await, 20_000);
}

/// `event.reverse` of an invoice with no link: its type has no move to `reversed`: refused, naming the type.
#[tokio::test]
async fn event_reverse_of_an_invoice() {
    let s = shop().await;
    issued(&s, sal_007(), "i1").await;
    let before = events(&s.db).await;
    let e = refused(
        &run(&s.g, "owner", "event.reverse", json!({"event": "i1"}), "x1").await,
        "event.reverse-by-command",
    );
    assert_eq!(e.facts["doc_type"], "invoice", "{e:?}");
    assert!(e.message.contains("invoice"), "{}", e.message);
    assert_eq!(events(&s.db).await, before, "nothing written");
    assert_eq!(status(&s.db, "I-000001").await, "issued");
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 9);
}

/// A sale, which has no link, is still reversed by `event.reverse`, as task 5a left it.
#[tokio::test]
async fn event_reverse_of_a_sale_unchanged() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "sale.record",
        json!({"location": "LOC-BUGIS", "lines": [line("SHOE-43", "1", "60.00", "SR")],
               "payments": [pay("cash", "60.00")]}),
        "s1",
    )
    .await;
    ok(&s.g, "owner", "event.reverse", json!({"event": "s1"}), "x1").await;
    assert_eq!(status(&s.db, "S-000001").await, "reversed");
    assert_eq!(money(&s.db, "CASH").await, 0);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 10);
}

// ---------------------------------------------------------------- SGP-003: prices before tax

fn pens(prices_include_tax: bool) -> Value {
    let mut inputs = to_amy(vec![
        line("SHOE-43", "1", "3.84", "SR"),
        line("SHOE-44", "1", "3.84", "SR"),
        line("BAG-1", "1", "3.84", "SR"),
    ]);
    inputs["prices_include_tax"] = json!(prices_include_tax);
    inputs
}

/// SGP-003: three lines of 3.84 `SR` before tax at 9 %: by line tax 35 each, total 12.57; by document 1.04 spread 35,
/// 35, 34, total 12.56. The sales line is 11.52 both ways.
#[tokio::test]
async fn sgp_003_before_tax_by_line_and_by_document() {
    let s = shop().await;
    let result = issued(&s, pens(false), "i1").await;
    assert_eq!(result["tax_minor"], 105, "{result}");
    assert_eq!(result["total_minor"], 1_257, "{result}");
    assert_eq!(
        line_figures(&s.db, "I-000001").await,
        vec![(35, 419), (35, 419), (35, 419)]
    );
    assert_eq!(owes(&s.db, "P-AMY").await, 1_257);
    assert_eq!(money(&s.db, "SALES").await, -1_152);
    setting(&s.g, "tax.rounding", "document").await;
    let result = issued(&s, pens(false), "i2").await;
    assert_eq!(result["tax_minor"], 104, "{result}");
    assert_eq!(result["total_minor"], 1_256, "{result}");
    assert_eq!(
        line_figures(&s.db, "I-000002").await,
        vec![(35, 419), (35, 419), (34, 418)]
    );
    assert_eq!(money(&s.db, "SALES").await, -2 * 1_152);
    assert_eq!(money(&s.db, "GST-OUTPUT").await, -(105 + 104));
}

/// Prices with tax are the default: the same three lines hold their tax (32 each, total 11.52).
#[tokio::test]
async fn prices_include_tax_by_default() {
    let s = shop().await;
    let mut inputs = pens(true);
    inputs.as_object_mut().unwrap().remove("prices_include_tax");
    let result = issued(&s, inputs, "i1").await;
    // 384 × 9 ÷ 109 = 31.7 → 32 each
    assert_eq!(result["total_minor"], 1_152, "{result}");
    assert_eq!(result["tax_minor"], 96, "{result}");
    // and as SAL-007's: 41.28 inside 500.00
    let result = issued(&s, sal_007(), "i2").await;
    assert_eq!(result["tax_minor"], 4_128, "{result}");
}

/// Before tax with an order discount: shares 1.00 and 2.00; nets 9.00 and 18.00; tax 81 and 162; total 29.43.
#[tokio::test]
async fn before_tax_with_an_order_discount() {
    let s = shop().await;
    let mut inputs = to_amy(vec![
        line("SHOE-43", "1", "10.00", "SR"),
        line("SHOE-44", "1", "20.00", "SR"),
    ]);
    inputs["prices_include_tax"] = json!(false);
    inputs["order_discount"] = json!("3.00");
    let result = issued(&s, inputs, "i1").await;
    assert_eq!(result["total_minor"], 2_943, "{result}");
    assert_eq!(result["tax_minor"], 243, "{result}");
    assert_eq!(
        line_figures(&s.db, "I-000001").await,
        vec![(81, 981), (162, 1_962)]
    );
    assert_eq!(money(&s.db, "SALES").await, -2_700);
}

/// Before tax, zero-rated and exempt: no tax, the total is the net; no tax line.
#[tokio::test]
async fn before_tax_zero_rated_and_exempt() {
    let s = shop().await;
    let mut inputs = to_amy(vec![
        line("SHOE-43", "1", "10.00", "ZR"),
        line("SHOE-44", "1", "20.00", "ES"),
    ]);
    inputs["prices_include_tax"] = json!(false);
    let result = issued(&s, inputs, "i1").await;
    assert_eq!(result["total_minor"], 3_000, "{result}");
    assert_eq!(result["tax_minor"], 0, "{result}");
    assert_eq!(money(&s.db, "GST-OUTPUT").await, 0);
}

/// A sale stays inclusive: `sale.record` takes no `prices_include_tax`.
#[tokio::test]
async fn a_sale_stays_inclusive() {
    let s = shop().await;
    let reply = run(
        &s.g,
        "owner",
        "sale.record",
        json!({"location": "LOC-BUGIS", "lines": [line("SHOE-43", "1", "60.00", "SR")],
               "payments": [pay("cash", "65.40")], "prices_include_tax": false}),
        "s1",
    )
    .await;
    let words = invalid(&reply);
    assert!(words.contains("prices_include_tax"), "{words}");
}

// ---------------------------------------------------------------- the party

/// An invoice is to someone: no party is invalid, naming it.
#[tokio::test]
async fn an_invoice_needs_a_party() {
    let s = shop().await;
    let mut inputs = sal_007();
    inputs.as_object_mut().unwrap().remove("party");
    let words = invalid(&issue(&s, inputs, "i1").await);
    assert!(words.contains("party"), "{words}");
    assert_eq!(count_of(&s.db, "invoice").await, 0);
}

/// A redacted party takes no new invoice: `invoice.party-redacted`, naming it; no number taken.
#[tokio::test]
async fn an_invoice_to_a_redacted_party() {
    let s = shop().await;
    redact(&s, "P-AMY-2").await;
    let mut inputs = sal_007();
    inputs["party"] = json!("P-AMY-2");
    let e = refused(&issue(&s, inputs, "i1").await, "invoice.party-redacted");
    assert_eq!(e.facts["party"], "P-AMY-2", "{e:?}");
    assert_eq!(count_of(&s.db, "invoice").await, 0);
    let next = issued(&s, sal_007(), "i2").await;
    assert_eq!(number_of(&next), "I-000001");
}

async fn redact(s: &Shop, party: &str) {
    let mut req = request(json!({"code": party}));
    req.reason = Some("the customer asked to be forgotten".into());
    let reply =
        s.g.run_as(
            &who("owner"),
            "party.redact",
            &req,
            // not the party's code: here it is their name too, and an erasure's own key must not name them (M8)
            Some("an-erasure"),
            false,
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");
}

/// A payment of an invoice issued before the erasure is taken: the money received is recorded.
#[tokio::test]
async fn a_payment_after_the_party_is_redacted() {
    let s = shop().await;
    issued(&s, sal_007(), "i1").await;
    redact(&s, "P-AMY").await;
    let done = paid(&s, "I-000001", "500.00", "p1").await;
    assert_eq!(done["invoice_status"], "paid", "{done}");
    assert_eq!(owes(&s.db, "P-AMY").await, 0);
}

/// A merged duplicate owes as its survivor: the document's party and the receivable line are P-AMY's.
#[tokio::test]
async fn an_invoice_to_a_merged_party() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "party.merge",
        json!({"survivor": "P-AMY", "duplicate": "P-AMY-2"}),
        "merge",
    )
    .await;
    let mut inputs = sal_007();
    inputs["party"] = json!("P-AMY-2");
    issued(&s, inputs, "i1").await;
    assert_eq!(doc(&s.db, "I-000001").await.2.as_deref(), Some("P-AMY"));
    assert_eq!(owes(&s.db, "P-AMY").await, 50_000);
    assert_eq!(owes(&s.db, "P-AMY-2").await, 0);
    paid(&s, "I-000001", "500.00", "p1").await;
    assert_eq!(owes(&s.db, "P-AMY").await, 0);
}

// ---------------------------------------------------------------- due days

async fn due_on_of(db: &TestDb, number: &str) -> Option<String> {
    sqlx::query_scalar(
        "select i.due_on::text from mod_sales.invoice i \
           join kernel.document d on d.business_id = i.business_id and d.id = i.document_id where d.number = $1",
    )
    .bind(number)
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

/// `due_on` given: kept. Without it and without terms: none.
#[tokio::test]
async fn due_on_kept_or_none() {
    let s = shop().await;
    let (_, today, tomorrow) = days(&s.db).await;
    let mut inputs = sal_007();
    inputs["due_on"] = json!(tomorrow);
    let result = issued(&s, inputs, "i1").await;
    assert_eq!(result["due_on"], json!(tomorrow), "{result}");
    assert_eq!(due_on_of(&s.db, "I-000001").await, Some(tomorrow));
    let mut inputs = sal_007();
    inputs["due_on"] = json!(today);
    issued(&s, inputs, "i2").await;
    assert_eq!(due_on_of(&s.db, "I-000002").await, Some(today));
    issued(&s, sal_007(), "i3").await;
    assert_eq!(due_on_of(&s.db, "I-000003").await, None);
}

/// Without `due_on`, the terms setting gives the day plus the terms.
#[tokio::test]
async fn due_on_from_the_terms() {
    let s = shop().await;
    setting(&s.g, "sales.invoice_terms_days", "30").await;
    let expected: String =
        sqlx::query_scalar("select ((now() at time zone 'Asia/Singapore')::date + 30)::text")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    let result = issued(&s, sal_007(), "i1").await;
    assert_eq!(result["due_on"], json!(expected), "{result}");
    assert_eq!(due_on_of(&s.db, "I-000001").await, Some(expected));
}

/// A due day before the invoice's day: invalid, naming both dates.
#[tokio::test]
async fn due_on_before_the_day() {
    let s = shop().await;
    let (yesterday, today, _) = days(&s.db).await;
    let mut inputs = sal_007();
    inputs["due_on"] = json!(yesterday);
    let words = invalid(&issue(&s, inputs, "i1").await);
    assert!(
        words.contains(&yesterday) && words.contains(&today),
        "{words}"
    );
    assert_eq!(count_of(&s.db, "invoice").await, 0);
}

// ---------------------------------------------------------------- stock and reach

/// An invoice moves stock as a sale does: no back-order beyond what is on hand.
#[tokio::test]
async fn an_invoice_moves_stock_like_a_sale() {
    let s = shop().await;
    let reply = issue(&s, to_amy(vec![line("SHOE-43", "11", "10.00", "SR")]), "i1").await;
    let e = refused(&reply, "account.no-negative");
    assert!(e.message.contains("LOC-BUGIS"), "{}", e.message);
    assert_eq!(count_of(&s.db, "invoice").await, 0);
}

/// Staff invoice at their own shop only, and record payments of its invoices only: another shop's invoice is not there
/// for them, and once a second role lets them read it, a payment or a void of it still lands outside their unit.
#[tokio::test]
async fn staff_in_their_shop_only() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-ORCHARD", "supplier": "P-SUPPLY",
               "lines": [{"sku": "SHOE-43", "quantity": "5", "unit_cost": "20.00"}]}),
        "r-orchard",
    )
    .await;
    let mut orchard = sal_007();
    orchard["location"] = json!("LOC-ORCHARD");
    forbidden(&run(&s.g, "ana", "invoice.issue", orchard.clone(), "a1").await);
    ok(&s.g, "ana", "invoice.issue", sal_007(), "a2").await;
    ok(&s.g, "owner", "invoice.issue", orchard, "o1").await;
    let words = invalid(
        &run(
            &s.g,
            "ana",
            "payment.record",
            paying("I-000002", "bank", "1.00"),
            "a3",
        )
        .await,
    );
    assert_eq!(words, "there is no invoice I-000002");
    ok(
        &s.g,
        "ana",
        "payment.record",
        paying("I-000001", "bank", "1.00"),
        "a4",
    )
    .await;
    let landed: String = sqlx::query_scalar(
        "select u.code from kernel.document d join foundation.org_unit u \
            on u.business_id = d.business_id and u.id = d.org_unit_id where d.number = 'P-000001'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(landed, "SHOP-BUGIS", "the payment in the invoice's unit");
    let void = json!({"invoice": "I-000002"});
    let words = invalid(&run(&s.g, "ana", "invoice.void", void.clone(), "a5").await);
    assert_eq!(words, "there is no invoice I-000002");
    ok(
        &s.g,
        "owner",
        "role.grant",
        json!({"actor": "ana", "role": "accountant"}),
        "g-ana-reads",
    )
    .await;
    forbidden(
        &run(
            &s.g,
            "ana",
            "payment.record",
            paying("I-000002", "bank", "1.00"),
            "a6",
        )
        .await,
    );
    forbidden(&run(&s.g, "ana", "invoice.void", void, "a7").await);
}

// ---------------------------------------------------------------- the discount limit

/// Staff over 20 % off: held on an invoice and on a quote; a quote's acceptance is not held again.
#[tokio::test]
async fn the_discount_limit_on_an_invoice_and_a_quote() {
    let s = shop().await;
    let (_, today, _) = days(&s.db).await;
    let off = json!({"sku": "SHOE-43", "quantity": "1", "unit_price": "100.00", "tax_code": "SR", "discount": "25.00"});
    held(
        &run(
            &s.g,
            "ana",
            "invoice.issue",
            to_amy(vec![off.clone()]),
            "a1",
        )
        .await,
    );
    assert_eq!(count_of(&s.db, "invoice").await, 0);
    let mut at_limit = off.clone();
    at_limit["discount"] = json!("20.00");
    ok(&s.g, "ana", "invoice.issue", to_amy(vec![at_limit]), "a2").await;
    let quote =
        json!({"location": "LOC-BUGIS", "party": "P-AMY", "lines": [off], "valid_until": today});
    held(&run(&s.g, "ana", "quote.create", quote.clone(), "a3").await);
    let made = ok(&s.g, "owner", "quote.create", quote, "o1").await;
    let accepted = run(
        &s.g,
        "ana",
        "quote.accept",
        json!({"quote": number_of(&made), "as": "invoice", "location": "LOC-BUGIS"}),
        "a4",
    )
    .await;
    assert!(accepted.is_ok(), "not held again: {accepted:?}");
}

// ---------------------------------------------------------------- quotes

fn quote_of_two(valid_until: &str) -> Value {
    json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [line("SHOE-43", "2", "60.00", "SR")],
           "valid_until": valid_until})
}

/// A quote writes no entry and touches no stock: `Q-`, `open`, its total and tax at today's rate.
#[tokio::test]
async fn a_quote_writes_no_entry() {
    let s = shop().await;
    let (_, today, _) = days(&s.db).await;
    let made = ok(&s.g, "owner", "quote.create", quote_of_two(&today), "q1").await;
    assert_eq!(number_of(&made), "Q-000001", "{made}");
    assert_eq!(made["status"], "open", "{made}");
    assert_eq!(made["total_minor"], 12_000, "{made}");
    assert_eq!(made["tax_minor"], 991, "{made}");
    let entries: i64 = sqlx::query_scalar(
        "select count(*) from kernel.entry e join kernel.document d \
            on d.business_id = e.business_id and d.id = e.document_id where d.number = 'Q-000001'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(entries, 0);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 10);
    assert_eq!(line_figures(&s.db, "Q-000001").await, vec![(991, 12_000)]);
}

/// Accepted as a sale: one event; the sale linked `from_quote`; the quote `accepted`.
#[tokio::test]
async fn a_quote_accepted_as_a_sale() {
    let s = shop().await;
    let (_, today, _) = days(&s.db).await;
    ok(&s.g, "owner", "quote.create", quote_of_two(&today), "q1").await;
    let before = events(&s.db).await;
    let made = ok(
        &s.g,
        "owner",
        "quote.accept",
        json!({"quote": "Q-000001", "as": "sale", "location": "LOC-BUGIS",
               "payments": [pay("cash", "120.00")]}),
        "a1",
    )
    .await;
    assert_eq!(number_of(&made), "S-000001", "{made}");
    assert_eq!(events(&s.db).await, before + 1, "one event");
    assert_eq!(status(&s.db, "Q-000001").await, "accepted");
    assert_eq!(
        links_to(&s.db, "Q-000001", "from_quote").await,
        vec!["S-000001"]
    );
    assert_eq!(money(&s.db, "CASH").await, 12_000);
    assert_eq!(money(&s.db, "GST-OUTPUT").await, -991);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 8);
}

/// Accepted as an invoice: the quote's party owes; linked `from_quote`; the quote `accepted`.
#[tokio::test]
async fn a_quote_accepted_as_an_invoice() {
    let s = shop().await;
    let (_, today, tomorrow) = days(&s.db).await;
    ok(&s.g, "owner", "quote.create", quote_of_two(&today), "q1").await;
    let made = ok(
        &s.g,
        "owner",
        "quote.accept",
        json!({"quote": "Q-000001", "as": "invoice", "location": "LOC-BUGIS", "due_on": tomorrow}),
        "a1",
    )
    .await;
    assert_eq!(number_of(&made), "I-000001", "{made}");
    assert_eq!(status(&s.db, "I-000001").await, "issued");
    assert_eq!(status(&s.db, "Q-000001").await, "accepted");
    assert_eq!(
        links_to(&s.db, "Q-000001", "from_quote").await,
        vec!["I-000001"]
    );
    assert_eq!(owes(&s.db, "P-AMY").await, 12_000);
    assert_eq!(due_on_of(&s.db, "I-000001").await, Some(tomorrow));
}

/// A quote with no party accepted as an invoice needs one.
#[tokio::test]
async fn an_invoice_from_a_quote_needs_a_party() {
    let s = shop().await;
    let (_, today, _) = days(&s.db).await;
    let mut quote = quote_of_two(&today);
    quote.as_object_mut().unwrap().remove("party");
    ok(&s.g, "owner", "quote.create", quote, "q1").await;
    let words = invalid(
        &run(
            &s.g,
            "owner",
            "quote.accept",
            json!({"quote": "Q-000001", "as": "invoice", "location": "LOC-BUGIS"}),
            "a1",
        )
        .await,
    );
    assert!(words.contains("party"), "{words}");
    let made = ok(
        &s.g,
        "owner",
        "quote.accept",
        json!({"quote": "Q-000001", "as": "invoice", "location": "LOC-BUGIS", "party": "P-AMY"}),
        "a2",
    )
    .await;
    assert_eq!(number_of(&made), "I-000001", "{made}");
}

/// The quote's prices hold; its tax is the day of acceptance's: quotes made yesterday at 9 %, then a 10 % row from today.
/// With tax included the total stays 120.00 and the tax is 10.91; before tax the total is worked out again, 132.00.
#[tokio::test]
async fn a_quote_s_prices_hold_its_tax_moves() {
    let s = shop().await;
    let (_, today, _) = days(&s.db).await;
    ok(&s.g, "owner", "quote.create", quote_of_two(&today), "q1").await;
    let mut before_tax = quote_of_two(&today);
    before_tax["prices_include_tax"] = json!(false);
    let made = ok(&s.g, "owner", "quote.create", before_tax, "q2").await;
    assert_eq!(made["total_minor"], 13_080, "{made}");
    assert_eq!(made["tax_minor"], 1_080, "{made}");
    // both quotes made yesterday, at 9 %
    sqlx::query(
        "update kernel.document set effective_at = effective_at - interval '1 day' where doc_type = 'quote'",
    )
    .execute(&s.db.owner)
    .await
    .unwrap();
    ok(
        &s.g,
        "owner",
        "raterow.set",
        json!({"table": "gst", "keys": {"band": "standard"}, "values": {"rate": "10"}, "valid_from": today}),
        "rate-10",
    )
    .await;
    let sale = ok(
        &s.g,
        "owner",
        "quote.accept",
        json!({"quote": "Q-000001", "as": "sale", "location": "LOC-BUGIS",
               "payments": [pay("cash", "120.00")]}),
        "a1",
    )
    .await;
    assert_eq!(sale["total_minor"], 12_000, "{sale}");
    assert_eq!(sale["tax_minor"], 1_091, "{sale}");
    let invoice = ok(
        &s.g,
        "owner",
        "quote.accept",
        json!({"quote": "Q-000002", "as": "invoice", "location": "LOC-BUGIS"}),
        "a2",
    )
    .await;
    assert_eq!(invoice["total_minor"], 13_200, "{invoice}");
    assert_eq!(invoice["tax_minor"], 1_200, "{invoice}");
    // the quotes themselves are unchanged
    assert_eq!(line_figures(&s.db, "Q-000001").await, vec![(991, 12_000)]);
}

/// Accepted on its last day: taken. After it: `quote.expired`, naming the date.
#[tokio::test]
async fn a_quote_after_valid_until() {
    let s = shop().await;
    let (yesterday, today, _) = days(&s.db).await;
    ok(&s.g, "owner", "quote.create", quote_of_two(&today), "q1").await;
    ok(&s.g, "owner", "quote.create", quote_of_two(&today), "q2").await;
    // the second quote's last day moved back to yesterday, as if it was made a while ago
    sqlx::query(
        "update mod_sales.quote q set valid_until = $1::date from kernel.document d \
          where d.business_id = q.business_id and d.id = q.document_id and d.number = 'Q-000002'",
    )
    .bind(&yesterday)
    .execute(&s.db.owner)
    .await
    .unwrap();
    let accept = |quote: &str| json!({"quote": quote, "as": "invoice", "location": "LOC-BUGIS"});
    ok(&s.g, "owner", "quote.accept", accept("Q-000001"), "a1").await;
    let e = refused(
        &run(&s.g, "owner", "quote.accept", accept("Q-000002"), "a2").await,
        "quote.expired",
    );
    assert!(e.message.contains(&yesterday), "{}", e.message);
    assert_eq!(
        status(&s.db, "Q-000002").await,
        "open",
        "no job expires a quote"
    );
    assert_eq!(count_of(&s.db, "invoice").await, 1);
}

/// Accepted twice: `quote.not-open`, naming the document already made.
#[tokio::test]
async fn a_quote_accepted_twice() {
    let s = shop().await;
    let (_, today, _) = days(&s.db).await;
    ok(&s.g, "owner", "quote.create", quote_of_two(&today), "q1").await;
    let accept = json!({"quote": "Q-000001", "as": "invoice", "location": "LOC-BUGIS"});
    ok(&s.g, "owner", "quote.accept", accept.clone(), "a1").await;
    let e = refused(
        &run(&s.g, "owner", "quote.accept", accept, "a2").await,
        "quote.not-open",
    );
    assert!(e.message.contains("I-000001"), "{}", e.message);
    assert_eq!(e.facts["status"], "accepted", "{e:?}");
    assert_eq!(count_of(&s.db, "invoice").await, 1);
}

/// A quote's last day is today or later; what isn't a quote can't be accepted.
#[tokio::test]
async fn quotes_that_are_not() {
    let s = shop().await;
    let (yesterday, today, _) = days(&s.db).await;
    let words = invalid(
        &run(
            &s.g,
            "owner",
            "quote.create",
            quote_of_two(&yesterday),
            "q1",
        )
        .await,
    );
    assert!(words.contains(&yesterday), "{words}");
    let mut no_day = quote_of_two(&today);
    no_day.as_object_mut().unwrap().remove("valid_until");
    invalid(&run(&s.g, "owner", "quote.create", no_day, "q2").await);
    issued(&s, sal_007(), "i1").await;
    let words = invalid(
        &run(
            &s.g,
            "owner",
            "quote.accept",
            json!({"quote": "I-000001", "as": "sale", "location": "LOC-BUGIS",
                   "payments": [pay("cash", "500.00")]}),
            "a1",
        )
        .await,
    );
    assert!(words.contains("I-000001"), "{words}");
    ok(&s.g, "owner", "quote.create", quote_of_two(&today), "q3").await;
    let words = invalid(&pays(&s, "Q-000001", "1.00", "p1").await);
    assert!(words.contains("Q-000001"), "{words}");
    assert_eq!(count_of(&s.db, "quote").await, 1);
}

/// A quote with prices before tax, accepted as a sale (answer Q2): the sale's total includes the tax worked out on the
/// day, and the payments must equal it; `sale.record` itself stays inclusive.
#[tokio::test]
async fn a_quote_before_tax_accepted_as_a_sale() {
    let s = shop().await;
    let (_, today, _) = days(&s.db).await;
    let mut before_tax = quote_of_two(&today);
    before_tax["prices_include_tax"] = json!(false);
    ok(&s.g, "owner", "quote.create", before_tax, "q1").await;
    let short = run(
        &s.g,
        "owner",
        "quote.accept",
        json!({"quote": "Q-000001", "as": "sale", "location": "LOC-BUGIS",
               "payments": [pay("cash", "120.00")]}),
        "a1",
    )
    .await;
    let e = refused(&short, "sale.payments");
    assert_eq!(e.facts["total_minor"], 13_080, "{e:?}");
    let sale = ok(
        &s.g,
        "owner",
        "quote.accept",
        json!({"quote": "Q-000001", "as": "sale", "location": "LOC-BUGIS",
               "payments": [pay("cash", "130.80")]}),
        "a2",
    )
    .await;
    assert_eq!(sale["total_minor"], 13_080, "{sale}");
    assert_eq!(sale["tax_minor"], 1_080, "{sale}");
    assert_eq!(money(&s.db, "SALES").await, -12_000);
    assert_eq!(status(&s.db, "Q-000001").await, "accepted");
}

// ---------------------------------------------------------------- the template's fields (22.2.6)

/// An invoice drawn by its template names the customer (the party's name on the document's day), the customer's UEN
/// (a party field by its code) and the business's GST number (the setting `tax.registration_no`).
#[tokio::test]
async fn an_invoice_drawn_names_its_customer() {
    let s = shop().await;
    let inst = Gate::open_as_installer(s.db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    installed(&inst, "reference/ref-sales-templates-1.0.toml").await;
    ok(
        &s.g,
        "owner",
        "field.add",
        json!({"record_type": "party", "name": "uen", "data_type": "text"}),
        "f-uen",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "party.update",
        json!({"code": "P-AMY", "name": "Amy Tan Pte Ltd", "uen": "201912345K"}),
        "p-uen",
    )
    .await;
    setting(&s.g, "tax.registration_no", "M90312345X").await;
    issued(&s, sal_007(), "i1").await;
    let inputs = json!({"number": "I-000001", "format": "text"});
    let drawn =
        s.g.read_as(
            &who("owner"),
            "document.render",
            inputs.as_object().unwrap(),
        )
        .await;
    assert!(drawn.is_ok(), "{drawn:?}");
    let text = drawn.result_value().unwrap()["text"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    for said in [
        "Tax invoice",
        "Amy Tan Pte Ltd",
        "201912345K",
        "M90312345X",
        "500.00",
        "41.28",
    ] {
        assert!(text.contains(said), "{said}: {text}");
    }
}
