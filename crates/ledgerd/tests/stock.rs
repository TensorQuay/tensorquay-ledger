//! Stock through the gate (milestone M8, task 4; design `m8-shop-track.md`, section 18.3): the stock module wired, the
//! reference country pack (`ref-stock-country`: the accounts) and the stock pack installed, as level 2 says. Cases
//! STK-003 (stock half), STK-004, STK-014 to STK-017 and STK-019 (stock half). Written before the code.
//!
//! As these tests use them (section 18.2.1): `location.add`, `location.set`, `stock.receive`, `stock.move`,
//! `stock.adjust`, `stockcount.open`/`record`/`post`/`cancel`, `reorder.set`, the job-only `reorder.flag`, the read
//! `stock.low`, the jobs `stock.low` (the feed consumer) and `stock.reorder-night` (the nightly check). Amounts in a
//! result are minor units (`average_minor`, `value_minor`); quantities are text, as the kernel writes them.
//! The rule words of the module: `stock.not-a-location`, `stock.unit-cost`, `stock.same-location`,
//! `stock.beyond-on-hand`, `stock.document-status`, `stock.transfer-beyond`, `stock.no-transit`,
//! `stockcount.open-already`, `location.below-zero`.
#![cfg(feature = "mod-stock")]

mod support;

use ledger_api::{CommandRequest, ErrorBody, ErrorCode, Reply};
use ledger_gate::jobs::JobRun;
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install, remove};
use serde_json::{Map, Value, json};
use sqlx::{PgPool, Row};
use std::process::Command;
use std::sync::Arc;

const COUNTRY: &str = "reference/ref-stock-country-1.0.toml";
const STOCK: &str = "domain/stock-1.1.toml";

