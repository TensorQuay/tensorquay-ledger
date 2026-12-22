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
    "domain/stock-1.0.toml",
    "domain/sales-1.0.toml",
    "domain/customers-1.0.toml",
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
