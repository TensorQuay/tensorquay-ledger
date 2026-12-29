//! A document out of the session's reach is not found (milestone M8, a fix after task 8b-4): a command that names a
//! document by its number or by the key of the command that made it finds it only when the session may see it (the
//! document policy's own test: its unit is one the session sees, or it is the actor's own). Another shop's document
//! answers exactly as a number that does not exist, before anything is checked of it, so a refusal never tells of a
//! document one may not see. Written before the code.
//!
//! The lookups, and the commands through them: a sale or an invoice to refund (`refund.record`, `exchange.record`);
//! an invoice, or a quote (`payment.record`, `invoice.void`, `quote.accept`); a refund (`refund.reverse`); a payment
//! (`payment.reverse`); a transfer or a count (`stock.move` arriving, `stock.adjust` lost in transit,
//! `stockcount.record`, `stockcount.cancel`). A transfer is also in reach where it goes: its arrival is the receiving
//! shop's.
//!
//! The journal's commands too: a document (`document.move`); a hold (`hold.post`, `hold.void`), by its unit, and the
//! job finds them all; an event (`event.reverse`), in reach when every unit it touched is.
//!
//! A location is named by its code, and is not looked up out of reach either: where a command lands is asked before it
//! runs, so a refusal never tells what another shop holds, or that it is being counted. A request (`approval.get`,
//! `.approve`, `.reject`) is found by its people; a task (`task.list`, `task.close`) by who sees the location it names.
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;

const PACKS: [&str; 6] = [
    "reference/ref-stock-country-1.0.toml",
    "reference/ref-sales-country-1.0.toml",
    "domain/stock-1.1.toml",
    "domain/sales-1.5.toml",
    "domain/customers-1.1.toml",
    "trade/fashion-retail-1.0.toml",
];