fn pack_text(path: &str) -> String {
    std::fs::read_to_string(format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn modules() -> Arc<Modules> {
    Arc::new(Modules::new(vec![Box::new(ledger_mod_stock::Stock)]).unwrap())
}

/// A shop with stock: the business, its packs, two shops and the transit location, the shoes, two suppliers, and
/// `ana`, staff at SHOP-BUGIS.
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
    if actor == "job" {
        return Principal::built_in("job");
    }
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

async fn approve(g: &Gate, number: &str, key: &str) -> Reply {
    let mut asked = request(json!({"request": number}));
    asked.reason = Some("checked".into());
    g.run_as(&who("owner"), "approval.approve", &asked, Some(key), false)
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

/// A gate over a pool of its own, as a second worker of the service has: its grants read afresh.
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

async fn installer(db: &TestDb) -> Gate {
    Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules())
}

async fn shop() -> Shop {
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
    let inst = installer(&db).await;
    installed(&inst, COUNTRY).await;
    installed(&inst, STOCK).await;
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
    for (code, kind, unit) in [
        ("LOC-BUGIS", "shop", Some("SHOP-BUGIS")),
        ("LOC-ORCHARD", "shop", Some("SHOP-ORCHARD")),
        ("LOC-TRANSIT", "in-transit", None),
    ] {
        let mut inputs = json!({"code": code, "name": code, "kind": kind});
        if let Some(unit) = unit {
            inputs["unit"] = json!(unit);
        }
        ok(&g, "owner", "location.add", inputs, &format!("l-{code}")).await;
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
    for party in ["P-SUPPLY", "P-OTHER"] {
        ok(
            &g,
            "owner",
            "party.add",
            json!({"code": party, "kind": "organisation", "name": party, "roles": ["supplier"]}),
            &format!("p-{party}"),
        )
        .await;
    }
    ok(
        &g,
        "owner",
        "actor.add",
        json!({"code": "ana", "kind": "person"}),
        "a-ana",
    )
    .await;
    ok(
        &g,
        "owner",
        "role.grant",
        json!({"actor": "ana", "role": "staff", "units": ["SHOP-BUGIS"]}),
        "g-ana",
    )
    .await;
    Shop { db, g }
}

/// A receipt of one line, by the owner, at LOC-BUGIS from P-SUPPLY: its result.
async fn receive(s: &Shop, sku: &str, quantity: i64, cost: &str, key: &str) -> Value {
    ok(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
               "lines": [{"sku": sku, "quantity": quantity.to_string(), "unit_cost": cost}]}),
        key,
    )
    .await
}

async fn back_orders(s: &Shop, location: &str, on: bool, key: &str) {
    ok(
        &s.g,
        "owner",
        "location.set",
        json!({"location": location, "back_orders": on}),
        key,
    )
    .await;
}

/// On hand at a location, in whole units.
async fn on_hand(db: &TestDb, location: &str, sku: &str) -> i64 {
    sqlx::query_scalar(
        "select coalesce(sum(b.quantity_posted), 0)::bigint from kernel.balance b \
           join kernel.account a on a.business_id = b.business_id and a.id = b.account_id \
           join kernel.item_variant v on v.business_id = b.business_id and v.id = b.variant_id \
          where a.code = $1 and v.sku = $2",
    )
    .bind(location)
    .bind(sku)
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

/// On hand across every location of the business (the quantity accounts).
async fn business_on_hand(db: &TestDb, sku: &str) -> i64 {
    sqlx::query_scalar(
        "select coalesce(sum(b.quantity_posted), 0)::bigint from kernel.balance b \
           join kernel.account a on a.business_id = b.business_id and a.id = b.account_id \
           join kernel.item_variant v on v.business_id = b.business_id and v.id = b.variant_id \
          where a.kind = 'quantity' and v.sku = $1",
    )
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

/// A variant's valuation: its amount and the last receipt's cost.
async fn valuation(db: &TestDb, sku: &str) -> (i64, Option<i64>) {
    let row = sqlx::query(
        "select x.amount_minor, x.last_receipt_cost_minor from kernel.valuation x \
           join kernel.item_variant v on v.business_id = x.business_id and v.id = x.variant_id where v.sku = $1",
    )
    .bind(sku)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    (row.get(0), row.get(1))
}

async fn status(db: &TestDb, number: &str) -> String {
    sqlx::query_scalar("select status from kernel.document where number = $1")
        .bind(number)
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// The result of the event a key recorded.
async fn event_result(db: &TestDb, key: &str) -> Value {
    sqlx::query_scalar("select result from kernel.event where idempotency_key = $1")
        .bind(key)
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

async fn linked(db: &TestDb, from: &str, kind: &str) -> Vec<String> {
    sqlx::query_scalar(
        "select t.number from kernel.document_link l \
           join kernel.document f on f.business_id = l.business_id and f.id = l.from_document_id \
           join kernel.document t on t.business_id = l.business_id and t.id = l.to_document_id \
          where f.number = $1 and l.kind = $2 order by t.number",
    )
    .bind(from)
    .bind(kind)
    .fetch_all(&db.owner)
    .await
    .unwrap()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// A value of a result's line for a SKU.
fn line_of<'a>(result: &'a Value, sku: &str) -> &'a Value {
    result["lines"]
        .as_array()
        .and_then(|lines| lines.iter().find(|line| line["sku"] == sku))
        .unwrap_or_else(|| panic!("no line of {sku}: {result}"))
}

// ---------------------------------------------------------------- locations and back-orders (STK-014)

#[tokio::test]
async fn location_add_kinds_and_back_orders() {
    let s = shop().await;
    let made = ok(
        &s.g,
        "owner",
        "location.add",
        json!({"code": "LOC-BACK", "name": "Stockroom", "kind": "stockroom", "unit": "SHOP-BUGIS",
               "back_orders": true}),
        "l-back",
    )
    .await;
    assert_eq!(made["location"], "LOC-BACK", "{made}");
    assert_eq!(made["kind"], "stockroom");
    assert_eq!(made["unit"], "SHOP-BUGIS");
    let allowed: bool =
        sqlx::query_scalar("select allow_negative from kernel.account where code = 'LOC-BACK'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert!(allowed, "back_orders sets the account's allow_negative");
    let kinds: Vec<(String, String)> = sqlx::query_as(
        "select a.code, l.kind from mod_stock.location l \
           join kernel.account a on a.business_id = l.business_id and a.id = l.account_id order by a.code",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert!(
        kinds.contains(&("LOC-TRANSIT".into(), "in-transit".into())),
        "{kinds:?}"
    );
    assert!(
        kinds.contains(&("LOC-BUGIS".into(), "shop".into())),
        "{kinds:?}"
    );
    let words = invalid(
        &run(
            &s.g,
            "owner",
            "location.add",
            json!({"code": "LOC-VAN", "name": "Van", "kind": "van"}),
            "l-van",
        )
        .await,
    );
    for kind in ["shop", "stockroom", "in-transit"] {
        assert!(words.contains(kind), "names the kinds there are: {words}");
    }
}

#[tokio::test]
async fn stk_014_back_orders_switch() {
    let s = shop().await;
    receive(&s, "SHOE-43", 1, "20.00", "r1").await;
    // back-orders off (the default): the last pair and one more cannot leave
    let reply = run(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-BUGIS", "to": "LOC-ORCHARD", "lines": [{"sku": "SHOE-43", "quantity": "2"}]}),
        "m1",
    )
    .await;
    let e = refused(&reply, "account.no-negative");
    assert!(
        e.message.contains("LOC-BUGIS") && e.message.contains("SHOE-43"),
        "{}",
        e.message
    );
    back_orders(&s, "LOC-BUGIS", true, "on").await;
    ok(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-BUGIS", "to": "LOC-ORCHARD", "lines": [{"sku": "SHOE-43", "quantity": "2"}]}),
        "m2",
    )
    .await;
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, -1);
}

#[tokio::test]
async fn back_orders_off_while_below_zero() {
    let s = shop().await;
    // LOC-ORCHARD has no back-orders row yet: location.set adds it the first time
    back_orders(&s, "LOC-ORCHARD", true, "on").await;
    ok(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-ORCHARD", "to": "LOC-BUGIS", "lines": [{"sku": "SHOE-44", "quantity": "2"}]}),
        "m1",
    )
    .await;
    let reply = run(
        &s.g,
        "owner",
        "location.set",
        json!({"location": "LOC-ORCHARD", "back_orders": false}),
        "off",
    )
    .await;
    let e = refused(&reply, "location.below-zero");
    assert_eq!(e.facts["location"], "LOC-ORCHARD", "{e:?}");
    assert_eq!(e.facts["sku"], "SHOE-44", "{e:?}");
    assert!(
        e.message.contains("LOC-ORCHARD")
            && e.message.contains("SHOE-44")
            && e.message.contains("-2"),
        "{}",
        e.message
    );
}

// ---------------------------------------------------------------- receive

#[tokio::test]
async fn receive_values_at_the_given_cost() {
    let s = shop().await;
    let first = receive(&s, "SHOE-43", 10, "20.00", "r1").await;
    assert_eq!(first["document"], "GR-000001", "{first}");
    let second = receive(&s, "SHOE-43", 10, "26.00", "r2").await;
    assert_eq!(second["document"], "GR-000002", "{second}");
    assert_eq!(
        line_of(&second, "SHOE-43")["average_minor"],
        2300,
        "{second}"
    );
    assert_eq!(money(&s.db, "INVENTORY").await, 46_000);
    assert_eq!(money(&s.db, "RECEIVED-NOT-BILLED").await, -46_000);
    assert_eq!(valuation(&s.db, "SHOE-43").await, (46_000, Some(2600)));
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 20);
    // the supplier on the boundary's line and on received-not-billed (answer 6)
    let under: Vec<String> = sqlx::query_scalar(
        "select distinct a.code from kernel.balance b \
           join kernel.account a on a.business_id = b.business_id and a.id = b.account_id \
           join kernel.party p on p.business_id = b.business_id and p.id = b.party_id \
          where p.code = 'P-SUPPLY' order by a.code",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(under, ["BND-SUPPLIERS", "RECEIVED-NOT-BILLED"]);
    // the documents are the stock pack's type, posted
    assert_eq!(status(&s.db, "GR-000001").await, "posted");
}

#[tokio::test]
async fn receive_the_same_delivery_note_twice() {
    let s = shop().await;
    let lines = json!([{"sku": "SHOE-43", "quantity": "2", "unit_cost": "20.00"}]);
    ok(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY", "lines": lines, "delivery_ref": "DN-77"}),
        "r1",
    )
    .await;
    let reply = run(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY", "lines": lines, "delivery_ref": "DN-77"}),
        "r2",
    )
    .await;
    let e = refused(&reply, "document.outside-ref-taken");
    assert!(e.message.contains("GR-000001"), "{}", e.message);
    // another supplier's note of the same number is its own
    ok(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-OTHER", "lines": lines, "delivery_ref": "DN-77"}),
        "r3",
    )
    .await;
}

#[tokio::test]
async fn receive_refusals() {
    let s = shop().await;
    let line = |sku: &str, cost: &str| json!([{"sku": sku, "quantity": "1", "unit_cost": cost}]);
    let reply = run(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "BND-ADJUST", "supplier": "P-SUPPLY", "lines": line("SHOE-43", "20.00")}),
        "r1",
    )
    .await;
    let e = refused(&reply, "stock.not-a-location");
    assert!(e.message.contains("BND-ADJUST"), "{}", e.message);
    let reply = run(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY", "lines": line("SHOE-43", "-1.00")}),
        "r2",
    )
    .await;
    refused(&reply, "stock.unit-cost");
    // zero too: a line with no money would leave the valuation behind; the refusal says what to do
    let reply = run(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY", "lines": line("SHOE-43", "0")}),
        "r3",
    )
    .await;
    let e = refused(&reply, "stock.unit-cost");
    assert!(
        e.message.contains("spread the purchase's cost"),
        "{}",
        e.message
    );
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 0);
    let words = invalid(
        &run(
            &s.g,
            "owner",
            "stock.receive",
            json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY", "lines": line("NO-SUCH", "1.00")}),
            "r4",
        )
        .await,
    );
    assert!(words.contains("NO-SUCH"), "{words}");
    let words = invalid(
        &run(
            &s.g,
            "owner",
            "stock.receive",
            json!({"location": "LOC-BUGIS", "supplier": "P-NOBODY", "lines": line("SHOE-43", "1.00")}),
            "r5",
        )
        .await,
    );
    assert!(words.contains("P-NOBODY"), "{words}");
}

#[tokio::test]
async fn stk_019_receipt_covers_units_below_zero() {
    let s = shop().await;
    back_orders(&s, "LOC-BUGIS", true, "on").await;
    receive(&s, "SHOE-43", 2, "20.00", "r1").await;
    // a count recorded at 2 on hand, counted 0; the 2 written off as damaged meanwhile; the post takes 2 more:
    // the business is 2 below zero at the last cost, S$20.00
    let count = ok(
        &s.g,
        "owner",
        "stockcount.open",
        json!({"location": "LOC-BUGIS"}),
        "c1",
    )
    .await;
    let number = text(&count["count"]);
    ok(
        &s.g,
        "owner",
        "stockcount.record",
        json!({"count": number, "lines": [{"sku": "SHOE-43", "counted": "0"}]}),
        "c2",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "stock.adjust",
        json!({"location": "LOC-BUGIS", "reason": "damaged", "lines": [{"sku": "SHOE-43", "quantity": "2"}]}),
        "a1",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "stockcount.post",
        json!({"count": number}),
        "c3",
    )
    .await;
    assert_eq!(business_on_hand(&s.db, "SHOE-43").await, -2);
    assert_eq!(valuation(&s.db, "SHOE-43").await.0, -4_000);
    let cogs = money(&s.db, "COGS").await;
    let received = receive(&s, "SHOE-43", 10, "26.00", "r2").await;
    assert_eq!(
        money(&s.db, "COGS").await - cogs,
        1_200,
        "the cover's share to cost of goods"
    );
    assert_eq!(valuation(&s.db, "SHOE-43").await.0, 20_800);
    assert_eq!(
        line_of(&received, "SHOE-43")["average_minor"],
        2600,
        "{received}"
    );
}

#[tokio::test]
async fn receipt_reversed() {
    let s = shop().await;
    receive(&s, "SHOE-43", 10, "20.00", "r1").await;
    let before = valuation(&s.db, "SHOE-43").await;
    receive(&s, "SHOE-43", 10, "26.00", "r2").await;
    ok(&s.g, "owner", "event.reverse", json!({"event": "r2"}), "x1").await;
    assert_eq!(valuation(&s.db, "SHOE-43").await.0, before.0);
    assert_eq!(status(&s.db, "GR-000002").await, "reversed");
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 10);
}

// ---------------------------------------------------------------- moves and transfers (STK-012, STK-015)

#[tokio::test]
async fn move_between_locations() {
    let s = shop().await;
    receive(&s, "SHOE-43", 10, "20.00", "r1").await;
    let before = valuation(&s.db, "SHOE-43").await;
    let moved = ok(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-BUGIS", "to": "LOC-ORCHARD", "lines": [{"sku": "SHOE-43", "quantity": "4"}]}),
        "m1",
    )
    .await;
    assert!(text(&moved["document"]).starts_with("SM-"), "{moved}");
    assert_eq!(moved["status"], "posted");
    assert_eq!(
        moved["valuations_locked"], 0,
        "the lock is counted in the result: {moved}"
    );
    assert!(
        event_result(&s.db, "m1").await.get("valuation").is_none(),
        "a move locks no valuation"
    );
    assert_eq!(valuation(&s.db, "SHOE-43").await, before);
    assert_eq!(on_hand(&s.db, "LOC-ORCHARD", "SHOE-43").await, 4);
    let reply = run(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-BUGIS", "to": "LOC-BUGIS", "lines": [{"sku": "SHOE-43", "quantity": "1"}]}),
        "m2",
    )
    .await;
    refused(&reply, "stock.same-location");
}

/// Five pairs sent from LOC-BUGIS to LOC-ORCHARD through transit, by `actor`: the transfer's number.
async fn send(s: &Shop, actor: &str, quantity: i64, key: &str) -> String {
    let sent = ok(
        &s.g,
        actor,
        "stock.move",
        json!({"from": "LOC-BUGIS", "to": "LOC-ORCHARD", "by_transit": true,
               "lines": [{"sku": "SHOE-43", "quantity": quantity.to_string()}]}),
        key,
    )
    .await;
    assert_eq!(sent["status"], "in_transit", "{sent}");
    text(&sent["document"])
}

#[tokio::test]
async fn stk_015_transfer_through_transit() {
    let s = shop().await;
    receive(&s, "SHOE-43", 10, "20.00", "r1").await;
    let total = business_on_hand(&s.db, "SHOE-43").await;
    let transfer = send(&s, "owner", 5, "t1").await;
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 5);
    assert_eq!(on_hand(&s.db, "LOC-TRANSIT", "SHOE-43").await, 5);
    assert_eq!(business_on_hand(&s.db, "SHOE-43").await, total);
    let first = ok(
        &s.g,
        "owner",
        "stock.move",
        json!({"of": transfer, "lines": [{"sku": "SHOE-43", "quantity": "3"}]}),
        "t2",
    )
    .await;
    assert_eq!(on_hand(&s.db, "LOC-ORCHARD", "SHOE-43").await, 3);
    assert_eq!(business_on_hand(&s.db, "SHOE-43").await, total);
    assert_eq!(status(&s.db, &transfer).await, "in_transit", "{first}");
    assert_eq!(
        linked(&s.db, &text(&first["document"]), "arrival_of").await,
        std::slice::from_ref(&transfer)
    );
    // the rest, by default all that is left
    ok(&s.g, "owner", "stock.move", json!({"of": transfer}), "t3").await;
    assert_eq!(on_hand(&s.db, "LOC-ORCHARD", "SHOE-43").await, 5);
    assert_eq!(on_hand(&s.db, "LOC-TRANSIT", "SHOE-43").await, 0);
    assert_eq!(business_on_hand(&s.db, "SHOE-43").await, total);
    assert_eq!(status(&s.db, &transfer).await, "arrived");
}

