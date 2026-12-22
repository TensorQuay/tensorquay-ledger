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

/// The job as the core alone makes it, reading nothing: the stock module gives it two reads, everywhere, which are taken
/// away here.
async fn a_job_that_reads_nothing(s: &Shop) {
    let taken = sqlx::query(
        "delete from control.permission where role_code = 'job' and resource like 'read:%'",
    )
    .execute(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(taken.rows_affected(), 2);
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
    ok(
        &s.g,
        "owner",
        "stock.move",
        json!({"from": "LOC-A", "to": "LOC-B", "lines": [{"sku": "SHOE-38", "quantity": "2"}]}),
        "two",
    )
    .await;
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