fn pack_text(path: &str) -> String {
    std::fs::read_to_string(format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn modules() -> Arc<Modules> {
    Arc::new(
        Modules::new(vec![
            Box::new(ledger_mod_stock::Stock),
            Box::new(ledger_mod_sales::Sales),
            Box::new(ledger_mod_customers::Customers),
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
    assert!(reply.is_ok(), "{actor} {command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn number_of(result: &Value) -> String {
    result["document"]
        .as_str()
        .or_else(|| result["count"].as_str())
        .unwrap_or_else(|| panic!("no number: {result}"))
        .to_string()
}

/// The shop: three shops, SHOP-A, SHOP-B and SHOP-C, a location each, and the transit location. Shoes (SHOE-38, SHOE-39)
/// and a bag (BAG-1), ten of each at each shop. P-AMY a customer. `ann` is staff at SHOP-A; `sam` sells and reads
/// their own only (a role of the business, scoped `own`). The sales settings set, cash, card and bank; the
/// fashion pack's exchange checks (14 days, the same item).
async fn shop() -> Shop {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Three Shops",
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
    for path in PACKS {
        let outcome = install(
            &inst,
            &Manifest::parse(&pack_text(path)).unwrap(),
            false,
            None,
        )
        .await;
        assert!(
            matches!(outcome, Outcome::Installed { .. }),
            "{path}: {outcome:?}"
        );
    }
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    for shop in ["A", "B", "C"] {
        ok(
            &g,
            "owner",
            "unit.add",
            json!({"code": format!("SHOP-{shop}"), "name": shop, "under": "ROOT"}),
            &format!("u-{shop}"),
        )
        .await;
        ok(
            &g,
            "owner",
            "location.add",
            json!({"code": format!("LOC-{shop}"), "name": shop, "kind": "shop", "unit": format!("SHOP-{shop}")}),
            &format!("l-{shop}"),
        )
        .await;
    }
    ok(
        &g,
        "owner",
        "location.add",
        json!({"code": "LOC-TRANSIT", "name": "In transit", "kind": "in-transit"}),
        "l-transit",
    )
    .await;
    ok(
        &g,
        "owner",
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "kind": "good", "season": "AW27",
               "variants": [{"sku": "SHOE-38", "attributes": {"size": "38"}},
                            {"sku": "SHOE-39", "attributes": {"size": "39"}}]}),
        "i-shoe",
    )
    .await;
    ok(
        &g,
        "owner",
        "item.add",
        json!({"code": "BAG", "name": "Bag", "kind": "good", "season": "core", "variants": [{"sku": "BAG-1"}]}),
        "i-bag",
    )
    .await;
    for (code, roles) in [("P-SUPPLY", "supplier"), ("P-AMY", "customer")] {
        ok(
            &g,
            "owner",
            "party.add",
            json!({"code": code, "kind": "organisation", "name": code, "roles": [roles]}),
            &format!("p-{code}"),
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
        ("tax.rounding", "line"),
    ] {
        ok(
            &g,
            "owner",
            "setting.set",
            json!({"code": code, "value": value}),
            &format!("set-{code}"),
        )
        .await;
    }
    for shop in ["A", "B", "C"] {
        let lines: Vec<Value> = ["SHOE-38", "SHOE-39", "BAG-1"]
            .into_iter()
            .map(|sku| json!({"sku": sku, "quantity": "10", "unit_cost": "20.00"}))
            .collect();
        ok(
            &g,
            "owner",
            "stock.receive",
            json!({"location": format!("LOC-{shop}"), "supplier": "P-SUPPLY", "lines": lines}),
            &format!("r-{shop}"),
        )
        .await;
    }
    ok(
        &g,
        "owner",
        "actor.add",
        json!({"code": "ann", "kind": "person"}),
        "a-ann",
    )
    .await;
    ok(
        &g,
        "owner",
        "role.grant",
        json!({"actor": "ann", "role": "staff", "units": ["SHOP-A"]}),
        "g-ann",
    )
    .await;
    ok(
        &g,
        "owner",
        "role.add",
        json!({"code": "seller", "name": "Seller", "for_kind": "person"}),
        "r-seller",
    )
    .await;
    for (n, resource) in ["group:sales", "group:journal-read"]
        .into_iter()
        .enumerate()
    {
        ok(
            &g,
            "owner",
            "permission.set",
            json!({"role": "seller", "resource": resource, "scope": "own"}),
            &format!("perm-seller-{n}"),
        )
        .await;
    }
    ok(
        &g,
        "owner",
        "actor.add",
        json!({"code": "sam", "kind": "person"}),
        "a-sam",
    )
    .await;
    ok(
        &g,
        "owner",
        "role.grant",
        json!({"actor": "sam", "role": "seller"}),
        "g-sam",
    )
    .await;
    Shop { db, g }
}

fn line(sku: &str, quantity: &str, price: &str) -> Value {
    json!({"sku": sku, "quantity": quantity, "unit_price": price, "tax_code": "SR"})
}

/// A sale by an actor at a shop's location, paid in cash, today (none) or at 10:00 on a past day; its number.
async fn sale(
    s: &Shop,
    actor: &str,
    shop: &str,
    sku: &str,
    price: &str,
    on: Option<&str>,
    key: &str,
) -> String {
    let mut inputs = json!({"location": format!("LOC-{shop}"), "lines": [line(sku, "1", price)],
                            "payments": [{"method": "cash", "amount": price}]});
    if let Some(day) = on {
        inputs["effective_at"] = json!(format!("{day}T10:00:00+08:00"));
    }
    number_of(&ok(&s.g, actor, "sale.record", inputs, key).await)
}

/// The business's day, `days` before today.
async fn day_before(s: &Shop, days: i32) -> String {
    sqlx::query_scalar("select ((now() at time zone 'Asia/Singapore')::date - $1)::text")
        .bind(days)
        .fetch_one(&s.db.owner)
        .await
        .unwrap()
}

/// A number of the same kind that does not exist: the prefix, and 999999.
fn made_up(number: &str) -> String {
    format!("{}-999999", number.split_once('-').unwrap().0)
}

/// The answer to a command naming another unit's document is invalid input, the answer to a made-up name in its place
/// word for word, its rule and facts too: `inputs` is the command's inputs with the name, given the name.
async fn as_if_none(
    s: &Shop,
    actor: &str,
    command: &str,
    real: &str,
    fake: &str,
    inputs: impl Fn(&str) -> Value,
) {
    let words = |reply: &Reply| {
        let e = reply
            .error_body()
            .cloned()
            .unwrap_or_else(|| panic!("{command} {real}: expected an error: {reply:?}"));
        (
            e.code,
            reply.exit_code(),
            json!([e.rule, e.message, e.facts]).to_string(),
        )
    };
    let theirs = words(
        &run(
            &s.g,
            actor,
            command,
            inputs(real),
            &format!("{command}-{real}"),
        )
        .await,
    );
    let none = words(
        &run(
            &s.g,
            actor,
            command,
            inputs(fake),
            &format!("{command}-{fake}"),
        )
        .await,
    );
    assert_eq!(none.0, ErrorCode::Invalid, "a made-up {fake}: {none:?}");
    assert!(none.2.contains(fake), "{none:?}");
    assert_eq!(
        theirs,
        (none.0, none.1, none.2.replace(fake, real)),
        "{actor} {command} {real}: as for {fake}"
    );
}

#[tokio::test]
async fn another_shop_s_sale_is_not_found_by_a_refund() {
    let s = shop().await;
    let b1 = sale(&s, "owner", "B", "SHOE-38", "60.00", None, "sb1").await;
    let refund = |named: &str| {
        json!({"of": named, "lines": [{"sku": "SHOE-38", "quantity": "1"}], "restock": true,
               "payments": [{"method": "cash", "amount": "60.00"}]})
    };
    as_if_none(&s, "ann", "refund.record", &b1, &made_up(&b1), refund).await;
    // named by the key of the command that made it, as the world names a sale
    as_if_none(&s, "ann", "refund.record", "sb1", "no-such-key", refund).await;
    // a sale no longer open says nothing of its status either
    ok(&s.g, "owner", "refund.record", refund(&b1), "rb1").await;
    let b2 = sale(&s, "owner", "B", "SHOE-38", "60.00", None, "sb2").await;
    ok(
        &s.g,
        "owner",
        "event.reverse",
        json!({"event": "sb2"}),
        "xb2",
    )
    .await;
    as_if_none(&s, "ann", "refund.record", &b2, &made_up(&b2), refund).await;
}

#[tokio::test]
async fn another_shop_s_sale_is_not_found_by_an_exchange() {
    let s = shop().await;
    let exchange = |paid: &'static str, take: Value| {
        move |named: &str| {
            json!({"of": named, "returns": [{"sku": "SHOE-38", "quantity": "1"}], "lines": [take.clone()],
                   "payments": [{"method": "cash", "amount": paid}]})
        }
    };
    // outside the window: no day, no age
    let old = sale(
        &s,
        "owner",
        "B",
        "SHOE-38",
        "60.00",
        Some(&day_before(&s, 20).await),
        "sb1",
    )
    .await;
    as_if_none(
        &s,
        "ann",
        "exchange.record",
        &old,
        &made_up(&old),
        exchange("5.00", line("SHOE-39", "1", "65.00")),
    )
    .await;
    // another item: no item codes
    let today = sale(&s, "owner", "B", "SHOE-38", "60.00", None, "sb2").await;
    as_if_none(
        &s,
        "ann",
        "exchange.record",
        &today,
        &made_up(&today),
        exchange("-40.00", line("BAG-1", "1", "20.00")),
    )
    .await;
}

#[tokio::test]
async fn another_shop_s_refund_is_not_found_by_its_reversal() {
    let s = shop().await;
    let b1 = sale(&s, "owner", "B", "SHOE-38", "60.00", None, "sb1").await;
    let refunded = ok(
        &s.g,
        "owner",
        "refund.record",
        json!({"of": b1, "lines": [{"sku": "SHOE-38", "quantity": "1"}], "restock": true,
               "payments": [{"method": "cash", "amount": "60.00"}]}),
        "rb1",
    )
    .await;
    let r1 = number_of(&refunded);
    as_if_none(
        &s,
        "ann",
        "refund.reverse",
        &r1,
        &made_up(&r1),
        |named| json!({"refund": named}),
    )
    .await;
}

#[tokio::test]
async fn another_shop_s_invoice_quote_and_payment_are_not_found() {
    let s = shop().await;
    let invoice = |n: &str| json!({"party": "P-AMY", "location": "LOC-B", "lines": [line("SHOE-38", "1", n)]});
    let i1 = number_of(&ok(&s.g, "owner", "invoice.issue", invoice("60.00"), "ib1").await);
    let i2 = number_of(&ok(&s.g, "owner", "invoice.issue", invoice("65.00"), "ib2").await);
    let paid = ok(
        &s.g,
        "owner",
        "payment.record",
        json!({"invoice": i1, "method": "bank", "amount": "10.00"}),
        "pb1",
    )
    .await;
    let p1 = number_of(&paid);
    as_if_none(
        &s,
        "ann",
        "payment.record",
        &i2,
        &made_up(&i2),
        |named| json!({"invoice": named, "method": "bank", "amount": "1.00"}),
    )
    .await;
    as_if_none(
        &s,
        "ann",
        "invoice.void",
        &i2,
        &made_up(&i2),
        |named| json!({"invoice": named}),
    )
    .await;
    as_if_none(
        &s,
        "ann",
        "payment.reverse",
        &p1,
        &made_up(&p1),
        |named| json!({"payment": named}),
    )
    .await;
    // a document of another type says nothing of its type
    let b1 = sale(&s, "owner", "B", "SHOE-38", "60.00", None, "sb1").await;
    as_if_none(
        &s,
        "ann",
        "payment.record",
        &b1,
        &made_up(&b1),
        |named| json!({"invoice": named, "method": "bank", "amount": "1.00"}),
    )
    .await;
    let today = day_before(&s, 0).await;
    let quoted = ok(
        &s.g,
        "owner",
        "quote.create",
        json!({"location": "LOC-B", "party": "P-AMY", "lines": [line("SHOE-38", "1", "60.00")],
               "valid_until": today}),
        "qb1",
    )
    .await;
    let q1 = number_of(&quoted);
    as_if_none(
        &s,
        "ann",
        "quote.accept",
        &q1,
        &made_up(&q1),
        |named| json!({"quote": named, "as": "invoice", "location": "LOC-A"}),
    )
    .await;
}

#[tokio::test]
async fn another_shop_s_transfer_and_count_are_not_found() {
    let s = shop().await;
    let sent = ok(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-B", "to": "LOC-C", "by_transit": true,
               "lines": [{"sku": "SHOE-38", "quantity": "2"}]}),
        "tb1",
    )
    .await;
    let t1 = number_of(&sent);
    as_if_none(
        &s,
        "ann",
        "stock.move",
        &t1,
        &made_up(&t1),
        |named| json!({"of": named}),
    )
    .await;
    as_if_none(&s, "ann", "stock.adjust", &t1, &made_up(&t1), |named| {
        json!({"location": "LOC-TRANSIT", "reason": "lost", "of": named,
               "lines": [{"sku": "SHOE-38", "quantity": "1"}]})
    })
    .await;
    let opened = ok(
        &s.g,
        "owner",
        "stockcount.open",
        json!({"location": "LOC-B"}),
        "cb1",
    )
    .await;
    let c1 = number_of(&opened);
    as_if_none(
        &s,
        "ann",
        "stockcount.record",
        &c1,
        &made_up(&c1),
        |named| json!({"count": named, "lines": [{"sku": "SHOE-38", "counted": "0"}]}),
    )
    .await;
    as_if_none(
        &s,
        "ann",
        "stockcount.cancel",
        &c1,
        &made_up(&c1),
        |named| json!({"count": named}),
    )
    .await;
}

#[tokio::test]
async fn the_invoice_of_another_shop_s_receipt_is_not_taken() {
    let s = shop().await;
    let came = |location: &str| json!({"location": location, "supplier": "P-SUPPLY", "lines": [{"sku": "SHOE-38", "quantity": "1", "unit_cost": "26.00"}]});
    let theirs = ok(&s.g, "owner", "stock.receive", came("LOC-B"), "rb1").await;
    let g1 = number_of(&theirs);
    let bill =
        |named: &str| json!({"receipt": named, "invoice": "INV-1", "invoiced_on": "2024-01-05"});
    as_if_none(&s, "ann", "stock.invoice", &g1, &made_up(&g1), bill).await;
    let ours = ok(&s.g, "owner", "stock.receive", came("LOC-A"), "ra1").await;
    ok(&s.g, "ann", "stock.invoice", bill(&number_of(&ours)), "i1").await;
}

/// The worst case: a role whose grants are scoped `own` sells at every unit, so nothing stopped it from refunding a
/// sale another actor made.
#[tokio::test]
async fn a_role_scoped_own_does_not_refund_another_actor_s_sale() {
    let s = shop().await;
    let own = sale(&s, "sam", "A", "SHOE-38", "60.00", None, "ss1").await;
    let others = sale(&s, "owner", "A", "SHOE-38", "60.00", None, "so1").await;
    let refund = |named: &str| {
        json!({"of": named, "lines": [{"sku": "SHOE-38", "quantity": "1"}], "restock": true,
               "payments": [{"method": "cash", "amount": "60.00"}]})
    };
    as_if_none(
        &s,
        "sam",
        "refund.record",
        &others,
        &made_up(&others),
        refund,
    )
    .await;
    let refunds: i64 =
        sqlx::query_scalar("select count(*) from kernel.document where doc_type = 'refund'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(refunds, 0, "nothing was refunded");
    // their own sale is refunded as before
    ok(&s.g, "sam", "refund.record", refund(&own), "rs1").await;
}

/// A transfer is the sending shop's document, and its arrival the receiving shop's work: it is in reach at the unit it
/// goes to as well, and nowhere else.
#[tokio::test]
async fn a_transfer_is_arrived_where_it_goes_and_not_found_by_a_third_shop() {
    let s = shop().await;
    let send = |to: &str| {
        json!({"from": "LOC-B", "to": to, "by_transit": true,
               "lines": [{"sku": "SHOE-38", "quantity": "2"}]})
    };
    let arrive = |named: &str| json!({"of": named});
    // ann is SHOP-A's: the transfer to LOC-A is theirs to arrive
    let here = number_of(&ok(&s.g, "owner", "stock.move", send("LOC-A"), "ta").await);
    ok(&s.g, "ann", "stock.move", arrive(&here), "ta-in").await;
    // the one from SHOP-B to SHOP-C is not there for them, by its number or by its key
    let past = number_of(&ok(&s.g, "owner", "stock.move", send("LOC-C"), "tc").await);
    as_if_none(&s, "ann", "stock.move", &past, &made_up(&past), arrive).await;
    as_if_none(&s, "ann", "stock.move", "tc", "no-such-key", arrive).await;
}

/// The journal's people: `mia` and `ben` manage SHOP-A and SHOP-B, `max` both; `sam`'s role, scoped `own`, may post,
/// hold and reverse journals too.
async fn managers(s: &Shop) {
    for (who, units) in [
        ("mia", vec!["SHOP-A"]),
        ("ben", vec!["SHOP-B"]),
        ("max", vec!["SHOP-A", "SHOP-B"]),
    ] {
        ok(
            &s.g,
            "owner",
            "actor.add",
            json!({"code": who, "kind": "person"}),
            &format!("a-{who}"),
        )
        .await;
        ok(
            &s.g,
            "owner",
            "role.grant",
            json!({"actor": who, "role": "manager", "units": units}),
            &format!("g-{who}"),
        )
        .await;
    }
    ok(
        &s.g,
        "owner",
        "permission.set",
        json!({"role": "seller", "resource": "group:journal", "scope": "own"}),
        "perm-seller-journal",
    )
    .await;
}

/// Ten dollars into the till at a shop's unit, posted, or held.
fn takings(unit: &str, held: bool) -> Value {
    let mut entry = json!({"kind": "money", "unit": unit, "lines": [
        {"account": "CASH", "currency": "SGD", "amount_minor": 1000},
        {"account": "SALES", "currency": "SGD", "amount_minor": -1000}]});
    if held {
        entry["pending"] = json!(true);
    }
    entry
}

async fn events(s: &Shop) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&s.db.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn another_shop_s_document_is_not_found_by_document_move() {
    let s = shop().await;
    managers(&s).await;
    let to = |named: &str| json!({"number": named, "to": "reversed"});
    let b1 = sale(&s, "owner", "B", "SHOE-38", "60.00", None, "sb1").await;
    as_if_none(&s, "mia", "document.move", &b1, &made_up(&b1), to).await;
    // their own shop's is found, and answered as before
    let a1 = sale(&s, "owner", "A", "SHOE-38", "60.00", None, "sa1").await;
    let reply = run(&s.g, "mia", "document.move", to(&a1), "ma1").await;
    let e = reply.error_body().unwrap();
    assert_eq!(e.rule.as_ref().unwrap().id, "document.move-listed", "{e:?}");
    // and a role scoped `own` finds its own only
    let own = sale(&s, "sam", "A", "SHOE-38", "60.00", None, "ss1").await;
    as_if_none(&s, "sam", "document.move", &a1, &made_up(&a1), to).await;
    let reply = run(&s.g, "sam", "document.move", to(&own), "ms1").await;
    let e = reply.error_body().unwrap();
    assert_eq!(e.rule.as_ref().unwrap().id, "document.move-listed", "{e:?}");
}

#[tokio::test]
async fn another_shop_s_hold_is_not_found_by_its_post_or_void() {
    let s = shop().await;
    managers(&s).await;
    for key in ["hb1", "hb2"] {
        ok(&s.g, "owner", "journal.post", takings("SHOP-B", true), key).await;
    }
    ok(&s.g, "owner", "hold.void", json!({"hold": "hb2"}), "vb2").await;
    ok(
        &s.g,
        "owner",
        "journal.post",
        takings("SHOP-B", false),
        "jb",
    )
    .await;
    let hold = |named: &str| json!({"hold": named});
    let too_much = |named: &str| json!({"hold": named, "amount_minor": 999_999});
    // waiting, voided already, and a posted entry that was never a hold: one answer
    for named in ["hb1", "hb2", "jb"] {
        as_if_none(&s, "mia", "hold.void", named, "no-such-key", hold).await;
        as_if_none(&s, "mia", "hold.post", named, "no-such-key", too_much).await;
    }
    let waiting: i64 = sqlx::query_scalar(
        "select count(*) from kernel.entry e where e.phase = 'pending' \
            and not exists (select 1 from kernel.entry r where r.resolves_entry_id = e.id)",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(waiting, 1, "hb1 still holds");
    // where it is, its manager posts it; and a manager's own shop's is as before
    ok(&s.g, "ben", "hold.post", hold("hb1"), "pb1").await;
    ok(
        &s.g,
        "owner",
        "journal.post",
        takings("SHOP-A", true),
        "ha1",
    )
    .await;
    ok(&s.g, "mia", "hold.void", hold("ha1"), "va1").await;
}

/// As the worst case of a sale: a role scoped `own` resolves its own holds only, though its writes reach every unit.
#[tokio::test]
async fn a_role_scoped_own_does_not_resolve_another_actor_s_hold() {
    let s = shop().await;
    managers(&s).await;
    ok(&s.g, "owner", "journal.post", takings("SHOP-A", true), "ho").await;
    ok(&s.g, "sam", "journal.post", takings("SHOP-A", true), "hs").await;
    let hold = |named: &str| json!({"hold": named});
    as_if_none(&s, "sam", "hold.void", "ho", "no-such-key", hold).await;
    ok(&s.g, "sam", "hold.void", hold("hs"), "vs").await;
}

/// The job as the core alone makes it, reading nothing: the stock module gives it three reads, everywhere, which are taken
/// away here.
async fn a_job_that_reads_nothing(s: &Shop) {
    let taken = sqlx::query(
        "delete from control.permission where role_code = 'job' and resource like 'read:%'",
    )
    .execute(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(taken.rows_affected(), 3);
}

/// The job voids a hold past its time wherever it is, though the job reads nothing.
#[tokio::test]
async fn the_job_still_finds_every_hold_past_its_time() {
    let s = shop().await;
    a_job_that_reads_nothing(&s).await;
    let mut held = takings("SHOP-B", true);
    held["expires_at"] = json!("2020-01-01T00:00:00Z");
    ok(&s.g, "owner", "journal.post", held, "old").await;
    assert_eq!(s.g.expire_due().await.unwrap(), 1);
    let by: String = sqlx::query_scalar(
        "select v.idempotency_key from kernel.entry e join kernel.event v on v.id = e.event_id where e.phase = 'void'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(by, "expire:old");
}

/// It finds a hold to void it, and for nothing else: even with leave to post one, it is answered as for none.
#[tokio::test]
async fn the_job_does_not_find_a_hold_to_post_it() {
    let s = shop().await;
    a_job_that_reads_nothing(&s).await;
    ok(
        &s.g,
        "owner",
        "journal.post",
        takings("SHOP-B", true),
        "hb1",
    )
    .await;
    sqlx::query(
        "insert into control.permission (business_id, role_code, resource, scope_kind) \
         select id, 'job', 'command:hold.post', 'all' from foundation.business",
    )
    .execute(&s.db.owner)
    .await
    .unwrap();
    let post = |named: &str| request(json!({"hold": named}));
    let job = Principal::built_in("job");
    let theirs =
        s.g.run_as(&job, "hold.post", &post("hb1"), Some("jp1"), false)
            .await;
    let e = theirs.error_body().unwrap();
    assert_eq!(e.message, "there is no hold hb1", "{e:?}");
}

#[tokio::test]
async fn another_shop_s_event_is_not_found_by_its_reversal() {
    let s = shop().await;
    managers(&s).await;
    let undo = |named: &str| json!({"event": named});
    // a sale; a sale reversed already; a refund and its sale, which are linked; a hold; a count, which posted nothing
    // but made a document, and its cancelling, which only moved it
    let b1 = sale(&s, "owner", "B", "SHOE-38", "60.00", None, "sb1").await;
    sale(&s, "owner", "B", "SHOE-38", "60.00", None, "sb2").await;
    ok(&s.g, "owner", "event.reverse", undo("sb2"), "xb2").await;
    ok(
        &s.g,
        "owner",
        "refund.record",
        json!({"of": b1, "lines": [{"sku": "SHOE-38", "quantity": "1"}], "restock": true,
               "payments": [{"method": "cash", "amount": "60.00"}]}),
        "rb1",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "journal.post",
        takings("SHOP-B", true),
        "hb1",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "stockcount.open",
        json!({"location": "LOC-B"}),
        "cb1",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "stockcount.cancel",
        json!({"count": "cb1"}),
        "cc1",
    )
    .await;
    let before = events(&s).await;
    for named in ["sb1", "sb2", "xb2", "rb1", "hb1", "cb1", "cc1"] {
        as_if_none(&s, "mia", "event.reverse", named, "no-such-key", undo).await;
    }
    // nor by the number of its paper
    as_if_none(&s, "mia", "event.reverse", &b1, &made_up(&b1), undo).await;
    assert_eq!(events(&s).await, before, "nothing written");
    // their own shop's is reversed as before
    sale(&s, "owner", "A", "SHOE-38", "60.00", None, "sa1").await;
    ok(&s.g, "mia", "event.reverse", undo("sa1"), "xa1").await;
}

/// An event is in reach when every unit it touched is: a move from SHOP-A to SHOP-B is SHOP-A's document, but undoing
/// it takes stock out of SHOP-B.
#[tokio::test]
async fn an_event_over_two_shops_is_reversed_by_who_sees_both() {
    let s = shop().await;
    managers(&s).await;
    let undo = |named: &str| json!({"event": named});
    let moved = ok(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-A", "to": "LOC-B", "lines": [{"sku": "SHOE-38", "quantity": "2"}]}),
        "two",
    )
    .await;
    // the paper is SHOP-A's, and its manager sees it: undoing it is refused in the paper's own name, never in the key's
    let paper = moved["document"].as_str().unwrap().to_string();
    as_if_none(&s, "mia", "event.reverse", &paper, &made_up(&paper), undo).await;
    as_if_none(&s, "mia", "event.reverse", "two", "no-such-key", undo).await;
    as_if_none(&s, "ben", "event.reverse", "two", "no-such-key", undo).await;
    ok(&s.g, "max", "event.reverse", undo("two"), "xtwo").await;
}

#[tokio::test]
async fn a_role_scoped_own_does_not_reverse_another_actor_s_event() {
    let s = shop().await;
    managers(&s).await;
    sale(&s, "owner", "A", "SHOE-38", "60.00", None, "so1").await;
    sale(&s, "sam", "A", "SHOE-38", "60.00", None, "ss1").await;
    let undo = |named: &str| json!({"event": named});
    as_if_none(&s, "sam", "event.reverse", "so1", "no-such-key", undo).await;
    ok(&s.g, "sam", "event.reverse", undo("ss1"), "xs1").await;
}

/// Goods on their way belong to the shop that sent them: the transit location's unit, the root's here, does not count.
/// SHOP-A's manager finds their own dispatch and is answered as the owner is; another shop's manager does not find it.
#[tokio::test]
async fn a_dispatch_is_in_reach_of_the_shop_that_sent_it() {
    let s = shop().await;
    managers(&s).await;
    ok(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-A", "to": "LOC-B", "by_transit": true,
               "lines": [{"sku": "SHOE-38", "quantity": "2"}]}),
        "sent",
    )
    .await;
    let undo = |named: &str| json!({"event": named});
    as_if_none(&s, "ben", "event.reverse", "sent", "no-such-key", undo).await;
    let answer = |reply: Reply| format!("{:?} {:?}", reply.result_value(), reply.error_body());
    let owner = answer(
        s.g.run_as(
            &who("owner"),
            "event.reverse",
            &request(undo("sent")),
            None,
            true,
        )
        .await,
    );
    let theirs = answer(
        s.g.run_as(
            &who("mia"),
            "event.reverse",
            &request(undo("sent")),
            None,
            true,
        )
        .await,
    );
    println!("the owner is answered: {owner}");
    assert_eq!(theirs, owner);
    assert!(!theirs.contains("there is no event"), "{theirs}");
}

/// An event that touched no unit (a party, an item, a setting) belongs to no shop: it answers as before.
#[tokio::test]
async fn an_event_with_no_unit_answers_as_before() {
    let s = shop().await;
    managers(&s).await;
    for named in ["p-P-AMY", "i-bag", "set-tax.rounding", "l-B"] {
        let reply = run(
            &s.g,
            "mia",
            "event.reverse",
            json!({"event": named}),
            &format!("x-{named}"),
        )
        .await;
        let e = reply.error_body().unwrap();
        assert_eq!(e.code, ErrorCode::Invalid);
        assert_eq!(
            e.message,
            format!(
                "{named} cannot be reversed: it posted no entry (a hold is voided; records come with their own commands)"
            )
        );
    }
}

/// In reach is yes or no, never unknown: a document without a unit is not in reach of a session that sees some units.
/// No stored document lacks one (the column refuses it), so it is asked of the function itself.
#[tokio::test]
async fn in_reach_says_no_of_a_document_without_a_unit() {
    let s = shop().await;
    let mut tx = s.db.owner.begin().await.unwrap();
    sqlx::query(
        "select set_config('ledger.scope', '', true), set_config('ledger.own', 'yes', true), \
                set_config('ledger.units', (select id::text from foundation.org_unit where code = 'SHOP-A'), true)",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let answer: Option<bool> = sqlx::query_scalar(
        "select kernel.in_reach(jsonb_populate_record(null::kernel.document, '{\"number\": \"X-1\"}'))",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(answer, Some(false));
}

#[tokio::test]
async fn one_s_own_shop_s_documents_as_before() {
    let s = shop().await;
    // ann refunds and exchanges SHOP-A's sales, the owner's
    let a1 = sale(&s, "owner", "A", "SHOE-38", "60.00", None, "sa1").await;
    ok(
        &s.g,
        "ann",
        "refund.record",
        json!({"of": a1, "lines": [{"sku": "SHOE-38", "quantity": "1"}], "restock": true,
               "payments": [{"method": "cash", "amount": "60.00"}]}),
        "ra1",
    )
    .await;
    let a2 = sale(&s, "owner", "A", "SHOE-38", "60.00", None, "sa2").await;
    ok(
        &s.g,
        "ann",
        "exchange.record",
        json!({"of": a2, "returns": [{"sku": "SHOE-38", "quantity": "1"}],
               "lines": [line("SHOE-39", "1", "65.00")], "payments": [{"method": "cash", "amount": "5.00"}]}),
        "ea2",
    )
    .await;
    // and pays SHOP-A's invoice
    let i1 = number_of(
        &ok(
            &s.g,
            "owner",
            "invoice.issue",
            json!({"party": "P-AMY", "location": "LOC-A", "lines": [line("SHOE-38", "1", "60.00")]}),
            "ia1",
        )
        .await,
    );
    ok(
        &s.g,
        "ann",
        "payment.record",
        json!({"invoice": i1, "method": "bank", "amount": "10.00"}),
        "pa1",
    )
    .await;
}

/// Everything an error says, but its correlation id: code, exit code, rule, message, facts.
fn whole(reply: &Reply) -> String {
    let e = reply
        .error_body()
        .unwrap_or_else(|| panic!("expected an error: {reply:?}"));
    json!([
        format!("{:?}", e.code),
        reply.exit_code(),
        e.rule,
        e.message,
        e.facts
    ])
    .to_string()
}

/// Refused for where it lands, and in the same words whatever it asks for: one unit of the ten there, or 99999; sent, or
/// only previewed.
async fn forbidden_whatever_is_there(
    s: &Shop,
    actor: &str,
    command: &str,
    inputs: impl Fn(i64) -> Value,
) {
    let mut answers = Vec::new();
    for quantity in [1, 99_999] {
        for dry_run in [false, true] {
            let key = format!("{command}-{actor}-{quantity}-{}", inputs(quantity));
            let key = format!("{:.150}", key.replace(['{', '}', '"', ' '], ""));
            let reply =
                s.g.run_as(
                    &who(actor),
                    command,
                    &request(inputs(quantity)),
                    (!dry_run).then_some(key.as_str()),
                    dry_run,
                )
                .await;
            answers.push(whole(&reply));
        }
    }
    let said = answers[0].clone();
    assert!(
        said.contains("it lands outside the units of its grants"),
        "{actor} {command}: {said}"
    );
    answers.dedup();
    assert_eq!(
        answers.len(),
        1,
        "{actor} {command}: the answer tells what is there: {answers:#?}"
    );
}

/// Goods sold at a location, at 10.00 each, paid in cash.
fn sold_at(location: &str, quantity: i64) -> Value {
    json!({"location": location, "lines": [line("BAG-1", &quantity.to_string(), "10.00")],
           "payments": [{"method": "cash", "amount": format!("{}.00", quantity * 10)}]})
}

fn moved(from: &str, to: &str, by_transit: bool, quantity: i64) -> Value {
    json!({"from": from, "to": to, "by_transit": by_transit,
           "lines": [{"sku": "BAG-1", "quantity": quantity.to_string()}]})
}

/// A command that names another shop's location is refused for where it lands, before anything of that location is
/// looked at: the refusal never tells what it holds.
#[tokio::test]
async fn another_shop_s_quantity_is_not_told_by_a_refusal() {
    let s = shop().await;
    managers(&s).await;
    let before = events(&s).await;
    for actor in ["ann", "mia"] {
        forbidden_whatever_is_there(&s, actor, "sale.record", |q| sold_at("LOC-B", q)).await;
        forbidden_whatever_is_there(&s, actor, "invoice.issue", |q| {
            json!({"party": "P-AMY", "location": "LOC-B",
                   "lines": [line("BAG-1", &q.to_string(), "10.00")]})
        })
        .await;
        for by_transit in [false, true] {
            forbidden_whatever_is_there(&s, actor, "stock.move", |q| {
                moved("LOC-B", "LOC-A", by_transit, q)
            })
            .await;
        }
        forbidden_whatever_is_there(&s, actor, "stock.adjust", |q| {
            json!({"location": "LOC-B", "reason": "lost",
                   "lines": [{"sku": "BAG-1", "quantity": q.to_string()}]})
        })
        .await;
    }
    // the kernel's own entry, by the manager's group of journals: from the other shop out, and from there to one's own
    for to in ["BND-ADJUST", "LOC-A"] {
        forbidden_whatever_is_there(&s, "mia", "journal.post", |q| {
            json!({"kind": "quantity", "lines": [
                {"account": "LOC-B", "sku": "BAG-1", "quantity": format!("-{q}")},
                {"account": to, "sku": "BAG-1", "quantity": q.to_string()}]})
        })
        .await;
    }
    assert_eq!(events(&s).await, before, "nothing was written");
}

/// Whether the other shop's location is being counted is not told either.
#[tokio::test]
async fn another_shop_s_open_count_is_not_told() {
    let s = shop().await;
    let ask = json!({"location": "LOC-B"});
    let none_open = whole(&run(&s.g, "ann", "stockcount.open", ask.clone(), "o1").await);
    ok(&s.g, "owner", "stockcount.open", ask.clone(), "o-owner").await;
    let one_open = whole(&run(&s.g, "ann", "stockcount.open", ask, "o2").await);
    assert_eq!(one_open, none_open);
    assert!(
        none_open.contains("it lands outside the units of its grants"),
        "{none_open}"
    );
}

/// The early check looks at the location only. With one's own location, another shop's sale is still answered as one
/// that does not exist, never as one that lands elsewhere: that would tell the two apart.
#[tokio::test]
async fn a_sale_out_of_reach_is_still_not_found_with_one_s_own_location() {
    let s = shop().await;
    let theirs = sale(&s, "owner", "B", "SHOE-38", "60.00", None, "sb1").await;
    as_if_none(
        &s,
        "ann",
        "refund.record",
        &theirs,
        &made_up(&theirs),
        |named| {
            json!({"of": named, "location": "LOC-A", "lines": [{"sku": "SHOE-38", "quantity": "1"}],
                   "restock": true, "payments": [{"method": "cash", "amount": "60.00"}]})
        },
    )
    .await;
    as_if_none(
        &s,
        "ann",
        "exchange.record",
        &theirs,
        &made_up(&theirs),
        |named| {
            json!({"of": named, "location": "LOC-A", "returns": [{"sku": "SHOE-38", "quantity": "1"}],
                   "lines": [line("SHOE-39", "1", "65.00")],
                   "payments": [{"method": "cash", "amount": "5.00"}]})
        },
    )
    .await;
}

/// At one's own shop a refusal tells what it told before, and what does not exist is still said not to.
#[tokio::test]
async fn at_one_s_own_shop_a_refusal_tells_as_before() {
    let s = shop().await;
    managers(&s).await;
    let too_many = run(&s.g, "ann", "sale.record", sold_at("LOC-A", 11), "s11").await;
    let e = too_many.error_body().unwrap();
    assert_eq!(e.rule.as_ref().unwrap().id, "account.no-negative", "{e:?}");
    assert!(e.message.contains("LOC-A has 10"), "{e:?}");
    let nowhere = run(&s.g, "ann", "sale.record", sold_at("LOC-X", 1), "sx").await;
    let e = nowhere.error_body().unwrap();
    assert_eq!(e.code, ErrorCode::Invalid, "{e:?}");
    assert!(e.message.contains("LOC-X does not exist"), "{e:?}");
    // held: where stock is valued, a posted entry over a boundary is the module's own only
    let entry = |account: &str| {
        json!({"kind": "quantity", "pending": true, "lines": [
            {"account": account, "sku": "BAG-1", "quantity": "-1"},
            {"account": "BND-ADJUST", "sku": "BAG-1", "quantity": "1"}]})
    };
    let nowhere = run(&s.g, "mia", "journal.post", entry("LOC-X"), "jx").await;
    let e = nowhere.error_body().unwrap();
    assert!(e.message.contains("LOC-X does not exist"), "{e:?}");
    ok(&s.g, "mia", "journal.post", entry("LOC-A"), "ja").await;
    // a move lands where it leaves: to the other shop it is theirs to send, and the other's to take in
    ok(
        &s.g,
        "ann",
        "stock.move",
        moved("LOC-A", "LOC-B", false, 1),
        "m1",
    )
    .await;
    let sent = number_of(
        &ok(
            &s.g,
            "ann",
            "stock.move",
            moved("LOC-A", "LOC-B", true, 1),
            "m2",
        )
        .await,
    );
    ok(&s.g, "ben", "stock.move", json!({"of": sent}), "m2-in").await;
}

/// A held command, approved once its proposer may no longer go there: the request closes as refused for where it lands,
/// and neither the reply nor the reason kept on it tells what is there.
#[tokio::test]
async fn a_held_command_is_checked_where_it_lands_when_it_is_approved() {
    let s = shop().await;
    let granted = ok(
        &s.g,
        "owner",
        "role.grant",
        json!({"actor": "ann", "role": "staff", "units": ["SHOP-B"]}),
        "g-ann-b",
    )
    .await;
    let mut held = Vec::new();
    for quantity in ["1", "9"] {
        let lost = json!({"location": "LOC-B", "reason": "lost", "lines": [{"sku": "BAG-1", "quantity": quantity}]});
        let reply = run(
            &s.g,
            "ann",
            "stock.adjust",
            lost,
            &format!("lost-{quantity}"),
        )
        .await;
        let e = reply.error_body().unwrap();
        assert_eq!(e.code, ErrorCode::NeedsApproval, "{e:?}");
        held.push(e.facts["request"].as_str().unwrap().to_string());
    }
    ok(
        &s.g,
        "owner",
        "role.revoke",
        json!({"grant": granted["grant"]}),
        "rv",
    )
    .await;
    // five of the ten left: enough for one of the two, not for the other
    ok(&s.g, "owner", "sale.record", sold_at("LOC-B", 5), "five").await;
    let mut said = Vec::new();
    for number in &held {
        let reply = run(
            &s.g,
            "owner",
            "approval.approve",
            json!({"request": number}),
            &format!("ok-{number}"),
        )
        .await;
        let kept: (String, String) =
            sqlx::query_as("select status, reason from control.pending_command where number = $1")
                .bind(number)
                .fetch_one(&s.db.owner)
                .await
                .unwrap();
        assert_eq!(kept.0, "refused");
        said.push((whole(&reply), kept.1));
    }
    assert_eq!(said[0], said[1]);
    assert!(
        said[0]
            .1
            .contains("it lands outside the units of its grants"),
        "{said:?}"
    );
}

/// An import's rows, looked at and applied: a row at another shop's location answers for where it lands, whatever its
/// quantity. (An opening only puts things in; one's own row is refused for its valuation, as before.)
#[tokio::test]
async fn an_import_s_rows_answer_for_where_they_land() {
    let s = shop().await;
    managers(&s).await;
    ok(
        &s.g,
        "owner",
        "account.add",
        json!({"code": "BND-OPENING", "name": "Before the ledger", "kind": "boundary"}),
        "a-opening",
    )
    .await;
    for step in ["upload", "map", "preview", "apply"] {
        ok(
            &s.g,
            "owner",
            "permission.set",
            json!({"role": "manager", "resource": format!("command:import.{step}"), "scope": "unit"}),
            &format!("perm-import-{step}"),
        )
        .await;
    }
    let step = async |command: &str, inputs: Value| {
        let reply = ledger_services::run_as(
            &s.g,
            &who("mia"),
            command,
            &request(inputs),
            Some(command),
            false,
        )
        .await;
        assert!(reply.is_ok(), "{command}: {reply:?}");
        reply.result_value().unwrap().clone()
    };
    let at = "2026-12-01T00:00:00+08:00";
    let uploaded = step(
        "import.upload",
        json!({"kind": "opening_balances", "file_name": "stock.csv", "file_digest": "a".repeat(128),
               "headers": ["Account", "SKU", "Quantity", "Effective at"], "total_rows": 3,
               "rows": [{"n": 1, "cells": ["LOC-B", "BAG-1", "1", at]},
                        {"n": 2, "cells": ["LOC-B", "BAG-1", "99999", at]},
                        {"n": 3, "cells": ["LOC-A", "BAG-1", "1", at]}]}),
    )
    .await;
    let batch = uploaded["batch"].clone();
    step("import.map", json!({"batch": batch, "proposed": true})).await;
    let looked = step("import.preview", json!({"batch": batch})).await;
    let applied = step("import.apply", json!({"batch": batch})).await;
    assert_eq!(
        looked["counts"],
        json!({"forbidden": 2, "refused": 1}),
        "{looked}"
    );
    assert_eq!(applied["counts"], json!({"failed": 3}), "{applied}");
    let reasons = |of: &Value| -> Vec<String> {
        of["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["row"] != json!(3))
            .map(|row| row["reason"].to_string())
            .collect()
    };
    for told in [reasons(&looked), reasons(&applied)] {
        assert_eq!(told.len(), 2);
        assert_eq!(told[0], told[1]);
        assert!(
            told[0].contains("it lands outside the units of its grants"),
            "{told:?}"
        );
    }
}

/// The unit asked before an entry is written is the unit it is written in, for every shape of entry.
#[tokio::test]
async fn an_entry_lands_where_it_was_said_to() {
    let s = shop().await;
    let goods = |from: &str, to: &str, unit: Option<&str>| {
        let mut entry = json!({"kind": "quantity", "lines": [
            {"account": from, "sku": "BAG-1", "quantity": "-1"},
            {"account": to, "sku": "BAG-1", "quantity": "1"}]});
        if let Some(unit) = unit {
            entry["unit"] = json!(unit);
        }
        // held: where stock is valued, a posted entry over a boundary is the module's own only
        if to.starts_with("BND") {
            entry["pending"] = json!(true);
        }
        entry
    };
    let mut entries = vec![
        takings("SHOP-A", false),
        goods("LOC-A", "BND-ADJUST", None),
        goods("LOC-A", "loc-b", None),
        goods("LOC-A", "LOC-TRANSIT", None),
        goods("LOC-B", "BND-ADJUST", Some("ROOT")),
        goods("LOC-B", "BND-ADJUST", Some("shop-b")),
    ];
    let mut money = takings("SHOP-A", false);
    money.as_object_mut().unwrap().remove("unit");
    entries.push(money);
    for (n, entry) in entries.iter().enumerate() {
        ok(
            &s.g,
            "owner",
            "journal.post",
            entry.clone(),
            &format!("land-{n}"),
        )
        .await;
    }
    let mut tx = s.db.owner.begin().await.unwrap();
    sqlx::query(
        "select set_config('ledger.business_id', (select id::text from foundation.business), true)",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let both: Vec<(String, Option<String>)> = sqlx::query_as(
        "select w.code, (select u.code from foundation.org_unit u where u.id = kernel.entry_lands(v.inputs ->> 'unit', \
                    array(select l ->> 'account' from jsonb_array_elements(v.inputs -> 'lines') l))) \
           from kernel.event v join kernel.entry e on e.event_id = v.id join foundation.org_unit w on w.id = e.org_unit_id \
          where v.idempotency_key like 'land-%' order by v.seq",
    )
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    let written: Vec<&str> = both.iter().map(|(unit, _)| unit.as_str()).collect();
    assert_eq!(
        written,
        ["SHOP-A", "SHOP-A", "ROOT", "ROOT", "ROOT", "SHOP-B", "ROOT"]
    );
    for (written, said) in &both {
        assert_eq!(said.as_deref(), Some(written.as_str()), "{both:?}");
    }
    // what does not exist lands nowhere: the command says so itself
    for (unit, account) in [(None, "LOC-X"), (Some("SHOP-X"), "LOC-A")] {
        let said: Option<String> =
            sqlx::query_scalar("select kernel.entry_lands($1, array[$2])::text")
                .bind(unit)
                .bind(account)
                .fetch_one(&mut *tx)
                .await
                .unwrap();
        assert_eq!(said, None, "{unit:?} {account}");
    }
}

/// `bob` is staff at SHOP-B; three of his losses are held: the numbers of one pending, one rejected, one committed.
async fn requests(s: &Shop) -> [String; 3] {
    managers(s).await;
    ok(
        &s.g,
        "owner",
        "actor.add",
        json!({"code": "bob", "kind": "person"}),
        "a-bob",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "role.grant",
        json!({"actor": "bob", "role": "staff", "units": ["SHOP-B"]}),
        "g-bob",
    )
    .await;
    let mut numbers = Vec::new();
    for n in 1..=3 {
        let lost = json!({"location": "LOC-B", "reason": "lost", "lines": [{"sku": "BAG-1", "quantity": n.to_string()}]});
        let reply = run(&s.g, "bob", "stock.adjust", lost, &format!("bob-{n}")).await;
        numbers.push(
            reply.error_body().unwrap().facts["request"]
                .as_str()
                .unwrap()
                .to_string(),
        );
    }
    let numbers: [String; 3] = numbers.try_into().unwrap();
    ok(
        &s.g,
        "owner",
        "approval.reject",
        json!({"request": numbers[1]}),
        "no-2",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "approval.approve",
        json!({"request": numbers[2]}),
        "yes-3",
    )
    .await;
    numbers
}

async fn get(s: &Shop, actor: &str, number: &str) -> Reply {
    let inputs = json!({"request": number}).as_object().cloned().unwrap();
    s.g.read_as(&who(actor), "approval.get", &inputs).await
}

/// A request of another shop is answered as a number that does not exist, whatever became of it: approved, rejected,
/// or read.
#[tokio::test]
async fn another_shop_s_request_is_not_found() {
    let s = shop().await;
    let numbers = requests(&s).await;
    let fake = "APR-999999";
    let named = |number: &str| json!({"request": number});
    let none = whole(&get(&s, "mia", fake).await);
    assert!(none.contains("there is no request APR-999999"), "{none}");
    for number in &numbers {
        for command in ["approval.approve", "approval.reject"] {
            as_if_none(
                &s,
                "mia",
                command,
                number,
                &format!("{fake}{}", &number[9..]),
                named,
            )
            .await;
        }
        let theirs = whole(&get(&s, "mia", number).await);
        assert_eq!(theirs, none.replace(fake, number));
    }
    // previewed too
    for number in [numbers[0].as_str(), fake] {
        let reply =
            s.g.run_as(
                &who("mia"),
                "approval.approve",
                &request(named(number)),
                None,
                true,
            )
            .await;
        assert_eq!(whole(&reply), none.replace(fake, number));
    }
    // whoever has no permission to read requests is told no more by one that exists
    let without = whole(&get(&s, "ann", fake).await);
    assert_eq!(whole(&get(&s, "ann", &numbers[0]).await), without);
    // nor whoever may not decide at all: refused for the permission, before anyone looks for the request
    for command in ["approval.approve", "approval.reject"] {
        let mut said = Vec::new();
        for number in [numbers[0].as_str(), numbers[2].as_str(), fake] {
            let reply = run(
                &s.g,
                "ann",
                command,
                named(number),
                &format!("ann-{command}-{number}"),
            )
            .await;
            assert_eq!(
                reply.error_body().unwrap().code,
                ErrorCode::Forbidden,
                "{reply:?}"
            );
            said.push(whole(&reply));
        }
        said.dedup();
        assert_eq!(said.len(), 1, "{command}: {said:?}");
    }
}

/// Found by who proposed it, and by whoever may read or decide it at every unit it lands in; one that lands in no unit
/// is found by whoever may read requests.
#[tokio::test]
async fn a_request_is_found_by_its_people() {
    let s = shop().await;
    let [pending, _, committed] = requests(&s).await;
    for actor in ["bob", "ben", "max", "owner"] {
        for number in [&pending, &committed] {
            let reply = get(&s, actor, number).await;
            assert!(reply.is_ok(), "{actor} {number}: {reply:?}");
            assert_eq!(reply.result_value().unwrap()["inputs"]["location"], "LOC-B");
        }
    }
    // its proposer finds it, and is told what they were told before
    let own = run(
        &s.g,
        "bob",
        "approval.approve",
        json!({"request": pending}),
        "bob-ok",
    )
    .await;
    assert_eq!(
        own.error_body().unwrap().code,
        ErrorCode::Forbidden,
        "{own:?}"
    );
    // decided already: told so to its people
    let again = run(
        &s.g,
        "ben",
        "approval.approve",
        json!({"request": committed}),
        "ben-3",
    )
    .await;
    assert_eq!(
        again.error_body().unwrap().rule.as_ref().unwrap().id,
        "approval.not-pending",
        "{again:?}"
    );
    // over two shops: every unit counts. (No command here is held over two units, so the row is given them.)
    sqlx::query(
        "update control.pending_command set units = array(select id::text from foundation.org_unit where code in ('SHOP-A', 'SHOP-B')) \
          where number = $1",
    )
    .bind(&pending)
    .execute(&s.db.owner)
    .await
    .unwrap();
    for (actor, finds) in [("mia", false), ("ben", false), ("max", true), ("bob", true)] {
        assert_eq!(get(&s, actor, &pending).await.is_ok(), finds, "{actor}");
    }
    ok(
        &s.g,
        "max",
        "approval.approve",
        json!({"request": pending}),
        "max-ok",
    )
    .await;
    // a customer lands in no unit
    ok(
        &s.g,
        "owner",
        "rule.set",
        json!({"code": "customer.check", "applies_to": "command:party.add", "effect": "approval", "condition": "true",
               "roles": ["staff"]}),
        "r-customer",
    )
    .await;
    let reply = run(
        &s.g,
        "bob",
        "party.add",
        json!({"code": "P-NEW", "kind": "person", "name": "New", "roles": ["customer"]}),
        "bob-new",
    )
    .await;
    let number = reply.error_body().unwrap().facts["request"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(get(&s, "mia", &number).await.is_ok());
}

/// Who asked, and works at another shop by the time they send it again, hears that it is done, and not the number of what it made.
#[tokio::test]
async fn a_booked_request_names_its_document_to_who_reaches_it() {
    let s = shop().await;
    requests(&s).await;
    let again = async || {
        let lost = json!({"location": "LOC-B", "reason": "lost", "lines": [{"sku": "BAG-1", "quantity": "3"}]});
        let reply = run(&s.g, "bob", "stock.adjust", lost, "bob-3").await;
        assert!(reply.is_ok() && reply.is_replayed(), "{reply:?}");
        reply.result_value().unwrap()["documents"].clone()
    };
    let made: String = sqlx::query_scalar(
        "select number from kernel.document where doc_type = 'stock_adjustment'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(again().await, json!([made]));
    let grant: String = sqlx::query_scalar(
        "select g.id::text from control.role_grant g join foundation.actor a on a.business_id = g.business_id and a.id = g.actor_id \
          where a.code = 'bob'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    for (command, inputs) in [
        ("role.revoke", json!({"grant": grant})),
        (
            "role.grant",
            json!({"actor": "bob", "role": "staff", "units": ["SHOP-A"]}),
        ),
    ] {
        ok(
            &s.g,
            "owner",
            command,
            inputs,
            &format!("bob-moves-{command}"),
        )
        .await;
    }
    assert_eq!(again().await, json!([]));
}

/// The locations named by the refusal to close a variant are the session's own; else it names none.
#[tokio::test]
async fn variant_close_names_only_a_location_in_sight() {
    let s = shop().await;
    managers(&s).await;
    ok(
        &s.g,
        "owner",
        "item.add",
        json!({"code": "HAT", "name": "Hat", "kind": "good", "season": "core", "variants": [{"sku": "HAT-1"}]}),
        "i-hat",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-A", "supplier": "P-SUPPLY", "lines": [{"sku": "HAT-1", "quantity": "7", "unit_cost": "20.00"}]}),
        "r-hat",
    )
    .await;
    let close = async |actor: &str, sku: &str| {
        let reply = run(
            &s.g,
            actor,
            "variant.close",
            json!({"sku": sku}),
            &format!("c-{actor}-{sku}"),
        )
        .await;
        let e = reply.error_body().unwrap().clone();
        assert_eq!(reply.exit_code(), 2, "{e:?}");
        assert_eq!(e.rule.as_ref().unwrap().id, "variant.close-empty");
        (e.message.clone(), json!(e.facts).to_string())
    };
    // held at every shop: the first the session sees, not the first there is
    let (told, facts) = close("ben", "SHOE-38").await;
    assert!(told.starts_with("LOC-B still holds 10"), "{told}");
    assert!(!facts.contains("LOC-A"), "{facts}");
    // held at a shop out of sight only: neither which nor how many
    let (told, facts) = close("ben", "HAT-1").await;
    assert_eq!(told, "HAT-1 is still held at a location you do not see");
    assert_eq!(facts, json!({"sku": "HAT-1"}).to_string());
    // in sight, as before
    for actor in ["mia", "owner"] {
        let (told, _) = close(actor, "HAT-1").await;
        assert!(told.starts_with("LOC-A still holds 7"), "{actor}: {told}");
    }
}

/// The open tasks an actor lists, by the location or the kind they are about.
async fn listed(s: &Shop, principal: &Principal) -> Vec<String> {
    let reply =
        s.g.read_as(principal, "task.list", &Default::default())
            .await;
    let mut about: Vec<String> = reply
        .result_value()
        .unwrap_or_else(|| panic!("{}: {reply:?}", principal.actor))["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|task| {
            let subject = &task["subject"];
            let at = subject["location"]
                .as_str()
                .or(subject["account"].as_str())
                .unwrap_or("-");
            format!("{} {at}", task["kind"].as_str().unwrap())
        })
        .collect();
    about.sort();
    about
}

/// A task is listed to who sees the location it names and reaches the event that caused it: a reorder task's sentence
/// says what the location holds. One that names neither belongs to the whole business.
#[tokio::test]
async fn a_task_of_another_shop_is_not_listed() {
    let s = shop().await;
    managers(&s).await;
    for shop in ["A", "B"] {
        ok(
            &s.g,
            "owner",
            "reorder.set",
            json!({"sku": "BAG-1", "location": format!("LOC-{shop}"), "min_qty": "12", "target_qty": "20"}),
            &format!("ro-{shop}"),
        )
        .await;
    }
    s.g.run_job("stock.reorder-night", "test").await.unwrap();
    // as the job opens them: a balance of LOC-B that does not reconcile, a follow-up of a sale of SHOP-B refused, and a
    // break of the chain
    let sold = sale(&s, "owner", "B", "SHOE-38", "60.00", None, "cause").await;
    for (kind, subject) in [
        (
            "reconcile",
            json!({"account": "LOC-B", "sku": "BAG-1", "figure": "quantity_posted"}),
        ),
        (
            "follow-up",
            json!({"command": "party.update", "inputs": {"code": "P-AMY"}}),
        ),
        ("chain", json!({"at": 1, "problem": "none"})),
        // a document named: an imported order whose tax differs will name its sale so
        (
            "flag",
            json!({"document": sold, "stated_minor": 9, "worked_out_minor": 12}),
        ),
    ] {
        sqlx::query(
            "insert into control.task (business_id, kind, subject, sentence, created_event_id) \
             select v.business_id, $1, case when $1 = 'follow-up' then $2 || jsonb_build_object('cause_event', v.id) else $2 end, \
                    'a test''s task', v.id from kernel.event v where v.idempotency_key = 'cause'",
        )
        .bind(kind)
        .bind(subject)
        .execute(&s.db.owner)
        .await
        .unwrap();
    }
    ok(
        &s.g,
        "owner",
        "actor.add",
        json!({"code": "ann-agent", "kind": "agent", "for": "ann"}),
        "a-agent",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "role.grant",
        json!({"actor": "ann-agent", "role": "assistant-agent", "units": ["SHOP-A", "SHOP-B"]}),
        "g-agent",
    )
    .await;
    let a = ["chain -", "reorder LOC-A"];
    let b = [
        "chain -",
        "flag -",
        "follow-up -",
        "reconcile LOC-B",
        "reorder LOC-B",
    ];
    let all = [
        "chain -",
        "flag -",
        "follow-up -",
        "reconcile LOC-B",
        "reorder LOC-A",
        "reorder LOC-B",
    ];
    assert_eq!(listed(&s, &who("ann")).await, a);
    assert_eq!(listed(&s, &who("mia")).await, a);
    assert_eq!(listed(&s, &who("ben")).await, b);
    assert_eq!(listed(&s, &who("max")).await, all);
    assert_eq!(listed(&s, &who("owner")).await, all);
    // an agent sees no more than its person does, though its own grant reaches both shops
    let agent = Principal {
        actor: "ann-agent".into(),
        kind: "agent".into(),
        on_behalf_of: Some("ann".into()),
    };
    assert_eq!(listed(&s, &agent).await, a);
}

/// `task.close`, where a business gives it at a unit: another shop's task is not there.
#[tokio::test]
async fn a_task_of_another_shop_is_not_found_by_its_closing() {
    let s = shop().await;
    managers(&s).await;
    ok(
        &s.g,
        "owner",
        "permission.set",
        json!({"role": "manager", "resource": "command:task.close", "scope": "unit"}),
        "perm-task",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "reorder.set",
        json!({"sku": "BAG-1", "location": "LOC-B", "min_qty": "12", "target_qty": "20"}),
        "ro-b",
    )
    .await;
    s.g.run_job("stock.reorder-night", "test").await.unwrap();
    let task: String =
        sqlx::query_scalar("select id::text from control.task where kind = 'reorder'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    let close = |named: &str| json!({"task": named, "note": "ordered"});
    let fake = "00000000-0000-7000-8000-000000000000";
    as_if_none(&s, "mia", "task.close", &task, fake, close).await;
    ok(&s.g, "ben", "task.close", close(&task), "t-ben").await;
}

async fn feed(s: &Shop, actor: &str, inputs: Value) -> Value {
    let reply =
        s.g.read_as(&who(actor), "event.list", inputs.as_object().unwrap())
            .await;
    reply
        .result_value()
        .unwrap_or_else(|| panic!("{actor}: {reply:?}"))
        .clone()
}

fn keys(feed: &Value) -> Vec<&str> {
    feed["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|event| event["key"].as_str().unwrap())
        .collect()
}

/// Where a business gives `event.list` at a unit, the feed holds that unit's events: another shop's, one over both and
/// one of no unit (a customer, a held request with what it asks) are not in it. Whoever sees everything sees it all.
#[tokio::test]
async fn the_feed_of_one_shop_holds_its_events_only() {
    let s = shop().await;
    managers(&s).await;
    for role in ["manager", "seller"] {
        ok(
            &s.g,
            "owner",
            "permission.set",
            json!({"role": role, "resource": "read:event.list", "scope": if role == "seller" { "own" } else { "unit" }}),
            &format!("perm-events-{role}"),
        )
        .await;
    }
    let after = events(&s).await;
    sale(&s, "owner", "A", "SHOE-38", "60.00", None, "at-a").await;
    sale(&s, "owner", "B", "SHOE-38", "60.00", None, "at-b").await;
    sale(&s, "sam", "B", "SHOE-39", "65.00", None, "sams").await;
    ok(
        &s.g,
        "owner",
        "stock.move",
        moved("LOC-A", "LOC-B", false, 1),
        "both",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "stock.move",
        moved("LOC-A", "LOC-B", true, 1),
        "sent",
    )
    .await;
    let customer = json!({"code": "P-NEW", "kind": "person", "name": "New", "roles": ["customer"]});
    ok(&s.g, "owner", "party.add", customer, "no-unit").await;
    let lost = json!({"location": "LOC-A", "reason": "lost", "lines": [{"sku": "BAG-1", "quantity": "1"}]});
    let held = run(&s.g, "ann", "stock.adjust", lost, "held").await;
    assert_eq!(held.error_body().unwrap().code, ErrorCode::NeedsApproval);
    let mut inputs = json!({"after": after});
    assert_eq!(
        keys(&feed(&s, "mia", inputs.clone()).await),
        ["at-a", "sent"]
    );
    assert_eq!(
        keys(&feed(&s, "ben", inputs.clone()).await),
        ["at-b", "sams"]
    );
    assert_eq!(
        keys(&feed(&s, "max", inputs.clone()).await),
        ["at-a", "at-b", "sams", "both", "sent"]
    );
    assert_eq!(keys(&feed(&s, "sam", inputs.clone()).await), ["sams"]);
    let all = feed(&s, "owner", inputs.clone()).await;
    assert_eq!(
        keys(&all)[..6],
        ["at-a", "at-b", "sams", "both", "sent", "no-unit"]
    );
    assert_eq!(keys(&all).len(), 7, "and the request");
    // a page is full of what may be seen, and the next begins after it
    inputs["limit"] = json!(1);
    let first = feed(&s, "ben", inputs).await;
    assert_eq!(keys(&first), ["at-b"]);
    let next = json!({"cursor": first["next_cursor"], "limit": 1});
    assert_eq!(keys(&feed(&s, "ben", next).await), ["sams"]);
}

/// A business where very much happens at another shop: 12,000 events that mia may not see lie between two of her own. She gets
/// both within a few pages, none of which looks further than its stretch, and an empty one says that there is more.
#[tokio::test]
async fn a_page_with_nothing_of_theirs_goes_on() {
    let s = shop().await;
    managers(&s).await;
    ok(
        &s.g,
        "owner",
        "permission.set",
        json!({"role": "manager", "resource": "read:event.list", "scope": "unit"}),
        "perm-events",
    )
    .await;
    let after = events(&s).await;
    sale(&s, "owner", "A", "SHOE-38", "60.00", None, "first").await;
    // written straight to the table, as only a test may: events of no unit, which she does not see
    let written = sqlx::query(
        "insert into kernel.event (business_id, seq, command, inputs, result, actor_id, idempotency_key, correlation_id, \
                                   prev_hash, hash, hash_alg) \
         select l.business_id, l.seq + n, 'party.add', '{}', '{}', l.actor_id, 'many-' || n, 'many', l.hash, l.hash, l.hash_alg \
           from (select * from kernel.event order by seq desc limit 1) l, generate_series(1, 12000) n",
    )
    .execute(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(written.rows_affected(), 12_000);
    sale(&s, "owner", "A", "SHOE-38", "60.00", None, "second").await;
    let (mut asked, mut seen, mut pages) = (json!({"after": after}), Vec::new(), Vec::new());
    for _ in 0..9 {
        let page = feed(&s, "mia", asked).await;
        seen.extend(keys(&page).into_iter().map(str::to_string));
        let looked = page["through"].as_i64().unwrap();
        pages.push((keys(&page).len(), looked, page["more"] == json!(true)));
        if page["more"] == json!(false) {
            assert!(page["next_cursor"].is_null(), "{page}");
            break;
        }
        asked = json!({"cursor": page["next_cursor"]});
    }
    assert_eq!(seen, ["first", "second"], "{pages:?}");
    assert_eq!(
        pages,
        [
            (1, after + 5_000, true),
            (0, after + 10_000, true),
            (1, after + 12_002, false)
        ],
        "how many, how far, and whether there is more"
    );
    // with time to wait it goes on by itself
    let waited = feed(&s, "mia", json!({"after": after + 1, "wait": 20})).await;
    assert_eq!(keys(&waited), ["second"]);
    // the owner meets no bound: a full page, and then the rest of it
    let page = feed(&s, "owner", json!({"after": after, "limit": 1000})).await;
    assert_eq!(
        (keys(&page).len(), &page["through"]),
        (1000, &json!(after + 1000))
    );
}

/// A wait ends at the session's own next event, not at another shop's.
#[tokio::test]
async fn a_wait_ends_at_an_event_in_reach() {
    let s = shop().await;
    managers(&s).await;
    ok(
        &s.g,
        "owner",
        "permission.set",
        json!({"role": "manager", "resource": "read:event.list", "scope": "unit"}),
        "perm-events",
    )
    .await;
    let after = events(&s).await;
    let sales = async {
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        sale(&s, "owner", "B", "SHOE-38", "60.00", None, "at-b").await;
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        sale(&s, "owner", "A", "SHOE-38", "60.00", None, "at-a").await;
    };
    let begun = std::time::Instant::now();
    let (seen, ()) = tokio::join!(feed(&s, "mia", json!({"after": after, "wait": 20})), sales);
    assert_eq!(keys(&seen), ["at-a"]);
    let took = begun.elapsed();
    assert!(
        took.as_secs() < 12,
        "it came at once, not when the time was up: {took:?}"
    );
}

/// An entry's own unit counts, also where the event neither made nor moved its document. No command makes such an event today: it
/// is written straight to the tables, as only a test may, so that one that comes later is not hidden or shown by mistake.
#[tokio::test]
async fn an_entry_counts_by_its_own_unit() {
    let s = shop().await;
    managers(&s).await;
    ok(
        &s.g,
        "owner",
        "permission.set",
        json!({"role": "manager", "resource": "read:event.list", "scope": "unit"}),
        "perm-events",
    )
    .await;
    sale(&s, "owner", "A", "SHOE-38", "60.00", None, "at-a").await;
    sale(&s, "owner", "B", "SHOE-38", "60.00", None, "at-b").await;
    let after = events(&s).await;
    for (shop, key) in [("at-a", "bare-a"), ("at-b", "bare-b")] {
        let written = sqlx::query(
            "with made as (insert into kernel.event (business_id, seq, command, inputs, result, actor_id, idempotency_key, \
                                                     correlation_id, prev_hash, hash, hash_alg) \
                           select l.business_id, l.seq + 1, 'journal.post', '{}', '{}', l.actor_id, $2, 'bare', l.hash, l.hash, l.hash_alg \
                             from kernel.event l order by l.seq desc limit 1 returning business_id, id) \
             insert into kernel.entry (business_id, event_id, kind, phase, effective_at, document_id) \
             select m.business_id, m.id, 'money', 'posted', now(), e.document_id \
               from made m, (select e.document_id from kernel.entry e join kernel.event v on v.id = e.event_id \
                              where v.idempotency_key = $1 limit 1) e",
        )
        .bind(shop)
        .bind(key)
        .execute(&s.db.owner)
        .await
        .unwrap();
        assert_eq!(written.rows_affected(), 1);
    }
    let asked = json!({"after": after});
    assert_eq!(keys(&feed(&s, "mia", asked.clone()).await), ["bare-a"]);
    assert_eq!(keys(&feed(&s, "ben", asked.clone()).await), ["bare-b"]);
    assert_eq!(keys(&feed(&s, "owner", asked).await), ["bare-a", "bare-b"]);
}

/// An order's reference taken at another shop: that it is taken, not by which document.
#[tokio::test]
async fn a_reference_taken_out_of_reach_names_no_document() {
    let s = shop().await;
    let order = |shop: &str| {
        let mut inputs = sold_at(&format!("LOC-{shop}"), 1);
        inputs["source"] = json!("shop-export");
        inputs["outside_ref"] = json!("#1042");
        inputs
    };
    let first = number_of(&ok(&s.g, "owner", "sale.record", order("B"), "b").await);
    let theirs = run(&s.g, "ann", "sale.record", order("A"), "a").await;
    let e = theirs.error_body().unwrap();
    assert_eq!(e.rule.as_ref().unwrap().id, "document.outside-ref-taken");
    assert_eq!(e.message, "shop-export #1042 is already recorded");
    assert!(!whole(&theirs).contains(&first), "{e:?}");
    let own = run(&s.g, "owner", "sale.record", order("A"), "o").await;
    assert!(whole(&own).contains(&first), "{own:?}");
}

/// Who sees everything reads the feed as it was: the query of before, word for word, and what the owner and the
/// accountant are given now are the same rows, moments and hashes too.
#[tokio::test]
async fn who_sees_everything_reads_the_feed_as_it_was() {
    let s = shop().await;
    managers(&s).await;
    ok(
        &s.g,
        "owner",
        "actor.add",
        json!({"code": "acc", "kind": "person"}),
        "a-acc",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "role.grant",
        json!({"actor": "acc", "role": "accountant", "units": ["ROOT"]}),
        "g-acc",
    )
    .await;
    sale(&s, "owner", "A", "SHOE-38", "60.00", None, "at-a").await;
    sale(&s, "sam", "B", "SHOE-39", "65.00", None, "sams").await;
    ok(
        &s.g,
        "owner",
        "stock.move",
        moved("LOC-A", "LOC-B", false, 1),
        "both",
    )
    .await;
    let lost = json!({"location": "LOC-A", "reason": "lost", "lines": [{"sku": "BAG-1", "quantity": "1"}]});
    let held = run(&s.g, "ann", "stock.adjust", lost, "held").await;
    assert_eq!(held.error_body().unwrap().code, ErrorCode::NeedsApproval);
    let before: Vec<Value> = sqlx::query_scalar(
        "select jsonb_build_object('seq', e.seq, 'command', e.command, 'key', e.idempotency_key, 'actor', a.code, \
                'recorded_at', e.recorded_at::text, 'reason', e.reason, 'inputs', e.inputs, 'result', e.result, \
                'hash', encode(e.hash, 'hex'), 'hash_alg', e.hash_alg, \
                'reverses', (select o.idempotency_key from kernel.event o where o.business_id = e.business_id and o.id = e.reverses_event_id), \
                'for', p.code) \
           from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
           left join foundation.actor p on p.business_id = e.business_id and p.id = e.on_behalf_of \
          order by e.seq limit 1000",
    )
    .fetch_all(&s.db.app)
    .await
    .unwrap();
    assert!(before.len() > 20, "{} events", before.len());
    for actor in ["owner", "acc"] {
        let now = feed(&s, actor, json!({"limit": 1000})).await;
        assert_eq!(now["events"], json!(before), "{actor}");
    }
}

/// Goods sent by one shop and arrived at another: `event.reverse` refuses to undo the sending, as it is linked, and names the
/// arrival only to who sees it. A refund here of a sale there touches both shops, so who sees one of them finds no such event.
#[tokio::test]
async fn a_linked_document_out_of_reach_is_not_named() {
    let s = shop().await;
    managers(&s).await;
    let undo = async |who: &str, event: &str| {
        run(
            &s.g,
            who,
            "event.reverse",
            json!({"event": event}),
            &format!("undo-{event}-{who}"),
        )
        .await
    };
    let goods = moved("LOC-A", "LOC-B", true, 1);
    let sent = number_of(&ok(&s.g, "owner", "stock.move", goods, "sent").await);
    let arrived = number_of(&ok(&s.g, "ben", "stock.move", json!({"of": sent}), "arrived").await);
    assert_ne!(sent, arrived);
    let theirs = undo("mia", "sent").await;
    let e = theirs.error_body().unwrap();
    assert_eq!(e.rule.as_ref().unwrap().id, "event.reverse-linked", "{e:?}");
    assert!(whole(&theirs).contains(&sent), "her own is named: {e:?}");
    assert!(!whole(&theirs).contains(&arrived), "{e:?}");
    assert!(whole(&undo("owner", "sent").await).contains(&arrived));

    let sold = sale(&s, "owner", "B", "SHOE-38", "60.00", None, "sold").await;
    let back = json!({"of": sold, "lines": [{"sku": "SHOE-38", "quantity": "1"}], "restock": true, "location": "LOC-A",
                      "payments": [{"method": "cash", "amount": "60.00"}]});
    ok(&s.g, "owner", "refund.record", back, "back").await;
    let theirs = undo("mia", "back").await;
    assert_eq!(
        theirs.error_body().unwrap().message,
        "there is no event back"
    );
    assert!(whole(&undo("owner", "back").await).contains(&sold));
}

/// A shop that closes is told how many of its invoices are not paid, and how many requests wait there: neither can be done there any
/// more (M8).
#[tokio::test]
async fn a_shop_that_closes_names_its_unpaid_invoices() {
    let s = shop().await;
    for (n, paid) in [("60.00", "60.00"), ("65.00", "10.00"), ("70.00", "")] {
        let invoice =
            json!({"party": "P-AMY", "location": "LOC-B", "lines": [line("SHOE-38", "1", n)]});
        let number =
            number_of(&ok(&s.g, "owner", "invoice.issue", invoice, &format!("i-{n}")).await);
        if !paid.is_empty() {
            ok(
                &s.g,
                "owner",
                "payment.record",
                json!({"invoice": number, "method": "bank", "amount": paid}),
                &format!("p-{n}"),
            )
            .await;
        }
    }
    let bob = json!({"code": "bob", "kind": "person"});
    ok(&s.g, "owner", "actor.add", bob, "a-bob").await;
    let staff = json!({"actor": "bob", "role": "staff", "units": ["SHOP-B"]});
    ok(&s.g, "owner", "role.grant", staff, "g-bob").await;
    let lost = json!({"location": "LOC-B", "reason": "lost", "lines": [{"sku": "BAG-1", "quantity": "1"}]});
    let waits = run(&s.g, "bob", "stock.adjust", lost, "w-1").await;
    assert_eq!(
        waits.error_body().unwrap().code,
        ErrorCode::NeedsApproval,
        "{waits:?}"
    );
    let all = json!({"from": "LOC-B", "to": "LOC-C", "lines": [
        {"sku": "SHOE-38", "quantity": "7"}, {"sku": "SHOE-39", "quantity": "10"}, {"sku": "BAG-1", "quantity": "10"}]});
    ok(&s.g, "owner", "stock.move", all, "out").await;
    let closed = ok(
        &s.g,
        "owner",
        "unit.close",
        json!({"unit": "SHOP-B"}),
        "c-b",
    )
    .await;
    assert_eq!(closed["unpaid_invoices"], 2, "{closed}");
    assert_eq!(closed["waiting_requests"], 1, "{closed}");
    let all = json!({"from": "LOC-A", "to": "LOC-C", "lines": [
        {"sku": "SHOE-38", "quantity": "10"}, {"sku": "SHOE-39", "quantity": "10"}, {"sku": "BAG-1", "quantity": "10"}]});
    ok(&s.g, "owner", "stock.move", all, "out-a").await;
    let closed = ok(
        &s.g,
        "owner",
        "unit.close",
        json!({"unit": "SHOP-A"}),
        "c-a",
    )
    .await;
    assert!(
        closed.get("unpaid_invoices").is_none() && closed.get("waiting_requests").is_none(),
        "{closed}"
    );
}

/// SHOP-B sold two pairs at 60.00 and one at 180.00 and issued two invoices of 65.00, then it was emptied and closed: the numbers.
async fn sold_and_closed(s: &Shop) -> (Vec<String>, Vec<String>) {
    let (mut sales, mut invoices) = (Vec::new(), Vec::new());
    for (n, price) in ["60.00", "60.00", "180.00"].into_iter().enumerate() {
        sales.push(sale(s, "owner", "B", "SHOE-38", price, None, &format!("s-{n}")).await);
    }
    for n in 0..2 {
        let invoice = json!({"party": "P-AMY", "location": "LOC-B", "lines": [line("SHOE-38", "1", "65.00")]});
        invoices.push(number_of(
            &ok(&s.g, "owner", "invoice.issue", invoice, &format!("i-{n}")).await,
        ));
    }
    let all = json!({"from": "LOC-B", "to": "LOC-C", "lines": [
        {"sku": "SHOE-38", "quantity": "5"}, {"sku": "SHOE-39", "quantity": "10"}, {"sku": "BAG-1", "quantity": "10"}]});
    ok(&s.g, "owner", "stock.move", all, "out").await;
    ok(
        &s.g,
        "owner",
        "unit.close",
        json!({"unit": "SHOP-B"}),
        "closed",
    )
    .await;
    (sales, invoices)
}

/// A refund of one pair, as its inputs.
fn one_back(of: &str, location: Option<&str>, restock: bool, paid: Option<&str>) -> Value {
    let mut inputs =
        json!({"of": of, "restock": restock, "lines": [{"sku": "SHOE-38", "quantity": "1"}]});
    if let Some(location) = location {
        inputs["location"] = json!(location);
    }
    if let Some(amount) = paid {
        inputs["payments"] = json!([{"method": "cash", "amount": amount}]);
    }
    inputs
}

fn refused_as_closed(reply: &Reply, says: &str) {
    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some("unit.closed"),
        "{reply:?}"
    );
    assert!(error.message.contains(says), "{reply:?}");
}

/// The unit a paper stands in.
async fn unit_of(s: &Shop, number: &str) -> String {
    sqlx::query_scalar(
        "select u.code from kernel.document d join foundation.org_unit u on u.id = d.org_unit_id where d.number = $1",
    )
    .bind(number)
    .fetch_one(&s.db.owner)
    .await
    .unwrap()
}

/// What a closed shop sold comes back to any shop that takes it, by the number on the receipt: the refund is that shop's paper. While
/// the shop was open, and of a shop that is, it is found by nobody else; and the sale itself is not shown (M8, finding of 26 December).
#[tokio::test]
async fn what_a_closed_shop_sold_comes_back_to_another() {
    let s = shop().await;
    let (sales, invoices) = sold_and_closed(&s).await;
    let open = sale(&s, "owner", "C", "SHOE-38", "60.00", None, "s-open").await;
    let to_a = |of: &str| one_back(of, Some("LOC-A"), true, Some("60.00"));
    as_if_none(&s, "ann", "refund.record", &open, &made_up(&open), to_a).await;
    // by its number, as the customer holds it, not by the key of the command
    let by_key = run(&s.g, "ann", "refund.record", to_a("s-0"), "k-0").await;
    assert_eq!(
        by_key.error_body().unwrap().code,
        ErrorCode::Invalid,
        "{by_key:?}"
    );
    let back = ok(&s.g, "ann", "refund.record", to_a(&sales[0]), "k-1").await;
    assert_eq!(unit_of(&s, &number_of(&back)).await, "SHOP-A");
    // its sales go down for another shop's sale: the answer says whose
    assert_eq!(back["closed_unit"], "SHOP-B", "{back}");
    // an exchange the same, both its papers
    let exchange = json!({"of": sales[1], "location": "LOC-A", "returns": [{"sku": "SHOE-38", "quantity": "1"}],
                          "lines": [line("SHOE-39", "1", "60.00")], "payments": [{"method": "cash", "amount": "0.00"}]});
    let exchanged = ok(&s.g, "ann", "exchange.record", exchange, "k-2").await;
    assert_eq!(exchanged["closed_unit"], "SHOP-B", "{exchanged}");
    for paper in ["refund", "sale"] {
        assert_eq!(
            unit_of(&s, exchanged[paper].as_str().unwrap()).await,
            "SHOP-A"
        );
    }
    // an invoice nobody paid: what is owed goes
    let credited = ok(
        &s.g,
        "ann",
        "refund.record",
        one_back(&invoices[0], Some("LOC-A"), true, None),
        "k-3",
    )
    .await;
    assert_eq!(credited["owed_minor"], 0, "{credited}");
    // the shop's own paper is no more seen than before
    let seen =
        s.g.read_as(
            &who("ann"),
            "document.get",
            json!({"number": sales[0]}).as_object().unwrap(),
        )
        .await;
    assert!(!seen.is_ok(), "{seen:?}");
    // what ann took back ann can undo: it is SHOP-A's
    ok(
        &s.g,
        "ann",
        "refund.reverse",
        json!({"refund": number_of(&back)}),
        "k-4",
    )
    .await;
}

/// Goods back on a shelf need the shelf; money back without goods, and without a shop, is the owner's (M8).
#[tokio::test]
async fn a_closed_shop_s_refund_without_a_place_is_the_owner_s() {
    let s = shop().await;
    let (sales, _) = sold_and_closed(&s).await;
    let nowhere = one_back(&sales[0], None, true, Some("60.00"));
    refused_as_closed(
        &run(&s.g, "owner", "refund.record", nowhere, "k-1").await,
        "name the location that takes the goods back",
    );
    let gone = one_back(&sales[0], None, false, Some("60.00"));
    let ann = run(&s.g, "ann", "refund.record", gone.clone(), "k-2").await;
    assert_eq!(
        ann.error_body().unwrap().code,
        ErrorCode::Forbidden,
        "{ann:?}"
    );
    let owner = ok(&s.g, "owner", "refund.record", gone, "k-3").await;
    assert_eq!(unit_of(&s, &number_of(&owner)).await, "ROOT");
}

/// What a customer owes a closed shop is paid to who takes payments for the unit above it; one that will not be paid is refunded, as
/// a void would put its goods back into the closed shop (M8).
#[tokio::test]
async fn a_closed_shop_s_invoice_is_paid_above_it() {
    let s = shop().await;
    let (_, invoices) = sold_and_closed(&s).await;
    let pay = json!({"invoice": invoices[0], "method": "bank", "amount": "65.00"});
    as_if_none(
        &s,
        "ann",
        "payment.record",
        &invoices[0],
        &made_up(&invoices[0]),
        |named| json!({"invoice": named, "method": "bank", "amount": "65.00"}),
    )
    .await;
    let paid = ok(&s.g, "owner", "payment.record", pay, "k-1").await;
    assert_eq!(
        (&paid["closed_unit"], &paid["invoice_status"]),
        (&json!("SHOP-B"), &json!("paid"))
    );
    assert_eq!(unit_of(&s, &number_of(&paid)).await, "ROOT");
    ok(
        &s.g,
        "owner",
        "payment.reverse",
        json!({"payment": number_of(&paid)}),
        "k-2",
    )
    .await;
    let void = json!({"invoice": invoices[1]});
    refused_as_closed(
        &run(&s.g, "owner", "invoice.void", void.clone(), "k-3").await,
        "Refund it instead",
    );
    // opened again it is voided as ever, and its sales are its own again
    ok(&s.g, "owner", "unit.open", json!({"unit": "SHOP-B"}), "k-4").await;
    ok(&s.g, "owner", "invoice.void", void, "k-5").await;
}

/// A limit a day is the person's, whatever shop the papers were of: a closed shop's sale taken back counts with the others (M8).
#[tokio::test]
async fn a_closed_shop_s_refund_counts_in_the_day_s_limit() {
    let s = shop().await;
    let (sales, _) = sold_and_closed(&s).await;
    let own = sale(&s, "owner", "A", "SHOE-38", "60.00", None, "s-a").await;
    let role = json!({"code": "returns", "name": "Returns", "for_kind": "person"});
    ok(&s.g, "owner", "role.add", role, "r").await;
    let once = json!({"role": "returns", "resource": "command:refund.record", "scope": "unit",
                      "limits": {"per_day": "1"}});
    ok(&s.g, "owner", "permission.set", once, "p").await;
    let tim = json!({"code": "tim", "kind": "person"});
    ok(&s.g, "owner", "actor.add", tim, "a").await;
    let grant = json!({"actor": "tim", "role": "returns", "units": ["SHOP-A"]});
    ok(&s.g, "owner", "role.grant", grant, "g").await;
    let to_a = |of: &str| one_back(of, Some("LOC-A"), true, Some("60.00"));
    let first = ok(&s.g, "tim", "refund.record", to_a(&sales[0]), "k-1").await;
    assert!(first["closed_unit"] == "SHOP-B", "{first}");
    let second = run(&s.g, "tim", "refund.record", to_a(&own), "k-2").await;
    let error = second.error_body().unwrap_or_else(|| panic!("{second:?}"));
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some("access.limit-per-day"),
        "{second:?}"
    );
    // a paper of a shop that is open names no closed one
    let mine = ok(&s.g, "owner", "refund.record", to_a(&own), "k-3").await;
    assert!(mine.get("closed_unit").is_none(), "{mine}");
}

/// What the till guard holds, it holds of a closed shop's sale too, and who decides is of the shop that takes the goods back: not of
/// the shop that sold (M8).
#[tokio::test]
async fn a_closed_shop_s_dear_sale_waits_for_the_manager_who_takes_it_back() {
    let s = shop().await;
    managers(&s).await;
    let (sales, _) = sold_and_closed(&s).await;
    let dear = one_back(&sales[2], Some("LOC-A"), true, Some("180.00"));
    let reply = run(&s.g, "ann", "refund.record", dear, "k-1").await;
    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(error.code, ErrorCode::NeedsApproval, "{reply:?}");
    assert!(
        error
            .rule
            .as_ref()
            .is_some_and(|rule| rule.id.contains("refund-limit")),
        "{reply:?}"
    );
    // and money back with no goods, over 20.00: nobody of the shop that sold is left to see it
    let gone = one_back(&sales[0], Some("LOC-A"), false, Some("60.00"));
    let gone = run(&s.g, "ann", "refund.record", gone, "k-2").await;
    let held = gone.error_body().unwrap_or_else(|| panic!("{gone:?}"));
    assert_eq!(held.code, ErrorCode::NeedsApproval, "{gone:?}");
    assert!(
        held.rule
            .as_ref()
            .is_some_and(|rule| rule.id.contains("refund-goods-not-back")),
        "{gone:?}"
    );
    let number = error.facts["request"].as_str().unwrap().to_string();
    let named = |number: &str| json!({"request": number});
    let none = format!("APR-999999{}", &number[9..]);
    as_if_none(&s, "ben", "approval.approve", &number, &none, named).await;
    let yes = run(&s.g, "mia", "approval.approve", named(&number), "yes").await;
    assert!(yes.is_ok(), "{yes:?}");
    let refund: String = sqlx::query_scalar(
        "select number from kernel.document where doc_type = 'refund' and status = 'posted'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(unit_of(&s, &refund).await, "SHOP-A");
}

/// Shipping given back puts nothing on a shelf, so no place is asked for: without one it is the business's paper (M8).
#[tokio::test]
async fn a_closed_shop_s_shipping_goes_back_without_a_place() {
    let s = shop().await;
    let account = json!({"code": "sales.shipping_account", "value": "SALES"});
    ok(&s.g, "owner", "setting.set", account, "ship").await;
    let sent = json!({"location": "LOC-B", "lines": [line("BAG-1", "1", "60.00")], "shipping": "5.45",
                      "shipping_tax_code": "SR", "payments": [{"method": "cash", "amount": "65.45"}]});
    let sold = number_of(&ok(&s.g, "owner", "sale.record", sent, "s").await);
    let all = json!({"from": "LOC-B", "to": "LOC-C", "lines": [
        {"sku": "SHOE-38", "quantity": "10"}, {"sku": "SHOE-39", "quantity": "10"}, {"sku": "BAG-1", "quantity": "9"}]});
    ok(&s.g, "owner", "stock.move", all, "out").await;
    let close = json!({"unit": "SHOP-B"});
    ok(&s.g, "owner", "unit.close", close, "closed").await;
    let shipping = json!({"of": sold, "restock": true, "lines": [{"line": 2}],
                          "payments": [{"method": "cash", "amount": "5.45"}]});
    let back = ok(&s.g, "owner", "refund.record", shipping, "back").await;
    assert_eq!(unit_of(&s, &number_of(&back)).await, "ROOT");
}

/// What each command that takes a location is given, but for the location itself: the input that names it, and the rest.
fn at_a_location(command: &str, place: &str) -> Option<Value> {
    let goods = json!([{"sku": "BAG-1", "quantity": "1"}]);
    let sold = json!([line("BAG-1", "1", "60.00")]);
    let cash = json!([{"method": "cash", "amount": "60.00"}]);
    let mut inputs = match command {
        "location.set" => json!({"back_orders": true}),
        "stock.receive" => json!({"supplier": "P-SUPPLY",
                                  "lines": [{"sku": "BAG-1", "quantity": "1", "unit_cost": "20.00"}]}),
        "stock.adjust" => json!({"reason": "lost", "lines": goods}),
        "stockcount.open" => json!({}),
        "reorder.set" => json!({"sku": "BAG-1", "min_qty": "2", "target_qty": "5"}),
        "sale.record" => json!({"lines": sold, "payments": cash}),
        "refund.record" => json!({"of": "S-999999", "lines": goods, "restock": true}),
        "exchange.record" => {
            json!({"of": "S-999999", "returns": goods, "lines": sold, "payments": cash})
        }
        "invoice.issue" => json!({"party": "P-AMY", "lines": sold}),
        "quote.create" => json!({"lines": sold, "valid_until": "2099-12-31"}),
        "quote.accept" => json!({"quote": "Q-999999", "as": "invoice"}),
        "stock.move" => return Some(json!({"from": place, "to": "LOC-C", "lines": goods})),
        "stock.open" => {
            return Some(
                json!({"lines": [{"location": place, "sku": "BAG-1", "quantity": "1", "unit_cost": "20.00"}]}),
            );
        }
        _ => return None,
    };
    inputs["location"] = json!(place);
    Some(inputs)
}

/// Every command that takes a location is asked where that location is (M8): whoever has one shop does nothing at another's, and
/// nothing at the business's own, which is where a location stands that was made without a unit. A new command with a location is
/// put into `at_a_location`, or this test names it.
#[tokio::test]
async fn every_command_with_a_location_lands_there() {
    let s = shop().await;
    let own = json!({"code": "LOC-OWN", "name": "The business's own shelf", "kind": "quantity"});
    ok(&s.g, "owner", "account.add", own, "own").await;
    let role = json!({"code": "all-at-a", "name": "All at A", "for_kind": "person"});
    ok(&s.g, "owner", "role.add", role, "role").await;
    let named = |inputs: &[ledger_api::InputSpec]| {
        inputs.iter().any(|input| {
            input.name == "location" || input.fields.iter().any(|field| field.name == "location")
        })
    };
    let commands: Vec<String> =
        s.g.registry()
            .commands
            .iter()
            .filter(|info| named(&info.inputs) || info.name == "stock.move")
            // the job's alone
            .filter(|info| info.name != "reorder.flag")
            .map(|info| info.name.clone())
            .collect();
    assert!(commands.len() >= 13, "{commands:?}");
    for command in &commands {
        let may =
            json!({"role": "all-at-a", "resource": format!("command:{command}"), "scope": "unit"});
        ok(&s.g, "owner", "permission.set", may, command).await;
    }
    let ali = json!({"code": "ali", "kind": "person"});
    ok(&s.g, "owner", "actor.add", ali, "ali").await;
    let grant = json!({"actor": "ali", "role": "all-at-a", "units": ["SHOP-A"]});
    ok(&s.g, "owner", "role.grant", grant, "g-ali").await;
    let outside = "it lands outside the units of its grants";
    for command in &commands {
        for place in ["LOC-B", "LOC-OWN", "LOC-A"] {
            let inputs = at_a_location(command, place)
                .unwrap_or_else(|| panic!("{command} takes a location: say what it is given"));
            let reply = run(&s.g, "ali", command, inputs, &format!("{command}-{place}")).await;
            let said = reply.error_body().map(|error| error.message.as_str());
            // at one's own shop it is refused for something else or not at all
            assert_eq!(
                said.is_some_and(|said| said.contains(outside)),
                place != "LOC-A",
                "{command} at {place}: {reply:?}"
            );
        }
    }
}