#[tokio::test]
async fn transfer_arrival_beyond_what_is_left() {
    let s = shop().await;
    receive(&s, "SHOE-43", 10, "20.00", "r1").await;
    let transfer = send(&s, "owner", 5, "t1").await;
    ok(
        &s.g,
        "owner",
        "stock.move",
        json!({"of": transfer, "lines": [{"sku": "SHOE-43", "quantity": "3"}]}),
        "t2",
    )
    .await;
    let reply = run(
        &s.g,
        "owner",
        "stock.move",
        json!({"of": transfer, "lines": [{"sku": "SHOE-43", "quantity": "3"}]}),
        "t3",
    )
    .await;
    let e = refused(&reply, "stock.transfer-beyond");
    assert_eq!(e.facts["sku"], "SHOE-43", "{e:?}");
    assert!(
        e.message.contains("SHOE-43") && e.message.contains('2'),
        "{}",
        e.message
    );
}

#[tokio::test]
async fn transfer_lost_in_transit() {
    let s = shop().await;
    receive(&s, "SHOE-43", 10, "20.00", "r1").await;
    let transfer = send(&s, "ana", 5, "t1").await;
    let losses = money(&s.db, "STOCK-LOSSES").await;
    let reply = run(
        &s.g,
        "ana",
        "stock.adjust",
        json!({"location": "LOC-TRANSIT", "reason": "lost", "of": transfer,
               "lines": [{"sku": "SHOE-43", "quantity": "1"}]}),
        "l1",
    )
    .await;
    let number = held(&reply);
    assert_eq!(
        on_hand(&s.db, "LOC-TRANSIT", "SHOE-43").await,
        5,
        "nothing moves while held"
    );
    let done = approve(&s.g, &number, "ok1").await;
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(
        money(&s.db, "STOCK-LOSSES").await - losses,
        2_000,
        "at cost, to stock losses"
    );
    let loss = text(&done.result_value().unwrap()["document"]);
    assert_eq!(
        linked(&s.db, &loss, "loss_of").await,
        std::slice::from_ref(&transfer)
    );
    ok(&s.g, "owner", "stock.move", json!({"of": transfer}), "t2").await;
    assert_eq!(on_hand(&s.db, "LOC-ORCHARD", "SHOE-43").await, 4);
    assert_eq!(status(&s.db, &transfer).await, "arrived");
}

#[tokio::test]
async fn staff_send_through_transit_within_their_scope() {
    let s = shop().await;
    receive(&s, "SHOE-43", 10, "20.00", "r1").await;
    ok(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-BUGIS", "to": "LOC-ORCHARD", "lines": [{"sku": "SHOE-43", "quantity": "3"}]}),
        "m0",
    )
    .await;
    // ana (SHOP-BUGIS) sends to another shop through transit: it lands at LOC-BUGIS's unit
    let transfer = send(&s, "ana", 2, "t1").await;
    // the arrival lands at LOC-ORCHARD's unit: not hers
    forbidden(&run(&s.g, "ana", "stock.move", json!({"of": transfer}), "t2").await);
    // nor may she send from LOC-ORCHARD
    forbidden(
        &run(
            &s.g,
            "ana",
            "stock.move",
            json!({"from": "LOC-ORCHARD", "to": "LOC-BUGIS", "by_transit": true,
                   "lines": [{"sku": "SHOE-43", "quantity": "1"}]}),
            "t3",
        )
        .await,
    );
}

#[tokio::test]
async fn a_transfer_needs_the_transit_location() {
    let s = shop().await;
    receive(&s, "SHOE-43", 10, "20.00", "r1").await;
    ok(
        &s.g,
        "owner",
        "setting.set",
        json!({"code": "stock.transit_location", "value": "LOC-ORCHARD"}),
        "s1",
    )
    .await;
    let reply = run(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-BUGIS", "to": "LOC-ORCHARD", "by_transit": true,
               "lines": [{"sku": "SHOE-43", "quantity": "1"}]}),
        "t1",
    )
    .await;
    let e = refused(&reply, "stock.no-transit");
    assert!(
        e.message.contains("stock.transit_location") && e.message.contains("LOC-ORCHARD"),
        "{}",
        e.message
    );
}

// ---------------------------------------------------------------- adjustments

#[tokio::test]
async fn adjust_damaged_valued_at_cost_to_losses() {
    let s = shop().await;
    receive(&s, "SHOE-43", 10, "20.00", "r1").await;
    receive(&s, "SHOE-43", 10, "26.00", "r2").await;
    let cogs = money(&s.db, "COGS").await;
    let done = ok(
        &s.g,
        "owner",
        "stock.adjust",
        json!({"location": "LOC-BUGIS", "reason": "damaged", "lines": [{"sku": "SHOE-43", "quantity": "1"}]}),
        "a1",
    )
    .await;
    assert!(text(&done["document"]).starts_with("SA-"), "{done}");
    assert_eq!(line_of(&done, "SHOE-43")["value_minor"], 2300, "{done}");
    assert_eq!(money(&s.db, "INVENTORY").await, 46_000 - 2_300);
    assert_eq!(money(&s.db, "STOCK-LOSSES").await, 2_300);
    assert_eq!(money(&s.db, "COGS").await, cogs, "not cost of goods");
    assert_eq!(on_hand(&s.db, "BND-ADJUST", "SHOE-43").await, 1);
}

#[tokio::test]
async fn adjust_found_valued_at_the_average() {
    let s = shop().await;
    receive(&s, "SHOE-43", 10, "20.00", "r1").await;
    receive(&s, "SHOE-43", 10, "26.00", "r2").await;
    let done = ok(
        &s.g,
        "owner",
        "stock.adjust",
        json!({"location": "LOC-BUGIS", "reason": "found", "lines": [{"sku": "SHOE-43", "quantity": "2"}]}),
        "a1",
    )
    .await;
    assert_eq!(line_of(&done, "SHOE-43")["value_minor"], 4600, "{done}");
    assert_eq!(
        valuation(&s.db, "SHOE-43").await,
        (50_600, Some(2600)),
        "the last receipt's cost unchanged"
    );
    assert_eq!(money(&s.db, "STOCK-LOSSES").await, -4_600);
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 22);
}

#[tokio::test]
async fn adjust_found_never_received() {
    let s = shop().await;
    // BAG-1 has a valuation row through SHOE-43's receipt? No: it was never received at all
    receive(&s, "SHOE-43", 1, "20.00", "r1").await;
    let words = invalid(
        &run(
            &s.g,
            "owner",
            "stock.adjust",
            json!({"location": "LOC-BUGIS", "reason": "found", "lines": [{"sku": "BAG-1", "quantity": "1"}]}),
            "a1",
        )
        .await,
    );
    assert!(words.contains("BAG-1"), "{words}");
}

#[tokio::test]
async fn adjust_beyond_on_hand() {
    let s = shop().await;
    back_orders(&s, "LOC-BUGIS", true, "on").await;
    receive(&s, "SHOE-43", 1, "20.00", "r1").await;
    let reply = run(
        &s.g,
        "owner",
        "stock.adjust",
        json!({"location": "LOC-BUGIS", "reason": "lost", "lines": [{"sku": "SHOE-43", "quantity": "2"}]}),
        "a1",
    )
    .await;
    let e = refused(&reply, "stock.beyond-on-hand");
    assert!(e.message.contains("SHOE-43"), "{}", e.message);
}

