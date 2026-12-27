//! Limits, shop by shop (milestone M8): somebody with a role in each of two shops keeps to each shop's own limits. Sales, refunds and
//! transfers through the gate, in the shop of `refunds.rs`; journals and the order of the rows are in the gate's and the control crate's
//! own tests. Written before the code.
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
    /// Dropped with the shop: the test's database goes then.
    _db: TestDb,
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
    let s = Shop { _db: db, g };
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

fn number_of(result: &Value) -> String {
    result["document"]
        .as_str()
        .unwrap_or_else(|| panic!("no document: {result}"))
        .to_string()
}

/// Over a limit of access: forbidden, by this rule (not `refused`, which is exit 2).
fn over(reply: &Reply, rule: &str) {
    forbidden(reply);
    assert_eq!(
        error(reply).rule.map(|r| r.id).as_deref(),
        Some(rule),
        "{reply:?}"
    );
}

/// Max: manager at SHOP-BUGIS (`shop()` grants it), staff at SHOP-ORCHARD, where refunds are `a_day` a day. Five shoes lie there.
async fn max_in_two_shops(s: &Shop, a_day: &str) {
    let grant = json!({"actor": "max", "role": "staff", "units": ["SHOP-ORCHARD"]});
    ok(&s.g, "owner", "role.grant", grant, "max-orchard").await;
    let limit = json!({"role": "staff", "resource": "command:refund.record", "scope": "unit", "limits": {"per_day": a_day}});
    ok(&s.g, "owner", "permission.set", limit, "staff-refunds").await;
    receive(s, "LOC-ORCHARD", "SHOE-43", "5", "20.00", "r-orchard").await;
}

async fn one_sold(s: &Shop, location: &str, key: &str) -> String {
    sold_at(
        s,
        location,
        vec![line("SHOE-43", "1", "10.00", "SR")],
        vec![pay("cash", "10.00")],
        key,
    )
    .await
}

fn given_back(of: &str, at: Option<&str>) -> Value {
    let mut inputs = refunding(
        of,
        vec![back("SHOE-43", "1")],
        true,
        vec![pay("cash", "10.00")],
    );
    if let Some(location) = at {
        inputs["location"] = json!(location);
    }
    inputs
}

/// A refund of the other shop's sale lands in both: each asks its own. The manager's shop has no limit, the other's day has one left, then none.
#[tokio::test]
async fn a_refund_of_another_shop_s_sale_asks_both() {
    let s = shop().await;
    max_in_two_shops(&s, "1").await;
    for (n, sold_in, back_in) in [
        (1, "LOC-BUGIS", "LOC-BUGIS"),
        (2, "LOC-BUGIS", "LOC-BUGIS"),
        (3, "LOC-BUGIS", "LOC-ORCHARD"),
    ] {
        let sale = one_sold(&s, sold_in, &format!("s{n}")).await;
        let reply = refund_as(
            &s,
            "max",
            given_back(&sale, Some(back_in)),
            &format!("r{n}"),
        )
        .await;
        assert!(reply.is_ok(), "{n}: {reply:?}");
    }
    let (here, there) = (
        one_sold(&s, "LOC-BUGIS", "s4").await,
        one_sold(&s, "LOC-ORCHARD", "s5").await,
    );
    // both land at Orchard, one by its goods, one by its sale: the day's one is used up there
    over(
        &refund_as(&s, "max", given_back(&here, Some("LOC-ORCHARD")), "r4").await,
        "access.limit-per-day",
    );
    over(
        &refund_as(&s, "max", given_back(&there, Some("LOC-BUGIS")), "r5").await,
        "access.limit-per-day",
    );
    // the same refund, all of it at Bugis, goes
    let reply = refund_as(&s, "max", given_back(&here, None), "r6").await;
    assert!(reply.is_ok(), "{reply:?}");
}

/// A transfer between the two shops, by somebody with a role in each: the sending asks where it leaves, the arrival where it arrives.
#[tokio::test]
async fn a_transfer_between_two_shops_goes_on_working() {
    let s = shop().await;
    max_in_two_shops(&s, "1").await;
    let limit = json!({"role": "staff", "resource": "command:stock.move", "scope": "unit", "limits": {"per_day": "1"}});
    ok(&s.g, "owner", "permission.set", limit, "staff-moves").await;
    let transit = json!({"code": "LOC-TRANSIT", "name": "On the way", "kind": "in-transit"});
    ok(&s.g, "owner", "location.add", transit, "l-transit").await;
    setting(&s.g, "stock.transit_location", "LOC-TRANSIT").await;
    let sending = |from: &str, to: &str| json!({"from": from, "to": to, "by_transit": true, "lines": [{"sku": "SHOE-43", "quantity": "1"}]});
    for key in ["t1", "t2"] {
        ok(
            &s.g,
            "max",
            "stock.move",
            sending("LOC-BUGIS", "LOC-ORCHARD"),
            key,
        )
        .await;
    }
    ok(&s.g, "max", "stock.move", json!({"of": "t1"}), "a1").await;
    over(
        &run(&s.g, "max", "stock.move", json!({"of": "t2"}), "a2").await,
        "access.limit-per-day",
    );
    over(
        &run(
            &s.g,
            "max",
            "stock.move",
            sending("LOC-ORCHARD", "LOC-BUGIS"),
            "t3",
        )
        .await,
        "access.limit-per-day",
    );
    ok(
        &s.g,
        "max",
        "stock.move",
        sending("LOC-BUGIS", "LOC-ORCHARD"),
        "t4",
    )
    .await;
}

/// Who decides a held refund keeps to their limit where it lands: over it at Orchard, Max doesn't decide there, and does at Bugis.
#[tokio::test]
async fn who_decides_is_asked_where_the_held_one_lands() {
    let s = shop().await;
    max_in_two_shops(&s, "1").await;
    ok(
        &s.g,
        "owner",
        "role.grant",
        json!({"actor": "ana", "role": "staff", "units": ["SHOP-ORCHARD"]}),
        "ana-orchard",
    )
    .await;
    // whoever may refund may decide on one, at Orchard too; and refunds by the staff wait
    ok(
        &s.g,
        "owner",
        "permission.set",
        json!({"role": "staff", "resource": "group:approval", "scope": "unit"}),
        "staff-decide",
    )
    .await;
    let waits = json!({"code": "every-refund", "applies_to": "command:refund.record", "effect": "approval", "condition": "lines.count() > 0",
                       "words": "every refund waits"});
    ok(&s.g, "owner", "rule.set", waits, "waits").await;
    let mut numbers = Vec::new();
    for (n, location) in [(1, "LOC-ORCHARD"), (2, "LOC-ORCHARD"), (3, "LOC-BUGIS")] {
        let sale = one_sold(&s, location, &format!("s{n}")).await;
        numbers.push(held(
            &refund_as(&s, "ana", given_back(&sale, None), &format!("r{n}")).await,
            "every-refund",
        ));
    }
    // Max's one of the day at Orchard, of their own, decided by the owner
    let sale = one_sold(&s, "LOC-ORCHARD", "s-max").await;
    let own = held(
        &refund_as(&s, "max", given_back(&sale, None), "r-max").await,
        "every-refund",
    );
    assert!(approve_as(&s.g, "owner", &own, "y-max").await.is_ok());
    let no = approve_as(&s.g, "max", &numbers[0], "y1").await;
    forbidden(&no);
    assert!(
        error(&no).message.contains("over the limit of max"),
        "{no:?}"
    );
    let yes = approve_as(&s.g, "max", &numbers[2], "y3").await;
    assert!(yes.is_ok(), "at Bugis there is no limit: {yes:?}");
}