#[tokio::test]
async fn adjust_by_staff_is_held() {
    let s = shop().await;
    receive(&s, "SHOE-43", 10, "20.00", "r1").await;
    let reply = run(
        &s.g,
        "ana",
        "stock.adjust",
        json!({"location": "LOC-BUGIS", "reason": "damaged", "lines": [{"sku": "SHOE-43", "quantity": "1"}]}),
        "a1",
    )
    .await;
    let number = held(&reply);
    // a dearer receipt before the approval: the loss is at the average when approved
    receive(&s, "SHOE-43", 10, "26.00", "r2").await;
    let done = approve(&s.g, &number, "ok1").await;
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(
        line_of(done.result_value().unwrap(), "SHOE-43")["value_minor"],
        2300
    );
    assert_eq!(money(&s.db, "STOCK-LOSSES").await, 2_300);
}

// ---------------------------------------------------------------- counts (STK-004, STK-016)

async fn open_count(s: &Shop, actor: &str, key: &str) -> String {
    let opened = ok(
        &s.g,
        actor,
        "stockcount.open",
        json!({"location": "LOC-BUGIS"}),
        key,
    )
    .await;
    assert_eq!(opened["status"], "open", "{opened}");
    let number = text(&opened["count"]);
    assert!(number.starts_with("SC-"), "{opened}");
    number
}

async fn record(s: &Shop, actor: &str, count: &str, sku: &str, counted: i64, key: &str) -> Value {
    ok(
        &s.g,
        actor,
        "stockcount.record",
        json!({"count": count, "lines": [{"sku": sku, "counted": counted.to_string()}]}),
        key,
    )
    .await
}

#[tokio::test]
async fn stk_004_count_finds_one_missing() {
    let s = shop().await;
    receive(&s, "SHOE-43", 3, "20.00", "r1").await;
    let count = open_count(&s, "ana", "c1").await;
    let recorded = record(&s, "ana", &count, "SHOE-43", 2, "c2").await;
    assert_eq!(
        line_of(&recorded, "SHOE-43")["on_hand"],
        "3.0000",
        "{recorded}"
    );
    let number = held(
        &run(
            &s.g,
            "ana",
            "stockcount.post",
            json!({"count": count}),
            "c3",
        )
        .await,
    );
    assert_eq!(status(&s.db, &count).await, "open", "held: still open");
    // the average moves before the approval: S$(60 + 120) / 6 = S$30.00
    receive(&s, "SHOE-43", 3, "40.00", "r2").await;
    let done = approve(&s.g, &number, "ok1").await;
    assert!(done.is_ok(), "{done:?}");
    let posted = done.result_value().unwrap();
    let adjustment = text(&posted["adjustment"]);
    assert!(adjustment.starts_with("SA-"), "{posted}");
    assert_eq!(
        line_of(posted, "SHOE-43")["difference"],
        "-1.0000",
        "{posted}"
    );
    assert_eq!(line_of(posted, "SHOE-43")["value_minor"], 3000, "{posted}");
    assert_eq!(
        linked(&s.db, &adjustment, "counted_by").await,
        std::slice::from_ref(&count)
    );
    assert_eq!(status(&s.db, &count).await, "posted");
    assert_eq!(money(&s.db, "STOCK-LOSSES").await, 3_000);
}

#[tokio::test]
async fn stk_016_difference_ignores_what_moved_between() {
    let s = shop().await;
    receive(&s, "SHOE-43", 4, "20.00", "r1").await;
    let count = open_count(&s, "owner", "c1").await;
    // 9:00 counted 3 of 4
    record(&s, "owner", &count, "SHOE-43", 3, "c2").await;
    // 10:00 one moves out
    ok(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-BUGIS", "to": "LOC-ORCHARD", "lines": [{"sku": "SHOE-43", "quantity": "1"}]}),
        "m1",
    )
    .await;
    // 11:00 the post: 3 - 4 = -1, not 3 - 3 = 0
    let posted = ok(
        &s.g,
        "owner",
        "stockcount.post",
        json!({"count": count}),
        "c3",
    )
    .await;
    assert_eq!(
        line_of(&posted, "SHOE-43")["difference"],
        "-1.0000",
        "{posted}"
    );
    assert_eq!(on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await, 2);
}

#[tokio::test]
async fn count_recorded_twice_takes_the_latest() {
    let s = shop().await;
    receive(&s, "SHOE-43", 4, "20.00", "r1").await;
    let count = open_count(&s, "owner", "c1").await;
    record(&s, "owner", &count, "SHOE-43", 1, "c2").await;
    record(&s, "owner", &count, "SHOE-43", 3, "c3").await;
    let kept: i64 = sqlx::query_scalar("select count(*) from mod_stock.count_line")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    assert_eq!(kept, 2, "both lines kept");
    let posted = ok(
        &s.g,
        "owner",
        "stockcount.post",
        json!({"count": count}),
        "c4",
    )
    .await;
    assert_eq!(
        line_of(&posted, "SHOE-43")["difference"],
        "-1.0000",
        "{posted}"
    );
}

#[tokio::test]
async fn count_one_open_per_location() {
    let s = shop().await;
    let count = open_count(&s, "owner", "c1").await;
    let reply = run(
        &s.g,
        "owner",
        "stockcount.open",
        json!({"location": "LOC-BUGIS"}),
        "c2",
    )
    .await;
    let e = refused(&reply, "stockcount.open-already");
    assert!(e.message.contains(&count), "{}", e.message);
    // another location's is its own
    ok(
        &s.g,
        "owner",
        "stockcount.open",
        json!({"location": "LOC-ORCHARD"}),
        "c3",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "stockcount.cancel",
        json!({"count": "c3"}),
        "c4",
    )
    .await;
    // two opens at once, on two connections (through the gate one business's commands never run at once): the index
    // keeps one
    let business: String = sqlx::query_scalar("select id::text from foundation.business")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    for round in 0..10 {
        let open = |n: u32| {
            module_call(
                &s.db.app,
                &business,
                "select mod_stock.count_open($1)",
                json!({"location": "LOC-ORCHARD"}),
                format!("open-{round}-{n}"),
            )
        };
        let (one, two) = tokio::join!(open(1), open(2));
        assert!(
            one.is_ok() != two.is_ok(),
            "round {round}: one opens: {one:?} {two:?}"
        );
        let refused = one.err().or(two.err()).unwrap();
        assert!(
            refused.contains("is being counted already"),
            "round {round}: {refused}"
        );
        let open: Vec<String> = sqlx::query_scalar(
            "select d.number from mod_stock.count c join kernel.document d on d.business_id = c.business_id                and d.id = c.document_id where c.status = 'open' and d.number <> $1",
        )
        .bind(&count)
        .fetch_all(&s.db.owner)
        .await
        .unwrap();
        assert_eq!(open.len(), 1, "round {round}: {open:?}");
        ok(
            &s.g,
            "owner",
            "stockcount.cancel",
            json!({"count": open[0]}),
            &format!("x-{round}"),
        )
        .await;
    }
}

#[tokio::test]
async fn count_posted_twice() {
    let s = shop().await;
    receive(&s, "SHOE-43", 4, "20.00", "r1").await;
    let count = open_count(&s, "ana", "c1").await;
    record(&s, "ana", &count, "SHOE-43", 3, "c2").await;
    let first = held(
        &run(
            &s.g,
            "ana",
            "stockcount.post",
            json!({"count": count}),
            "c3",
        )
        .await,
    );
    let second = held(
        &run(
            &s.g,
            "ana",
            "stockcount.post",
            json!({"count": count}),
            "c4",
        )
        .await,
    );
    assert!(approve(&s.g, &first, "ok1").await.is_ok());
    let again = approve(&s.g, &second, "ok2").await;
    let e = refused(&again, "stock.document-status");
    assert!(
        e.message.contains(&count) && e.message.contains("posted"),
        "{}",
        e.message
    );
    assert_eq!(money(&s.db, "STOCK-LOSSES").await, 2_000, "posted once");
}

#[tokio::test]
async fn count_cancelled() {
    let s = shop().await;
    receive(&s, "SHOE-43", 4, "20.00", "r1").await;
    let count = open_count(&s, "owner", "c1").await;
    let done = ok(
        &s.g,
        "owner",
        "stockcount.cancel",
        json!({"count": count}),
        "c2",
    )
    .await;
    assert_eq!(done["status"], "cancelled", "{done}");
    assert_eq!(status(&s.db, &count).await, "cancelled");
    let reply = run(
        &s.g,
        "owner",
        "stockcount.record",
        json!({"count": count, "lines": [{"sku": "SHOE-43", "counted": "1"}]}),
        "c3",
    )
    .await;
    refused(&reply, "stock.document-status");
    refused(
        &run(
            &s.g,
            "owner",
            "stockcount.post",
            json!({"count": count}),
            "c4",
        )
        .await,
        "stock.document-status",
    );
    // the location may be counted again
    open_count(&s, "owner", "c5").await;
}

#[tokio::test]
async fn count_with_no_difference() {
    let s = shop().await;
    receive(&s, "SHOE-43", 4, "20.00", "r1").await;
    let count = open_count(&s, "owner", "c1").await;
    record(&s, "owner", &count, "SHOE-43", 4, "c2").await;
    let posted = ok(
        &s.g,
        "owner",
        "stockcount.post",
        json!({"count": count}),
        "c3",
    )
    .await;
    assert!(posted["adjustment"].is_null(), "{posted}");
    assert_eq!(posted["valuations_locked"], 0, "{posted}");
    assert_eq!(status(&s.db, &count).await, "posted");
    assert!(
        event_result(&s.db, "c3").await.get("valuation").is_none(),
        "no valuation locked"
    );
    assert_eq!(money(&s.db, "STOCK-LOSSES").await, 0);
}

#[tokio::test]
async fn count_and_transfer_named_by_number_or_key() {
    let s = shop().await;
    receive(&s, "SHOE-43", 10, "20.00", "r1").await;
    open_count(&s, "owner", "open-bugis").await;
    // by the key of the command that opened it, as the world names it
    let recorded = record(&s, "owner", "open-bugis", "SHOE-43", 9, "c2").await;
    assert!(text(&recorded["count"]).starts_with("SC-"), "{recorded}");
    send(&s, "owner", 2, "send-1").await;
    ok(&s.g, "owner", "stock.move", json!({"of": "send-1"}), "t2").await;
    assert_eq!(on_hand(&s.db, "LOC-ORCHARD", "SHOE-43").await, 2);
    let words = invalid(
        &run(
            &s.g,
            "owner",
            "stockcount.post",
            json!({"count": "SC-999999"}),
            "c3",
        )
        .await,
    );
    assert!(words.contains("SC-999999"), "{words}");
    let words = invalid(
        &run(
            &s.g,
            "owner",
            "stock.move",
            json!({"of": "no-such-key"}),
            "t3",
        )
        .await,
    );
    assert!(words.contains("no-such-key"), "{words}");
}

// ---------------------------------------------------------------- step 0 of the lock order, on two connections

/// A connection of the service's role in the business, as a command's transaction is, with a command named.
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

/// One module function and the event, committed: `Ok` recorded, `Err` refused (the SQL state and words).
async fn module_call(
    pool: &PgPool,
    business: &str,
    sql: &'static str,
    m: Value,
    key: String,
) -> Result<(), String> {
    let mut tx = command_tx(pool, business).await;
    let outcome = async {
        sqlx::query(sql).bind(&m).execute(&mut *tx).await?;
        sqlx::query("select kernel.append_event($1)")
            .bind(
                json!({"command": "stock.test", "inputs": m, "result": {}, "actor": "owner",
                         "idempotency_key": key, "correlation_id": key}),
            )
            .execute(&mut *tx)
            .await?;
        Ok::<_, sqlx::Error>(())
    }
    .await;
    match outcome {
        Ok(()) => tx.commit().await.map_err(|e| e.to_string()),
        Err(error) => {
            let words = error.to_string();
            tx.rollback().await.ok();
            Err(words)
        }
    }
}

#[tokio::test]
async fn step_zero_holds_on_two_connections() {
    let s = shop().await;
    receive(&s, "SHOE-43", 1000, "20.00", "r1").await;
    let business: String = sqlx::query_scalar("select id::text from foundation.business")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    let pool = s.db.app.clone();
    for round in 0..200 {
        // an arrival of the two sent against a loss of one, of the same transfer: one of the two passes (an arrival of
        // "all that is left" after the loss would be right to pass too)
        let transfer = send(&s, "owner", 2, &format!("t-{round}")).await;
        let arrive = module_call(
            &pool,
            &business,
            "select mod_stock.transfer_arrive($1)",
            json!({"of": transfer, "lines": [{"sku": "SHOE-43", "quantity": "2"}]}),
            format!("arrive-{round}"),
        );
        let lose = module_call(
            &pool,
            &business,
            "select mod_stock.transfer_loss($1)",
            json!({"of": transfer, "location": "LOC-TRANSIT", "lines": [{"sku": "SHOE-43", "quantity": "1"}]}),
            format!("lose-{round}"),
        );
        let (a, l) = tokio::join!(arrive, lose);
        for outcome in [&a, &l] {
            if let Err(words) = outcome {
                assert!(!words.contains("deadlock"), "round {round}: {words}");
                // refused by the module under the transfer's lock, not by a kernel lock it met later
                assert!(
                    words.contains("is left in transit") || words.contains(", not in_transit"),
                    "round {round}: {words}"
                );
            }
        }
        let left: String = sqlx::query_scalar(
            "select (sum(t.sent - t.arrived - t.lost))::text from mod_stock.transfer_line t \
               join kernel.document d on d.business_id = t.business_id and d.id = t.document_id where d.number = $1",
        )
        .bind(&transfer)
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
        assert!(
            a.is_ok() != l.is_ok(),
            "round {round}: exactly one passes: {a:?} {l:?}"
        );
        assert_eq!(
            left.parse::<f64>().unwrap(),
            if a.is_ok() { 0.0 } else { 1.0 },
            "round {round}"
        );
        // a count's post against its cancel: one passes, and the status says which
        let count = open_count(&s, "owner", &format!("c-{round}")).await;
        let have = on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await;
        record(
            &s,
            "owner",
            &count,
            "SHOE-43",
            have - 1,
            &format!("cr-{round}"),
        )
        .await;
        let post = module_call(
            &pool,
            &business,
            "select mod_stock.count_post($1)",
            json!({"count": count}),
            format!("post-{round}"),
        );
        let cancel = module_call(
            &pool,
            &business,
            "select mod_stock.count_cancel($1)",
            json!({"count": count}),
            format!("cancel-{round}"),
        );
        let (p, c) = tokio::join!(post, cancel);
        for outcome in [&p, &c] {
            if let Err(words) = outcome {
                assert!(!words.contains("deadlock"), "round {round}: {words}");
                // refused under the count's lock (step 0): the count is no longer open
                assert!(words.contains(", not open"), "round {round}: {words}");
            }
        }
        assert!(
            p.is_ok() != c.is_ok(),
            "round {round}: exactly one passes: {p:?} {c:?}"
        );
        let expected = if p.is_ok() { "posted" } else { "cancelled" };
        assert_eq!(status(&s.db, &count).await, expected, "round {round}");
    }
}

// ---------------------------------------------------------------- reorder (STK-017)

async fn reorder_point(s: &Shop, min: &str, target: &str) {
    ok(
        &s.g,
        "owner",
        "reorder.set",
        json!({"sku": "SHOE-43", "location": "LOC-BUGIS", "min_qty": min, "target_qty": target}),
        &format!("rp-{min}-{target}"),
    )
    .await;
}

async fn lose(s: &Shop, quantity: i64, key: &str) {
    ok(
        &s.g,
        "owner",
        "stock.adjust",
        json!({"location": "LOC-BUGIS", "reason": "damaged",
               "lines": [{"sku": "SHOE-43", "quantity": quantity.to_string()}]}),
        key,
    )
    .await;
}

async fn job(s: &Shop, kind: &str) -> Value {
    match s.g.run_job(kind, "test").await.unwrap() {
        JobRun::Ran {
            status, outcome, ..
        } => {
            assert_eq!(status, "done", "{kind}: {outcome}");
            outcome
        }
        other => panic!("{kind}: {other:?}"),
    }
}

/// The reorder tasks: (open, closed).
async fn tasks(db: &TestDb) -> (i64, i64) {
    let row = sqlx::query(
        "select count(*) filter (where status = 'open'), count(*) filter (where status = 'closed') \
           from control.task where kind = 'reorder'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    (row.get(0), row.get(1))
}

#[tokio::test]
async fn stk_017_one_open_task() {
    let s = shop().await;
    receive(&s, "SHOE-43", 8, "20.00", "r1").await;
    reorder_point(&s, "5", "10").await;
    job(&s, "stock.low").await;
    assert_eq!(tasks(&s.db).await, (0, 0));
    lose(&s, 4, "a1").await; // 4
    job(&s, "stock.low").await;
    assert_eq!(tasks(&s.db).await, (1, 0));
    let sentence: String =
        sqlx::query_scalar("select sentence from control.task where kind = 'reorder'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert!(
        sentence.contains("SHOE-43") && sentence.contains("LOC-BUGIS"),
        "{sentence}"
    );
    lose(&s, 1, "a2").await; // 3, the same week
    job(&s, "stock.low").await;
    assert_eq!(tasks(&s.db).await, (1, 0), "one open task, not two");
    receive(&s, "SHOE-43", 5, "20.00", "r2").await; // 8
    job(&s, "stock.low").await;
    assert_eq!(tasks(&s.db).await, (0, 1), "the stock came back: closed");
    lose(&s, 4, "a3").await; // 4
    job(&s, "stock.low").await;
    assert_eq!(tasks(&s.db).await, (1, 1), "a new one");
}

#[tokio::test]
async fn reorder_task_the_feed_and_the_night_at_once() {
    let s = shop().await;
    receive(&s, "SHOE-43", 8, "20.00", "r1").await;
    reorder_point(&s, "5", "10").await;
    lose(&s, 4, "a1").await;
    // two workers, each with its own connections
    let (one, two) = (own_gate(&s.db).await, own_gate(&s.db).await);
    let (feed, night) = tokio::join!(
        one.run_job("stock.low", "w1"),
        two.run_job("stock.reorder-night", "w2")
    );
    for run in [feed, night] {
        assert!(
            matches!(run, Ok(JobRun::Ran { ref status, .. }) if status == "done"),
            "{run:?}"
        );
    }
    assert_eq!(tasks(&s.db).await, (1, 0));
    // the nightly check alone, again: still one
    job(&s, "stock.reorder-night").await;
    assert_eq!(tasks(&s.db).await, (1, 0));
    // two openings at once, on two connections: the index keeps one, and the loser is told it is open already
    let business: String = sqlx::query_scalar("select id::text from foundation.business")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    for round in 0..10 {
        let task: String = sqlx::query_scalar(
            "select id::text from control.task where kind = 'reorder' and status = 'open'",
        )
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
        ok(
            &s.g,
            "owner",
            "task.close",
            json!({"task": task, "note": "ordered"}),
            &format!("close-{round}"),
        )
        .await;
        let flag = |n: u32| {
            module_call(
                &s.db.app,
                &business,
                "select mod_stock.reorder_flag($1)",
                json!({"sku": "SHOE-43", "location": "LOC-BUGIS"}),
                format!("flag-{round}-{n}"),
            )
        };
        let (one, two) = tokio::join!(flag(1), flag(2));
        assert!(one.is_ok() && two.is_ok(), "round {round}: {one:?} {two:?}");
        assert_eq!(
            tasks(&s.db).await,
            (1, round + 1),
            "round {round}: one open"
        );
    }
}

#[tokio::test]
async fn reorder_consumer_repeats_nothing_after_a_crash() {
    let s = shop().await;
    receive(&s, "SHOE-43", 8, "20.00", "r1").await;
    reorder_point(&s, "5", "10").await;
    job(&s, "stock.low").await;
    lose(&s, 4, "a1").await;
    // the consumer cannot act: its run fails, and the cursor stays before the event
    let removed = sqlx::query(
        "delete from control.permission where role_code = 'job' and resource = 'command:reorder.flag' \
         returning business_id, role_code, resource, scope_kind",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(removed.len(), 1);
    // a worker started now reads the job's grants as they are
    let failed = own_gate(&s.db)
        .await
        .run_job("stock.low", "test")
        .await
        .unwrap();
    assert!(
        matches!(failed, JobRun::Ran { ref status, .. } if status == "failed"),
        "{failed:?}"
    );
    assert_eq!(tasks(&s.db).await, (0, 0));
    let seq: i64 = sqlx::query_scalar("select seq from kernel.event where idempotency_key = 'a1'")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    let cursor = s.g.feed_cursor("stock.low").await.unwrap();
    assert!(
        cursor < seq,
        "the cursor stays before the event not acted on: {cursor} < {seq}"
    );
    sqlx::query(
        "insert into control.permission (business_id, role_code, resource, scope_kind) \
         select id, 'job', 'command:reorder.flag', 'all' from foundation.business",
    )
    .execute(&s.db.owner)
    .await
    .unwrap();
    // an action done and the cursor not moved (a crash between them): the consumer's own key, done by hand
    let s = Shop {
        g: own_gate(&s.db).await,
        db: s.db,
    };
    s.g.feed_command(
        "stock.low",
        seq,
        0,
        "reorder.flag",
        json!({"sku": "SHOE-43", "location": "LOC-BUGIS"}),
    )
    .await
    .unwrap();
    assert_eq!(tasks(&s.db).await, (1, 0));
    // run again: the same event, the same key, the same task; no second
    job(&s, "stock.low").await;
    assert_eq!(tasks(&s.db).await, (1, 0));
    let flags: i64 =
        sqlx::query_scalar("select count(*) from kernel.event where command = 'reorder.flag'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(flags, 1, "a replay records nothing");
}

#[tokio::test]
async fn stock_low_read() {
    let s = shop().await;
    receive(&s, "SHOE-43", 8, "20.00", "r1").await;
    reorder_point(&s, "5", "10").await;
    ok(
        &s.g,
        "owner",
        "reorder.set",
        json!({"sku": "SHOE-43", "location": "LOC-ORCHARD", "min_qty": "2", "target_qty": "4"}),
        "rp-o",
    )
    .await;
    // 4 to transit for LOC-ORCHARD: BUGIS 4 (below 5), ORCHARD 0 with 4 on the way (below 2)
    send(&s, "owner", 4, "t1").await;
    let read = |actor: &'static str, inputs: Value| {
        let g = &s.g;
        async move {
            let inputs: Map<String, Value> = inputs.as_object().cloned().unwrap_or_default();
            g.read_as(&who(actor), "stock.low", &inputs).await
        }
    };
    let all = read("owner", json!({})).await;
    let rows = all.result_value().unwrap()["rows"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(rows.len(), 2, "{rows:?}");
    let bugis = rows.iter().find(|r| r["location"] == "LOC-BUGIS").unwrap();
    assert_eq!(bugis["on_hand"], "4.0000");
    assert_eq!(bugis["min_qty"], "5.0000");
    assert_eq!(bugis["target_qty"], "10.0000");
    let orchard = rows
        .iter()
        .find(|r| r["location"] == "LOC-ORCHARD")
        .unwrap();
    assert_eq!(orchard["in_transit"], "4.0000", "{orchard}");
    // staff see their own location only
    let hers = read("ana", json!({})).await;
    let rows = hers.result_value().unwrap()["rows"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        rows.iter().all(|r| r["location"] == "LOC-BUGIS") && rows.len() == 1,
        "{rows:?}"
    );
    // one location asked for
    let one = read("owner", json!({"location": "LOC-ORCHARD"})).await;
    assert_eq!(
        one.result_value().unwrap()["rows"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

// ---------------------------------------------------------------- the module's tables and its pack

#[tokio::test]
async fn ledger_app_writes_no_mod_stock_table() {
    let s = shop().await;
    receive(&s, "SHOE-43", 4, "20.00", "r1").await;
    open_count(&s, "owner", "c1").await;
    let error = sqlx::query(
        "insert into mod_stock.count_line (business_id, document_id, variant_id, counted, on_hand_at_record, \
                                           recorded_event_id) \
         select c.business_id, c.document_id, v.id, 1, 1, c.created_event_id from mod_stock.count c, kernel.item_variant v",
    )
    .execute(&s.db.app)
    .await
    .unwrap_err();
    assert!(error.to_string().contains("permission denied"), "{error}");
}

#[tokio::test]
async fn the_stock_pack_stays_while_the_business_holds_stock_work() {
    let s = shop().await;
    receive(&s, "SHOE-43", 4, "20.00", "r1").await;
    open_count(&s, "owner", "c1").await;
    let inst = installer(&s.db).await;
    let outcome = remove(&inst, "stock", None).await;
    let said = format!("{outcome:?}");
    assert!(!matches!(outcome, Outcome::Removed { .. }), "{said}");
    assert!(
        said.contains("open count") && said.contains("SC-000001"),
        "{said}"
    );
}

/// As the database's administrator, with every check off for one transaction: every entry so far moved back some days,
/// so a test has more than one day of movements (a stock command posts at now, and takes no date: a receipt dated back
/// would pass the running average by).
async fn back_a_day(db: &TestDb) {
    back_days(db, 1).await;
}

async fn back_days(db: &TestDb, days: i32) {
    let values = db.env(Role::Admin);
    let settings = ledger_kernel::Settings::from_lookup(Role::Admin, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap();
    let admin = ledger_kernel::connect(&settings, 1).await.unwrap();
    let mut tx = admin.begin().await.unwrap();
    sqlx::query("set local session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("update kernel.entry set effective_at = effective_at - $1 * interval '1 day'")
        .bind(days)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    admin.close().await;
}

/// The stock pack's saved report `stock-on-hand` for a period: each row's `on_hand_end` by location and SKU. Every row is a
/// place of the shop: a boundary's, whose lines the measures leave out, stands in no row (M8).
async fn on_hand_report(
    s: &Shop,
    period: &str,
) -> std::collections::BTreeMap<(String, String), String> {
    let mut inputs = Map::new();
    inputs.insert("code".into(), json!("stock-on-hand"));
    inputs.insert("period".into(), json!(period));
    let reply = s.g.read_as(&who("owner"), "report.run", &inputs).await;
    assert!(reply.is_ok(), "{period}: {reply:?}");
    let answer = reply.result_value().unwrap();
    let mut rows = std::collections::BTreeMap::new();
    for row in answer["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
    {
        let key = (
            row["account"].as_str().unwrap_or_default().to_string(),
            row["item"].as_str().unwrap_or_default().to_string(),
        );
        assert!(
            key.0.starts_with("LOC-"),
            "{period}: a row that is no place of the shop: {answer}"
        );
        let there = row["on_hand_end"]
            .as_str()
            .unwrap_or_else(|| panic!("{period}: a place's row is empty: {answer}"));
        rows.insert(key, there.to_string());
    }
    rows
}

/// Stock on hand as of a day (answer 9, changed; answer 10): the pack's measures (`on_hand_start` before the period,
/// `on_hand_change` in it, both of the quantity accounts, which are the locations) and its saved report, grouped by
/// location and SKU. Day 1 receives at two shops; day 2 moves three pairs between them and writes one off:
///
/// | location    | SKU     | day 1 | day 2 | how                                  |
/// |-------------|---------|-------|-------|--------------------------------------|
/// | LOC-BUGIS   | SHOE-43 | 10    | 7     | received 10; 3 moved to Orchard      |
/// | LOC-BUGIS   | SHOE-44 | 6     | 5     | received 6; 1 damaged                |
/// | LOC-ORCHARD | SHOE-43 | 4     | 7     | received 4; 3 came from Bugis        |
#[tokio::test]
async fn stock_on_hand_as_of_a_day() {
    let s = shop().await;
    receive(&s, "SHOE-43", 10, "20.00", "d1-bugis-43").await;
    receive(&s, "SHOE-44", 6, "30.00", "d1-bugis-44").await;
    ok(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-ORCHARD", "supplier": "P-SUPPLY",
               "lines": [{"sku": "SHOE-43", "quantity": "4", "unit_cost": "20.00"}]}),
        "d1-orchard-43",
    )
    .await;
    back_a_day(&s.db).await;
    ok(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-BUGIS", "to": "LOC-ORCHARD", "lines": [{"sku": "SHOE-43", "quantity": "3"}]}),
        "d2-move",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "stock.adjust",
        json!({"location": "LOC-BUGIS", "reason": "damaged", "lines": [{"sku": "SHOE-44", "quantity": "1"}]}),
        "d2-damaged",
    )
    .await;
    let (day1, day2): (String, String) = sqlx::query_as(
        "select ((now() at time zone 'Asia/Singapore')::date - 1)::text, \
                (now() at time zone 'Asia/Singapore')::date::text",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    let table =
        |rows: &[(&str, &str, &str)]| -> std::collections::BTreeMap<(String, String), String> {
            rows.iter()
                .map(|(l, sku, n)| ((l.to_string(), sku.to_string()), n.to_string()))
                .collect()
        };
    let first = table(&[
        ("LOC-BUGIS", "SHOE-43", "10"),
        ("LOC-BUGIS", "SHOE-44", "6"),
        ("LOC-ORCHARD", "SHOE-43", "4"),
    ]);
    let second = table(&[
        ("LOC-BUGIS", "SHOE-43", "7"),
        ("LOC-BUGIS", "SHOE-44", "5"),
        ("LOC-ORCHARD", "SHOE-43", "7"),
    ]);
    // both days in the period: nothing before it, everything in it
    assert_eq!(
        on_hand_report(&s, &format!("{day1}..{day2}")).await,
        second,
        "as of day 2, from day 1"
    );
    // as of day 1: the second day's movements left out
    assert_eq!(on_hand_report(&s, &day1).await, first, "as of day 1");
    // a period after the first day: day 1 before it (on_hand_start), day 2 in it (on_hand_change)
    assert_eq!(
        on_hand_report(&s, &day2).await,
        second,
        "as of day 2, day 1 before the period"
    );
}

/// Whoever asks, the report of stock and `balance.list` say the same of every place they see (M8), whatever moved it: an
/// opening for two shops, goods sent from one to the other, at once or on their way. The two places in sight of one manager
/// are their own alone.
#[tokio::test]
async fn a_shop_s_manager_reads_the_stock_that_is_there() {
    let s = shop().await;
    opening_accounts(&s).await;
    for (code, unit) in [("ben", "SHOP-BUGIS"), ("mia", "SHOP-ORCHARD")] {
        ok(
            &s.g,
            "owner",
            "actor.add",
            json!({"code": code, "kind": "person"}),
            &format!("a-{code}"),
        )
        .await;
        ok(
            &s.g,
            "owner",
            "role.grant",
            json!({"actor": code, "role": "manager", "units": [unit]}),
            &format!("g-{code}"),
        )
        .await;
    }
    let steps = [
        (
            "stock.open",
            opened(&[
                ("LOC-BUGIS", "SHOE-43", "10", "46.00"),
                ("LOC-ORCHARD", "SHOE-43", "6", "46.00"),
            ]),
            [10, 6, 0],
        ),
        (
            "stock.move",
            json!({"from": "LOC-BUGIS", "to": "LOC-ORCHARD", "lines": [{"sku": "SHOE-43", "quantity": "3"}]}),
            [7, 9, 0],
        ),
        (
            "stock.move",
            json!({"from": "LOC-BUGIS", "to": "LOC-ORCHARD", "by_transit": true,
                   "lines": [{"sku": "SHOE-43", "quantity": "1"}]}),
            [6, 9, 1],
        ),
    ];
    for (n, (command, inputs, there)) in steps.into_iter().enumerate() {
        ok(&s.g, "owner", command, inputs, &format!("step-{n}")).await;
        let [bugis, orchard, transit] = there;
        for (reader, sees) in [
            (
                "owner",
                vec![
                    ("LOC-BUGIS", bugis),
                    ("LOC-ORCHARD", orchard),
                    ("LOC-TRANSIT", transit),
                ],
            ),
            ("ben", vec![("LOC-BUGIS", bugis)]),
            ("mia", vec![("LOC-ORCHARD", orchard)]),
        ] {
            let mut sees: Vec<(String, i64)> = sees
                .into_iter()
                .filter(|(_, n)| *n != 0)
                .map(|(place, n)| (place.to_string(), n))
                .collect();
            sees.sort();
            for (read, inputs, rows, value) in [
                (
                    "report.run",
                    json!({"code": "stock-on-hand"}),
                    "rows",
                    "on_hand_end",
                ),
                ("balance.list", json!({}), "balances", "quantity"),
            ] {
                let reply =
                    s.g.read_as(&who(reader), read, inputs.as_object().unwrap())
                        .await;
                assert!(reply.is_ok(), "{reader} {read}: {reply:?}");
                let answer = reply.result_value().unwrap();
                let mut said: Vec<(String, i64)> = answer[rows]
                    .as_array()
                    .unwrap_or_else(|| panic!("{read}: {answer}"))
                    .iter()
                    .filter_map(|row| {
                        let place = row["account"]
                            .as_str()
                            .filter(|code| code.starts_with("LOC-"))?;
                        let there = row[value].as_str()?.parse::<f64>().ok()?;
                        Some((place.to_string(), there as i64))
                    })
                    .filter(|(_, n)| *n != 0)
                    .collect();
                said.sort();
                assert_eq!(said, sees, "{command} {n}: {reader}'s {read}: {answer}");
            }
        }
    }
}

// ---------------------------------------------------------------- the stock of the first day (stock.open)

async fn opening_accounts(s: &Shop) {
    for (code, kind) in [("BND-OPENING", "boundary"), ("OPENING", "money")] {
        let mut inputs = json!({"code": code, "name": code, "kind": kind, "allow_negative": true});
        if kind == "money" {
            inputs["currency"] = json!("SGD");
        }
        ok(&s.g, "owner", "account.add", inputs, &format!("o-{code}")).await;
    }
}

fn opened(lines: &[(&str, &str, &str, &str)]) -> Value {
    let lines: Vec<Value> = lines
        .iter()
        .map(|(location, sku, quantity, cost)| {
            json!({"location": location, "sku": sku, "quantity": quantity, "unit_cost": cost})
        })
        .collect();
    json!({"lines": lines})
}

/// The goods of the first day come in with their cost, from the opening boundary against the opening balance account, on
/// the day given; once for a variant at a location, and not after it has moved.
#[tokio::test]
async fn opening_stock_comes_in_once_with_its_cost() {
    let s = shop().await;
    opening_accounts(&s).await;
    let mut first = opened(&[
        ("LOC-BUGIS", "SHOE-43", "10", "26.00"),
        ("LOC-ORCHARD", "SHOE-43", "5", "29.00"),
        ("LOC-BUGIS", "BAG-1", "2", "12.50"),
    ]);
    first["effective_at"] = json!("2026-12-01T00:00:00+08:00");
    let done = ok(&s.g, "owner", "stock.open", first, "open-1").await;
    assert_eq!(done["amount_minor"], 26000 + 14500 + 2500, "{done}");
    assert_eq!(
        (
            on_hand(&s.db, "LOC-BUGIS", "SHOE-43").await,
            on_hand(&s.db, "LOC-ORCHARD", "SHOE-43").await
        ),
        (10, 5)
    );
    assert_eq!(valuation(&s.db, "SHOE-43").await, (40500, Some(2900)));
    assert_eq!(
        (
            money(&s.db, "INVENTORY").await,
            money(&s.db, "OPENING").await
        ),
        (43000, -43000)
    );
    let days: Vec<String> = sqlx::query_scalar(
        "select distinct (effective_at at time zone 'Asia/Singapore')::date::text from kernel.entry e \
           join kernel.event v on v.id = e.event_id where v.idempotency_key = 'open-1'",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(days, ["2026-12-01"]);
    let again = run(
        &s.g,
        "owner",
        "stock.open",
        opened(&[("LOC-BUGIS", "SHOE-43", "1", "26.00")]),
        "open-2",
    )
    .await;
    refused(&again, "stock.open-after-movements");
    // received first: what is there has a cost and a history
    receive(&s, "SHOE-44", 3, "20.00", "r1").await;
    let late = run(
        &s.g,
        "owner",
        "stock.open",
        opened(&[("LOC-BUGIS", "SHOE-44", "3", "20.00")]),
        "open-3",
    )
    .await;
    refused(&late, "stock.open-after-movements");
    // the same variant where it never was: it is opened there
    ok(
        &s.g,
        "owner",
        "stock.open",
        opened(&[("LOC-ORCHARD", "SHOE-44", "1", "24.00")]),
        "open-4",
    )
    .await;
    assert_eq!(valuation(&s.db, "SHOE-44").await, (6000 + 2400, Some(2400)));
    // undone, as a receipt is: the goods and their cost are gone
    ok(
        &s.g,
        "owner",
        "event.reverse",
        json!({"event": "open-4"}),
        "undo",
    )
    .await;
    assert_eq!(
        (
            on_hand(&s.db, "LOC-ORCHARD", "SHOE-44").await,
            valuation(&s.db, "SHOE-44").await.0
        ),
        (0, 6000)
    );
}

/// What cannot be opened: no cost, a day to come, a line twice, no opening accounts; and nothing is written.
#[tokio::test]
async fn what_opening_stock_refuses() {
    let s = shop().await;
    let line = ("LOC-BUGIS", "SHOE-43", "10", "26.00");
    let e = error(&run(&s.g, "owner", "stock.open", opened(&[line]), "no-accounts").await);
    assert!(
        e.message.contains("there is no account BND-OPENING") && e.message.contains("tql setup"),
        "{e:?}"
    );
    opening_accounts(&s).await;
    let free = run(
        &s.g,
        "owner",
        "stock.open",
        opened(&[("LOC-BUGIS", "SHOE-43", "10", "0")]),
        "free",
    )
    .await;
    refused(&free, "stock.unit-cost");
    let twice = error(&run(&s.g, "owner", "stock.open", opened(&[line, line]), "twice").await);
    assert_eq!(twice.code, ErrorCode::Invalid, "{twice:?}");
    let mut ahead = opened(&[line]);
    ahead["effective_at"] = json!("2099-01-01T00:00:00+08:00");
    let ahead = error(&run(&s.g, "owner", "stock.open", ahead, "ahead").await);
    assert!(ahead.message.contains("in the future"), "{ahead:?}");
    // staff open nothing: it is part of setting a shop up
    let ana = error(&run(&s.g, "ana", "stock.open", opened(&[line]), "ana").await);
    assert_eq!(ana.code, ErrorCode::Forbidden, "{ana:?}");
    // nor a manager at another shop, whatever stands beside it in the command
    ok(
        &s.g,
        "owner",
        "actor.add",
        json!({"code": "mia", "kind": "person"}),
        "a-mia",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "role.grant",
        json!({"actor": "mia", "role": "manager", "units": ["SHOP-ORCHARD"]}),
        "g-mia",
    )
    .await;
    let both = opened(&[("LOC-ORCHARD", "SHOE-43", "1", "26.00"), line]);
    let mia = error(&run(&s.g, "mia", "stock.open", both, "mia").await);
    assert_eq!(mia.code, ErrorCode::Forbidden, "{mia:?}");
    assert_eq!(
        (
            business_on_hand(&s.db, "SHOE-43").await,
            money(&s.db, "OPENING").await
        ),
        (0, 0)
    );
}

/// Which lines stand on "Stock on hand" (M8). A size that is sold out is a line with 0, the most useful one there is; what
/// sold out before the asked days is a line no more, and a place no measure counts never was one:
///
/// | SKU     | 100 days ago | today      | the last 90 days | the last 120 days |
/// |---------|--------------|------------|------------------|-------------------|
/// | SHOE-44 | came, and went |          | no line          | 0                 |
/// | BAG-1   | 2 came       |            | 2                | 2                 |
/// | SHOE-43 |              | came, and went | 0            | 0                 |
#[tokio::test]
async fn a_sold_out_size_stands_there_and_a_boundary_has_no_line() {
    let s = shop().await;
    let gone = async |sku: &str, key: &str| {
        ok(
            &s.g,
            "owner",
            "stock.adjust",
            json!({"location": "LOC-BUGIS", "reason": "damaged", "lines": [{"sku": sku, "quantity": "1"}]}),
            key,
        )
        .await;
    };
    receive(&s, "SHOE-44", 1, "30.00", "old-44").await;
    gone("SHOE-44", "old-44-gone").await;
    receive(&s, "BAG-1", 2, "30.00", "old-bag").await;
    back_days(&s.db, 100).await;
    receive(&s, "SHOE-43", 1, "30.00", "new-43").await;
    gone("SHOE-43", "new-43-gone").await;
    let answer = async |read: &str, inputs: Value| {
        let reply =
            s.g.read_as(&who("owner"), read, inputs.as_object().unwrap())
                .await;
        assert!(reply.is_ok(), "{inputs}: {reply:?}");
        reply.result_value().unwrap().clone()
    };
    for (period, lines) in [
        ("last:90d", vec!["LOC-BUGIS BAG-1 2", "LOC-BUGIS SHOE-43 0"]),
        (
            "last:120d",
            vec![
                "LOC-BUGIS BAG-1 2",
                "LOC-BUGIS SHOE-43 0",
                "LOC-BUGIS SHOE-44 0",
            ],
        ),
    ] {
        let said = answer(
            "report.run",
            json!({"code": "stock-on-hand", "period": period}),
        )
        .await;
        // every line there is, a boundary's too
        let mut found: Vec<String> = said["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                format!(
                    "{} {} {}",
                    text(&row["account"]),
                    text(&row["item"]),
                    text(&row["on_hand_end"])
                )
            })
            .collect();
        found.sort();
        assert_eq!(found, lines, "{period}: {said}");
        assert_eq!(said["row_count"], lines.len(), "{said}");
        assert_eq!(said["period"]["asked"], period, "{said}");
        assert!(
            said["period"]["from"].is_string() && said["period"]["to"].is_string(),
            "{said}"
        );
    }
    // a question without a grouping has its one answer, also when it is 0
    let nought = answer(
        "report.query",
        json!({"measures": ["on_hand_end"], "where": "account = LOC-ORCHARD", "period": "this-month"}),
    )
    .await;
    assert_eq!(nought["rows"].as_array().unwrap().len(), 1, "{nought}");
    assert_eq!(text(&nought["rows"][0]["on_hand_end"]), "0", "{nought}");
}

/// The report an owner opens first (M8): the places where goods stand and no other account; beside the number the item's name and
/// its size, once where the name has it already; and what it all comes to.
#[tokio::test]
async fn stock_on_hand_names_the_size_and_adds_up() {
    let s = shop().await;
    let shirts = json!({"code": "SHIRT", "name": "Women's shirt", "kind": "good",
                        "variants": [{"sku": "SHIRT-1", "attributes": {"size": "S", "colour": "blue"}}, {"sku": "SHIRT-2"}]});
    ok(&s.g, "owner", "item.add", shirts, "shirts").await;
    let belt = json!({"code": "BELT", "name": "Belt 90", "kind": "good", "variants": [{"sku": "BELT-1", "attributes": {"size": "90"}}]});
    ok(&s.g, "owner", "item.add", belt, "belt").await;
    let goods = json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
                       "lines": [{"sku": "SHIRT-1", "quantity": "3", "unit_cost": "20.00"}, {"sku": "SHIRT-2", "quantity": "2", "unit_cost": "20.00"},
                                 {"sku": "BELT-1", "quantity": "4", "unit_cost": "9.00"}]});
    ok(&s.g, "owner", "stock.receive", goods, "goods").await;
    let mut inputs = Map::new();
    inputs.insert("code".into(), json!("stock-on-hand"));
    let reply = s.g.read_as(&who("owner"), "report.run", &inputs).await;
    let answer = reply.result_value().unwrap_or_else(|| panic!("{reply:?}"));
    let names = &answer["names"]["item"];
    assert_eq!(names["SHIRT-1"], "Women's shirt, blue, S", "{answer}");
    assert_eq!(names["SHIRT-2"], "Women's shirt");
    assert_eq!(names["BELT-1"], "Belt 90", "its size is in its name");
    let rows = answer["rows"].as_array().unwrap();
    assert!(
        rows.iter()
            .all(|row| row["account"].as_str().unwrap().starts_with("LOC-")),
        "{answer}"
    );
    let total: f64 = rows
        .iter()
        .map(|row| row["on_hand_end"].as_str().unwrap().parse::<f64>().unwrap())
        .sum();
    let sum = answer["sums"][0]["values"]["on_hand_end"].as_str().unwrap();
    assert_eq!(sum.parse::<f64>().unwrap(), total, "{answer}");
}
