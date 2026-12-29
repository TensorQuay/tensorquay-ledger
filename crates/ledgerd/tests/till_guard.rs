//! What the business gives away is judged, not what leaves the drawer (milestone M8, the till's guard; the sales pack 1.4).
//! A credit counts like money paid back, over the whole life of its paper; money goes back the way it came, or a person
//! is asked; goods sold under what they cost, too; a line's discount and the order's are one. A manager is warned with
//! the figure, not stopped. Each bound is tried at the cent and one over. Written before the pack and its facts.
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
use ledger_services::packs::{Manifest, Outcome, install, upgrade};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::process::Command;
use std::sync::Arc;

const COUNTRY: [&str; 2] = [
    "reference/ref-stock-country-1.0.toml",
    "reference/ref-sales-country-1.0.toml",
];
/// The sales pack these tests are of.
const SALES: &str = "1.4";

fn manifest(path: &str) -> Manifest {
    let text =
        std::fs::read_to_string(format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR")))
            .unwrap();
    Manifest::parse(&text).unwrap()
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

fn who(actor: &str) -> Principal {
    let (kind, person) = match actor.split_once(" for ") {
        Some((_, person)) => ("agent", Some(person.to_string())),
        None => ("person", None),
    };
    Principal {
        actor: actor.split(" for ").next().unwrap().into(),
        kind: kind.into(),
        on_behalf_of: person,
    }
}

async fn run(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Reply {
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    };
    g.run_as(&who(actor), command, &request, Some(key), false)
        .await
}

async fn ok(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, actor, command, inputs, key).await;
    assert!(reply.is_ok(), "{actor} {command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn forbidden(g: &Gate, actor: &str, command: &str, inputs: Value) {
    let reply = run(g, actor, command, inputs, &format!("no-{actor}-{command}")).await;
    assert_eq!(
        reply.error_body().map(|e| e.code),
        Some(ErrorCode::Forbidden),
        "{actor} {command}: {reply:?}"
    );
}

/// Held for a person: the rule that held it, and the request's number.
async fn held(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> (String, String) {
    let reply = run(g, actor, command, inputs, key).await;
    let e = reply
        .error_body()
        .unwrap_or_else(|| panic!("{actor} {command} {key}: not held: {reply:?}"));
    assert_eq!(e.code, ErrorCode::NeedsApproval, "{actor} {command}: {e:?}");
    (
        e.rule.as_ref().unwrap().id.clone(),
        e.facts["request"].as_str().unwrap().to_string(),
    )
}

struct Shop {
    db: TestDb,
    g: Gate,
    installer: Gate,
}

/// The shop at LOC-BUGIS, forty shoes at 26.00 in it, its sales pack at a version; `mei` manages it, `sam` is staff, `acct` keeps
/// its books; each has an assistant agent (`<person>-assistant`) and a back-office agent (`<person>-office`).
async fn shop(version: &str) -> Shop {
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
    assert!(init.status.success());
    let installer = Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    // gifts counted before the packs came: on the shelf, and without a cost
    for (code, kind) in [("LOC-GIFTS", "quantity"), ("BND-COUNTED", "boundary")] {
        let made =
            json!({"code": code, "name": code, "kind": kind, "allow_negative": kind == "boundary"});
        ok(&g, "owner", "account.add", made, code).await;
    }
    ok(
        &g,
        "owner",
        "item.add",
        json!({"code": "GIFT", "name": "Gift", "kind": "good", "variants": [{"sku": "GIFT"}]}),
        "gift",
    )
    .await;
    ok(
        &g,
        "owner",
        "journal.post",
        json!({"kind": "quantity", "lines": [
            {"account": "BND-COUNTED", "sku": "GIFT", "quantity": "-5"},
            {"account": "LOC-GIFTS", "sku": "GIFT", "quantity": "5"}]}),
        "gifts-counted",
    )
    .await;
    let domain = [
        "domain/stock-1.2.toml".to_string(),
        format!("domain/sales-{version}.toml"),
        "domain/customers-1.1.toml".to_string(),
    ];
    for path in COUNTRY.iter().map(|p| p.to_string()).chain(domain) {
        let outcome = install(&installer, &manifest(&path), false, None).await;
        assert!(
            matches!(outcome, Outcome::Installed { .. }),
            "{path}: {outcome:?}"
        );
    }
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
        ("sales.method.bank", "BANK"),
        ("sales.method.card", "CARD-CLEARING"),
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
    for (code, kind) in [("LOC-BUGIS", "shop"), ("LOC-BACK", "stockroom")] {
        ok(
            &g,
            "owner",
            "location.add",
            json!({"code": code, "name": code, "kind": kind}),
            code,
        )
        .await;
    }
    ok(
        &g,
        "owner",
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-38"}]}),
        "shoe",
    )
    .await;
    for (code, role) in [("P-SUPPLY", "supplier"), ("P-AMY", "customer")] {
        ok(
            &g,
            "owner",
            "party.add",
            json!({"code": code, "kind": "organisation", "name": code, "roles": [role]}),
            code,
        )
        .await;
    }
    ok(&g, "owner", "stock.receive", received(40), "stock-in").await;
    for (person, role) in [("mei", "manager"), ("sam", "staff"), ("acct", "accountant")] {
        ok(
            &g,
            "owner",
            "actor.add",
            json!({"code": person, "kind": "person"}),
            &format!("a-{person}"),
        )
        .await;
        ok(
            &g,
            "owner",
            "role.grant",
            json!({"actor": person, "role": role, "units": ["ROOT"]}),
            &format!("g-{person}"),
        )
        .await;
        for (agent, role) in [
            ("assistant", "assistant-agent"),
            ("office", "back-office-agent"),
        ] {
            let code = format!("{person}-{agent}");
            ok(
                &g,
                "owner",
                "actor.add",
                json!({"code": code, "kind": "agent", "for": person}),
                &format!("a-{code}"),
            )
            .await;
            ok(
                &g,
                "owner",
                "role.grant",
                json!({"actor": code, "role": role, "units": ["ROOT"]}),
                &format!("g-{code}"),
            )
            .await;
        }
    }
    Shop { db, g, installer }
}

const ASSISTANT: &str = "sam-assistant for sam";
const OFFICE: &str = "mei-office for mei";

fn received(quantity: i64) -> Value {
    json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
           "lines": [{"sku": "SHOE-38", "quantity": quantity.to_string(), "unit_cost": "26.00"}]})
}

fn line(price: &str) -> Value {
    json!({"sku": "SHOE-38", "quantity": "1", "unit_price": price, "tax_code": "SR"})
}

fn pay(method: &str, amount: &str) -> Value {
    json!({"method": method, "amount": amount})
}

/// One shoe sold, paid so.
fn sold(price: &str, payments: Vec<Value>) -> Value {
    json!({"location": "LOC-BUGIS", "lines": [line(price)], "payments": payments})
}

/// Shoes invoiced to Amy.
fn invoiced(quantity: &str, price: &str) -> Value {
    let mut one = line(price);
    one["quantity"] = json!(quantity);
    json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [one]})
}

/// Shoes given back: with no payment, against what is owed.
fn back(of: &str, quantity: &str, payments: Vec<Value>) -> Value {
    let mut given =
        json!({"of": of, "lines": [{"sku": "SHOE-38", "quantity": quantity}], "restock": true});
    if !payments.is_empty() {
        given["payments"] = json!(payments);
    }
    given
}

/// One shoe exchanged for another at this price, the difference paid so.
fn swap(of: &str, price: &str, difference: Value) -> Value {
    json!({"of": of, "returns": [{"sku": "SHOE-38", "quantity": "1"}], "lines": [line(price)],
           "payments": [difference]})
}

/// The rule that held it.
async fn waits(s: &Shop, actor: &str, command: &str, inputs: Value, key: &str) -> String {
    held(&s.g, actor, command, inputs, key).await.0
}

/// What its reply warns of, each in its words.
async fn warned(s: &Shop, actor: &str, command: &str, inputs: Value, key: &str) -> Vec<String> {
    let reply = run(&s.g, actor, command, inputs, key).await;
    assert!(reply.is_ok(), "{actor} {command} {key}: {reply:?}");
    reply
        .warnings()
        .iter()
        .filter_map(|warning| warning["message"].as_str().map(str::to_string))
        .collect()
}

/// An unpaid invoice given back pays nobody, and the customer owes nothing any more: over 150.00 a person is asked, of
/// staff and of the agent that keeps the books.
#[tokio::test]
async fn a_credit_is_judged_like_money_back() {
    let s = shop(SALES).await;
    for (n, actor) in ["sam", OFFICE].into_iter().enumerate() {
        for (price, over) in [("150.00", false), ("150.01", true), ("1000.00", true)] {
            let invoice = format!("i-{n}-{price}");
            ok(
                &s.g,
                "owner",
                "invoice.issue",
                invoiced("1", price),
                &invoice,
            )
            .await;
            let (given, key) = (back(&invoice, "1", vec![]), format!("back-{invoice}"));
            if over {
                let rule = waits(&s, actor, "refund.record", given, &key).await;
                assert_eq!(rule, "refund-limit", "{actor} {price}");
            } else {
                ok(&s.g, actor, "refund.record", given, &key).await;
            }
        }
    }
}

/// Two halves are one: what a paper has given back counts whole, credited or paid, whoever gave the first half.
#[tokio::test]
async fn two_halves_are_one() {
    let s = shop(SALES).await;
    ok(
        &s.g,
        "owner",
        "invoice.issue",
        invoiced("2", "75.00"),
        "even",
    )
    .await;
    ok(
        &s.g,
        "sam",
        "refund.record",
        back("even", "1", vec![]),
        "e1",
    )
    .await;
    ok(
        &s.g,
        "sam",
        "refund.record",
        back("even", "1", vec![]),
        "e2",
    )
    .await;
    // 200.00 with 100.00 paid: the first half is credited, the second is paid back
    let number = ok(
        &s.g,
        "owner",
        "invoice.issue",
        invoiced("2", "100.00"),
        "over",
    )
    .await["document"]
        .clone();
    ok(
        &s.g,
        "owner",
        "payment.record",
        json!({"invoice": number, "method": "bank", "amount": "100.00"}),
        "p",
    )
    .await;
    ok(
        &s.g,
        "sam",
        "refund.record",
        back("over", "1", vec![]),
        "o1",
    )
    .await;
    let second = back("over", "1", vec![pay("bank", "100.00")]);
    assert_eq!(
        waits(&s, "sam", "refund.record", second.clone(), "o2").await,
        "refund-limit"
    );
    assert_eq!(
        waits(&s, OFFICE, "refund.record", second, "o3").await,
        "refund-limit"
    );
    // two exchanges of one sale, each paying back a hundred
    let mut two = sold("150.00", vec![pay("cash", "300.00")]);
    two["lines"][0]["quantity"] = json!("2");
    ok(&s.g, "owner", "sale.record", two, "two").await;
    ok(
        &s.g,
        "sam",
        "exchange.record",
        swap("two", "50.00", pay("cash", "-100.00")),
        "x1",
    )
    .await;
    let again = swap("two", "50.00", pay("cash", "-100.00"));
    assert_eq!(
        waits(&s, "sam", "exchange.record", again, "x2").await,
        "exchange-limit"
    );
}

/// A voided invoice is a credit of the whole: staff's waits over 150.00, and the agent never may.
#[tokio::test]
async fn a_void_is_a_credit() {
    let s = shop(SALES).await;
    let small =
        ok(&s.g, "owner", "invoice.issue", invoiced("1", "150.00"), "a").await["document"].clone();
    let large =
        ok(&s.g, "owner", "invoice.issue", invoiced("1", "150.01"), "b").await["document"].clone();
    forbidden(&s.g, OFFICE, "invoice.void", json!({"invoice": small})).await;
    ok(&s.g, "sam", "invoice.void", json!({"invoice": small}), "v1").await;
    assert_eq!(
        waits(&s, "sam", "invoice.void", json!({"invoice": large}), "v2").await,
        "void-limit"
    );
    ok(&s.g, "mei", "invoice.void", json!({"invoice": large}), "v3").await;
}

/// A refund undone was never given: the next one starts from nothing, and is asked again which way it goes.
#[tokio::test]
async fn undone_and_given_again() {
    let s = shop(SALES).await;
    ok(
        &s.g,
        "owner",
        "sale.record",
        sold("100.00", vec![pay("card", "100.00")]),
        "s",
    )
    .await;
    let first = ok(
        &s.g,
        "sam",
        "refund.record",
        back("s", "1", vec![pay("card", "100.00")]),
        "r1",
    )
    .await["document"]
        .clone();
    ok(
        &s.g,
        "sam",
        "refund.reverse",
        json!({"refund": first}),
        "undo",
    )
    .await;
    let other = back("s", "1", vec![pay("cash", "100.00")]);
    assert_eq!(
        waits(&s, "sam", "refund.record", other, "r2").await,
        "refund-other-way"
    );
    ok(
        &s.g,
        "sam",
        "refund.record",
        back("s", "1", vec![pay("card", "100.00")]),
        "r3",
    )
    .await;
}

/// Money goes back the way it came; a cent by another way waits, for staff and for the agent.
#[tokio::test]
async fn money_goes_back_the_way_it_came() {
    let s = shop(SALES).await;
    let paid = || vec![pay("cash", "60.00"), pay("card", "49.00")];
    for key in ["same", "off"] {
        ok(&s.g, "owner", "sale.record", sold("109.00", paid()), key).await;
    }
    ok(
        &s.g,
        "sam",
        "refund.record",
        back("same", "1", paid()),
        "r1",
    )
    .await;
    let off = || back("off", "1", vec![pay("cash", "60.01"), pay("card", "48.99")]);
    for (actor, key) in [("sam", "r2"), (OFFICE, "r3")] {
        assert_eq!(
            waits(&s, actor, "refund.record", off(), key).await,
            "refund-other-way",
            "{actor}"
        );
    }
    let said = warned(&s, "mei", "refund.record", off(), "r4").await;
    assert!(
        said.iter().any(|words| words.contains("0.01")),
        "the figure: {said:?}"
    );
}

/// An exchange books both its papers under the way of the difference. The money behind the new shoe came as the first
/// one's did, all but the difference: 109.00 by card and 5.00 in cash.
#[tokio::test]
async fn an_exchange_does_not_wash_the_way() {
    let s = shop(SALES).await;
    for key in ["a", "b"] {
        ok(
            &s.g,
            "owner",
            "sale.record",
            sold("109.00", vec![pay("card", "109.00")]),
            key,
        )
        .await;
    }
    let new = |key: &'static str| {
        let s = &s;
        async move {
            let inputs = swap(key, "114.00", pay("cash", "5.00"));
            ok(&s.g, "sam", "exchange.record", inputs, &format!("x-{key}")).await["sale"]
                .as_str()
                .unwrap()
                .to_string()
        }
    };
    let (a, b) = (new("a").await, new("b").await);
    let washed = back(&a, "1", vec![pay("cash", "5.01"), pay("card", "108.99")]);
    assert_eq!(
        waits(&s, "sam", "refund.record", washed, "r1").await,
        "refund-other-way"
    );
    let whole = back(&b, "1", vec![pay("cash", "114.00")]);
    assert_eq!(
        waits(&s, "sam", "refund.record", whole, "r2").await,
        "refund-other-way"
    );
    ok(
        &s.g,
        "sam",
        "refund.record",
        back(&a, "1", vec![pay("cash", "5.00"), pay("card", "109.00")]),
        "r3",
    )
    .await;
    // and the exchange itself pays back the way the sale was paid
    ok(
        &s.g,
        "owner",
        "sale.record",
        sold("109.00", vec![pay("card", "109.00")]),
        "c",
    )
    .await;
    let cash = swap("c", "59.00", pay("cash", "-50.00"));
    assert_eq!(
        waits(&s, "sam", "exchange.record", cash, "x1").await,
        "exchange-other-way"
    );
    ok(
        &s.g,
        "sam",
        "exchange.record",
        swap("c", "59.00", pay("card", "-50.00")),
        "x2",
    )
    .await;
}

/// An invoice's ways are those of its payments that still stand.
#[tokio::test]
async fn an_invoice_s_payments_are_its_ways() {
    let s = shop(SALES).await;
    let i =
        ok(&s.g, "owner", "invoice.issue", invoiced("1", "100.00"), "i").await["document"].clone();
    let paying = |method: &str| json!({"invoice": i, "method": method, "amount": "100.00"});
    let wrong = ok(&s.g, "owner", "payment.record", paying("cash"), "p1").await["document"].clone();
    ok(
        &s.g,
        "owner",
        "payment.reverse",
        json!({"payment": wrong}),
        "p1-undone",
    )
    .await;
    ok(&s.g, "owner", "payment.record", paying("bank"), "p2").await;
    let cash = back("i", "1", vec![pay("cash", "100.00")]);
    assert_eq!(
        waits(&s, "sam", "refund.record", cash, "r1").await,
        "refund-other-way"
    );
    ok(
        &s.g,
        "sam",
        "refund.record",
        back("i", "1", vec![pay("bank", "100.00")]),
        "r2",
    )
    .await;
}

/// The price less its tax against the cost: 28.34 with 9 % in it is 26.00, what the shoe cost; 28.33 is a cent less.
#[tokio::test]
async fn under_its_cost() {
    let s = shop(SALES).await;
    let at = |price: &str| sold(price, vec![pay("cash", price)]);
    for (n, actor) in ["sam", ASSISTANT, OFFICE].into_iter().enumerate() {
        ok(&s.g, actor, "sale.record", at("28.34"), &format!("at-{n}")).await;
        let rule = waits(&s, actor, "sale.record", at("28.33"), &format!("under-{n}")).await;
        assert_eq!(rule, "sale-under-cost", "{actor}");
    }
    // given away beside a good line
    let mut free = at("109.00");
    free["lines"].as_array_mut().unwrap().push(line("0.00"));
    assert_eq!(
        waits(&s, "sam", "sale.record", free, "free").await,
        "sale-under-cost"
    );
    // a line that earns hides none that loses
    let mut mixed = at("100.00");
    mixed["lines"].as_array_mut().unwrap().push(line("20.00"));
    mixed["payments"][0]["amount"] = json!("120.00");
    assert_eq!(
        waits(&s, "sam", "sale.record", mixed, "mixed").await,
        "sale-under-cost"
    );
}

/// The same as an invoice, an exchange and an accepted quote.
#[tokio::test]
async fn under_cost_every_way() {
    let s = shop(SALES).await;
    assert_eq!(
        waits(&s, "sam", "invoice.issue", invoiced("1", "28.33"), "i").await,
        "invoice-under-cost"
    );
    ok(
        &s.g,
        "owner",
        "sale.record",
        sold("59.00", vec![pay("cash", "59.00")]),
        "s",
    )
    .await;
    let x = swap("s", "28.33", pay("cash", "-30.67"));
    assert_eq!(
        waits(&s, "sam", "exchange.record", x, "x").await,
        "exchange-under-cost"
    );
    let day: String =
        sqlx::query_scalar("select ((now() at time zone 'Asia/Singapore')::date + 7)::text")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    let quote = json!({"lines": [line("28.33")], "valid_until": day, "location": "LOC-BUGIS"});
    let q = ok(&s.g, "sam", "quote.create", quote, "q").await["document"].clone();
    let accepted = json!({"quote": q, "as": "sale", "location": "LOC-BUGIS", "payments": [pay("cash", "28.33")]});
    assert_eq!(
        waits(&s, "sam", "quote.accept", accepted, "qa").await,
        "quote-under-cost"
    );
}

/// Goods sold before any came in have no cost yet, and say nothing of a loss: nobody knows one.
#[tokio::test]
async fn no_cost_says_nothing() {
    let s = shop(SALES).await;
    let mut sale = sold("1.00", vec![pay("cash", "1.00")]);
    sale["lines"][0]["sku"] = json!("GIFT");
    sale["location"] = json!("LOC-GIFTS");
    let said = warned(&s, "sam", "sale.record", sale, "s").await;
    assert!(
        said.iter().any(|words| words.contains("no cost yet")),
        "{said:?}"
    );
    assert!(
        !said.iter().any(|words| words.contains("less than")),
        "{said:?}"
    );
}

/// The line's discount and its share of the order's are one, against the price typed: 20.00 of 100.00 passes however it
/// is written, a cent more waits.
#[tokio::test]
async fn the_discounts_together() {
    let s = shop(SALES).await;
    let off = |on_line: &str, on_order: &str, paid: &str| {
        let mut sale = sold("100.00", vec![pay("cash", paid)]);
        sale["lines"][0]["discount"] = json!(on_line);
        sale["order_discount"] = json!(on_order);
        sale
    };
    ok(
        &s.g,
        "sam",
        "sale.record",
        off("20.00", "0.00", "80.00"),
        "line",
    )
    .await;
    ok(
        &s.g,
        "sam",
        "sale.record",
        off("0.00", "20.00", "80.00"),
        "order",
    )
    .await;
    ok(
        &s.g,
        "sam",
        "sale.record",
        off("10.00", "10.00", "80.00"),
        "both",
    )
    .await;
    for (n, inputs) in [
        off("20.00", "0.01", "79.99"),
        off("10.00", "10.01", "79.99"),
        off("20.00", "16.00", "64.00"),
    ]
    .into_iter()
    .enumerate()
    {
        let rule = waits(&s, "sam", "sale.record", inputs, &format!("over-{n}")).await;
        assert_eq!(rule, "sale-discount-limit", "{n}");
    }
    // two lines: 11 % off the whole, yet the first one is at 20 % and takes its share of the order's
    let mut two = off("20.00", "2.00", "178.00");
    two["lines"].as_array_mut().unwrap().push(line("100.00"));
    assert_eq!(
        waits(&s, "sam", "sale.record", two, "two").await,
        "sale-discount-limit"
    );
}

/// A manager and the owner are told the loss, and decide themselves.
#[tokio::test]
async fn a_manager_is_warned_not_stopped() {
    let s = shop(SALES).await;
    for actor in ["mei", "owner"] {
        let said = warned(
            &s,
            actor,
            "sale.record",
            sold("1.00", vec![pay("cash", "1.00")]),
            &format!("s-{actor}"),
        )
        .await;
        // 1.00 with its tax off is 0.92; the shoe cost 26.00
        assert!(
            said.iter().any(|words| words.contains("25.08")),
            "{actor}: {said:?}"
        );
    }
    let said = warned(
        &s,
        "mei",
        "sale.record",
        sold("59.00", vec![pay("cash", "59.00")]),
        "fair",
    )
    .await;
    assert_eq!(said, Vec::<String>::new());
}

/// Twenty refunds a day a person; the next is refused, and a manager can still give it.
#[tokio::test]
async fn staff_have_a_number_a_day() {
    let s = shop(SALES).await;
    let one = || sold("59.00", vec![pay("cash", "59.00")]);
    let given = |n: i32| back(&format!("s{n}"), "1", vec![pay("cash", "59.00")]);
    for n in 0..21 {
        ok(&s.g, "owner", "sale.record", one(), &format!("s{n}")).await;
    }
    for n in 0..20 {
        ok(&s.g, "sam", "refund.record", given(n), &format!("r{n}")).await;
    }
    let reply = run(&s.g, "sam", "refund.record", given(20), "r20").await;
    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(error.rule.as_ref().unwrap().id, "access.limit-per-day");
    assert!(
        stands(&error.message, "20") && error.message.contains("manager"),
        "the number, and who can: {}",
        error.message
    );
    // selling goes on, and an exchange has a number of its own
    ok(&s.g, "sam", "sale.record", one(), "more").await;
    let mut last = "more".to_string();
    for n in 0..20 {
        let even = swap(&last, "59.00", pay("cash", "0.00"));
        let made = ok(&s.g, "sam", "exchange.record", even, &format!("x{n}")).await;
        last = made["sale"].as_str().unwrap().to_string();
    }
    let even = swap(&last, "59.00", pay("cash", "0.00"));
    let reply = run(&s.g, "sam", "exchange.record", even, "x20").await;
    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(error.rule.as_ref().unwrap().id, "access.limit-per-day");
    ok(&s.g, "mei", "refund.record", given(20), "r-mei").await;
}

/// The number is the clerk's and their agents' together; and what undoes a paper has one too.
#[tokio::test]
async fn a_clerk_and_their_agent_share_the_number() {
    let s = shop(SALES).await;
    let one = || sold("59.00", vec![pay("cash", "59.00")]);
    let given = |n: i32| back(&format!("s{n}"), "1", vec![pay("cash", "59.00")]);
    for n in 0..21 {
        ok(&s.g, "owner", "sale.record", one(), &format!("s{n}")).await;
    }
    for n in 0..5 {
        ok(
            &s.g,
            "sam-office for sam",
            "refund.record",
            given(n),
            &format!("r{n}"),
        )
        .await;
    }
    for n in 5..20 {
        ok(&s.g, "sam", "refund.record", given(n), &format!("r{n}")).await;
    }
    let next = run(&s.g, "sam", "refund.record", given(20), "r20").await;
    assert_eq!(
        next.error_body().unwrap().rule.as_ref().unwrap().id,
        "access.limit-per-day"
    );
}

/// Voids of small invoices one after another: twenty a day, and the next is a manager's.
#[tokio::test]
async fn voids_have_a_number_a_day() {
    let s = shop(SALES).await;
    for n in 0..21 {
        ok(
            &s.g,
            "sam",
            "invoice.issue",
            invoiced("1", "59.00"),
            &format!("i{n}"),
        )
        .await;
    }
    let gone = |n: i32| json!({"invoice": format!("I-{:06}", n + 1)});
    for n in 0..20 {
        ok(&s.g, "sam", "invoice.void", gone(n), &format!("v{n}")).await;
    }
    let next = run(&s.g, "sam", "invoice.void", gone(20), "v20").await;
    assert_eq!(
        next.error_body().unwrap().rule.as_ref().unwrap().id,
        "access.limit-per-day"
    );
    ok(&s.g, "mei", "invoice.void", gone(20), "v-mei").await;
}

/// A payment and a refund undone, too: twenty a day each, however small, and the next is a manager's.
#[tokio::test]
async fn undoing_has_a_number_a_day() {
    let s = shop(SALES).await;
    let bill = ok(
        &s.g,
        "owner",
        "invoice.issue",
        invoiced("1", "109.00"),
        "bill",
    )
    .await;
    let mut papers = Vec::new();
    for n in 0..21 {
        let paid = json!({"invoice": bill["document"], "method": "cash", "amount": "1.00"});
        let paid = ok(&s.g, "owner", "payment.record", paid, &format!("p{n}")).await;
        ok(
            &s.g,
            "owner",
            "sale.record",
            sold("59.00", vec![pay("cash", "59.00")]),
            &format!("s{n}"),
        )
        .await;
        let given = back(&format!("s{n}"), "1", vec![pay("cash", "59.00")]);
        let given = ok(&s.g, "owner", "refund.record", given, &format!("r{n}")).await;
        papers.push((paid["document"].clone(), given["document"].clone()));
    }
    for (n, (paid, given)) in papers.into_iter().enumerate() {
        for (command, inputs) in [
            ("payment.reverse", json!({"payment": paid})),
            ("refund.reverse", json!({"refund": given})),
        ] {
            let key = format!("{command}-{n}");
            if n < 20 {
                ok(&s.g, "sam", command, inputs, &key).await;
                continue;
            }
            let next = run(&s.g, "sam", command, inputs.clone(), &key).await;
            assert_eq!(
                next.error_body().unwrap().rule.as_ref().unwrap().id,
                "access.limit-per-day",
                "{command}"
            );
            ok(&s.g, "mei", command, inputs, &format!("mei-{command}")).await;
        }
    }
}

/// The shoes and the money both: a refund whose goods stay away waits over 20.00, in halves too, against what is owed too. Goods
/// that return are no gift, whatever they cost.
#[tokio::test]
async fn a_refund_that_keeps_the_goods() {
    let s = shop(SALES).await;
    let kept = |of: &str, quantity: &str, payments: Vec<Value>| {
        let mut refund = back(of, quantity, payments);
        refund["restock"] = json!(false);
        refund
    };
    let cash = |amount: &str| vec![pay("cash", amount)];
    for (key, price) in [("at", "20.00"), ("over", "20.01")] {
        // under what a shoe costs: the owner sells it
        ok(&s.g, "owner", "sale.record", sold(price, cash(price)), key).await;
    }
    ok(
        &s.g,
        "sam",
        "refund.record",
        kept("at", "1", cash("20.00")),
        "r-at",
    )
    .await;
    for (actor, key) in [("sam", "r-sam"), ("sam-office for sam", "r-office")] {
        assert_eq!(
            waits(
                &s,
                actor,
                "refund.record",
                kept("over", "1", cash("20.01")),
                key
            )
            .await,
            "refund-goods-not-back"
        );
    }
    ok(
        &s.g,
        "sam",
        "refund.record",
        back("over", "1", cash("20.01")),
        "returned",
    )
    .await;
    // two of 15.00 on one paper: the second makes it 30.00
    let mut pair = line("15.00");
    pair["quantity"] = json!("2");
    let two = json!({"location": "LOC-BUGIS", "lines": [pair], "payments": cash("30.00")});
    ok(&s.g, "owner", "sale.record", two, "two").await;
    ok(
        &s.g,
        "sam",
        "refund.record",
        kept("two", "1", cash("15.00")),
        "half",
    )
    .await;
    assert_eq!(
        waits(
            &s,
            "sam",
            "refund.record",
            kept("two", "1", cash("15.00")),
            "half-2"
        )
        .await,
        "refund-goods-not-back"
    );
    // nobody is paid, and the customer owes nothing for the shoes they keep
    ok(&s.g, "sam", "invoice.issue", invoiced("1", "109.00"), "i").await;
    assert_eq!(
        waits(&s, "sam", "refund.record", kept("i", "1", vec![]), "credit").await,
        "refund-goods-not-back"
    );
}

/// A discount in an exchange is one: at 20 % it passes, a cent over it waits, though the shoe earns its cost still.
#[tokio::test]
async fn an_exchange_has_its_discount_judged() {
    let s = shop(SALES).await;
    for (key, discount, price, passes) in [
        ("at", "20.00", "80.00", true),
        ("over", "20.01", "79.99", false),
    ] {
        ok(
            &s.g,
            "owner",
            "sale.record",
            sold(price, vec![pay("cash", price)]),
            key,
        )
        .await;
        let mut change = swap(key, "100.00", pay("cash", "0.00"));
        change["lines"][0]["discount"] = json!(discount);
        let key = format!("x-{key}");
        if passes {
            ok(&s.g, "sam", "exchange.record", change, &key).await;
        } else {
            assert_eq!(
                waits(&s, "sam", "exchange.record", change, &key).await,
                "exchange-discount-limit"
            );
        }
    }
}

/// A shop on 1.3 gets the new rules by the upgrade, and its staff keep every command of selling they had.
#[tokio::test]
async fn an_upgrade_from_1_3() {
    let s = shop("1.3").await;
    ok(
        &s.g,
        "owner",
        "invoice.issue",
        invoiced("1", "1000.00"),
        "i",
    )
    .await;
    let outcome = upgrade(
        &s.installer,
        &manifest(&format!("domain/sales-{SALES}.toml")),
        false,
        None,
    )
    .await;
    assert!(matches!(outcome, Outcome::Upgraded { .. }), "{outcome:?}");
    // an invoice of before
    assert_eq!(
        waits(&s, "sam", "refund.record", back("i", "1", vec![]), "r").await,
        "refund-limit"
    );
    let info = modules();
    for command in info
        .catalogue()
        .rule_commands()
        .iter()
        .filter(|command| command.group == "sales")
    {
        let reply = run(
            &s.g,
            "sam",
            &command.name,
            json!({}),
            &format!("may-{}", command.name),
        )
        .await;
        assert_ne!(
            reply.error_body().map(|e| e.code),
            Some(ErrorCode::Forbidden),
            "{}: {reply:?}",
            command.name
        );
    }
}

/// Whether a figure stands in a text as one: not as a piece of a hash, an id, a longer number or the seconds of a time.
fn stands(text: &str, figure: &str) -> bool {
    text.match_indices(figure).any(|(at, _)| {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
        !word(text[..at].chars().next_back()) && !word(text[at + figure.len()..].chars().next())
    })
}

#[test]
fn a_figure_in_a_time_is_none() {
    assert!(stands("it lost 25.08, tax left out", "25.08"));
    assert!(!stands("2026-12-26 02:17:26.004+08", "26.00"));
    assert!(!stands("73ce25.08b86d7", "25.08"));
    assert!(!stands("on 26 December 2026", "20"));
}

/// Everything a reply says of a cost: a field that is one, a figure that is one. Said as written, so a digit of an
/// identifier is no cost.
fn costs_in(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (name, inner) in fields {
                if [
                    "cost_minor",
                    "value_minor",
                    "average_minor",
                    "valuation",
                    "under_cost",
                ]
                .contains(&name.as_str())
                {
                    found.push(format!("{name}: {inner}"));
                }
                costs_in(inner, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| costs_in(item, found)),
        // the shoe cost 26.00; at 1.00, 0.92 without its tax, 25.08 is lost
        Value::String(text) if stands(text, "26.00") || stands(text, "25.08") => {
            found.push(text.clone())
        }
        Value::Number(n) if [2600, 2508].contains(&n.as_i64().unwrap_or(0)) => {
            found.push(n.to_string())
        }
        _ => {}
    }
}

fn costs(reply: &Reply) -> Vec<String> {
    let mut found = Vec::new();
    costs_in(&serde_json::from_str(&reply.to_json()).unwrap(), &mut found);
    found
}

/// What goods cost is of the class `cost`: a clerk, and an agent that works for one, read it nowhere. Not in the answer
/// of a sale or a refund, sent once or again; not in what holds a sale under its cost, tried or asked; not in the request.
#[tokio::test]
async fn a_clerk_learns_no_cost() {
    let s = shop(SALES).await;
    let cheap = || sold("1.00", vec![pay("cash", "1.00")]);
    let fair = || sold("59.00", vec![pay("cash", "59.00")]);
    let try_out = async |actor: &str, inputs: Value| {
        let request = CommandRequest {
            inputs: inputs.as_object().cloned().unwrap(),
            reason: None,
            source: None,
            state_token: None,
        };
        s.g.run_as(&who(actor), "sale.record", &request, None, true)
            .await
    };
    // the agent that keeps the books may read costs, but not more than its person may
    for actor in ["sam", ASSISTANT, "sam-office for sam"] {
        let key = actor.split(' ').next().unwrap();
        for round in ["first", "again"] {
            let reply = run(&s.g, actor, "sale.record", fair(), key).await;
            assert!(reply.is_ok(), "{actor}: {reply:?}");
            assert_eq!(
                costs(&reply),
                Vec::<String>::new(),
                "{actor}, a sale, {round}"
            );
        }
        let tried = try_out(actor, cheap()).await;
        assert_eq!(costs(&tried), Vec::<String>::new(), "{actor}, tried");
        let asked = run(&s.g, actor, "sale.record", cheap(), &format!("cheap-{key}")).await;
        let error = asked
            .error_body()
            .unwrap_or_else(|| panic!("{actor}: {asked:?}"));
        assert_eq!(error.rule.as_ref().unwrap().id, "sale-under-cost");
        assert_eq!(costs(&asked), Vec::<String>::new(), "{actor}, held");
        let number = json!({"request": error.facts["request"]});
        let read =
            s.g.read_as(&who(actor), "approval.get", number.as_object().unwrap())
                .await;
        assert_eq!(costs(&read), Vec::<String>::new(), "{actor}, the request");
    }
    let given = run(
        &s.g,
        "sam",
        "refund.record",
        back("sam", "1", vec![pay("cash", "59.00")]),
        "r",
    )
    .await;
    assert!(given.is_ok(), "{given:?}");
    assert_eq!(costs(&given), Vec::<String>::new(), "a refund");
    // a role of the shop's own, which the pack's rules don't name, is warned and not stopped: in words, without the figure
    let role = json!({"code": "weekend", "name": "Weekend help"});
    ok(&s.g, "owner", "role.add", role, "role").await;
    let may = json!({"role": "weekend", "resource": "command:sale.record", "scope": "unit"});
    ok(&s.g, "owner", "permission.set", may, "may").await;
    let person = json!({"code": "wen", "kind": "person"});
    ok(&s.g, "owner", "actor.add", person, "wen").await;
    let grant = json!({"actor": "wen", "role": "weekend", "units": ["ROOT"]});
    ok(&s.g, "owner", "role.grant", grant, "wen-may").await;
    let reply = run(&s.g, "wen", "sale.record", cheap(), "wen-cheap").await;
    assert!(reply.is_ok(), "{reply:?}");
    assert!(!reply.warnings().is_empty(), "not warned: {reply:?}");
    assert_eq!(costs(&reply), Vec::<String>::new(), "warned");
}

/// Who decides reads the loss, if they may read costs: the manager does.
#[tokio::test]
async fn who_decides_reads_the_loss() {
    let s = shop(SALES).await;
    let (rule, number) = held(
        &s.g,
        "sam",
        "sale.record",
        sold("1.00", vec![pay("cash", "1.00")]),
        "s",
    )
    .await;
    assert_eq!(rule, "sale-under-cost");
    let asked = json!({"request": number});
    let read =
        s.g.read_as(&who("mei"), "approval.get", asked.as_object().unwrap())
            .await;
    assert!(
        costs(&read).iter().any(|said| said.contains("25.08")),
        "{read:?}"
    );
    let done = run(
        &s.g,
        "mei",
        "sale.record",
        sold("59.00", vec![pay("cash", "59.00")]),
        "m",
    )
    .await;
    assert!(
        costs(&done).iter().any(|said| said == "cost_minor: 2600"),
        "{done:?}"
    );
    // the record keeps what the rule knew: its reader finds the loss, and one who may not read costs finds that it was asked
    let role = json!({"code": "record-reader", "name": "Reads the record"});
    ok(&s.g, "owner", "role.add", role, "role").await;
    let may = json!({"role": "record-reader", "resource": "read:event.list", "scope": "all"});
    ok(&s.g, "owner", "permission.set", may, "may").await;
    let person = json!({"code": "rae", "kind": "person"});
    ok(&s.g, "owner", "actor.add", person, "rae").await;
    let grant = json!({"actor": "rae", "role": "record-reader", "units": ["ROOT"]});
    ok(&s.g, "owner", "role.grant", grant, "rae-may").await;
    for (reader, reads) in [("owner", true), ("rae", false)] {
        let limit = json!({"limit": 1000});
        let list =
            s.g.read_as(&who(reader), "event.list", limit.as_object().unwrap())
                .await;
        let events = list.result_value().unwrap_or_else(|| panic!("{list:?}"))["events"]
            .as_array()
            .unwrap()
            .clone();
        let request = events
            .iter()
            .find(|event| event["command"] == "approval.request")
            .unwrap_or_else(|| panic!("{reader}: {events:?}"));
        let mut found = Vec::new();
        costs_in(&request["result"], &mut found);
        assert_eq!(!found.is_empty(), reads, "{reader}: {request}");
    }
}

/// A clerk with 5.00 in hand understands why it waits: the paper has given back more before.
#[tokio::test]
async fn the_words_say_the_whole() {
    let s = shop(SALES).await;
    ok(&s.g, "owner", "invoice.issue", invoiced("2", "100.00"), "i").await;
    ok(&s.g, "mei", "refund.record", back("i", "1", vec![]), "r1").await;
    let reply = run(&s.g, "sam", "refund.record", back("i", "1", vec![]), "r2").await;
    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(error.rule.as_ref().unwrap().id, "refund-limit");
    assert!(error.message.contains("200.00 in all"), "{}", error.message);
}

/// A chain of exchanges is one paper: each makes a new sale, and what was given back before is not forgotten with it. 100.00
/// back by card twice, each under the bound alone; and 5.00 of cash paid in on the way gives no more than 5.00 back in cash.
#[tokio::test]
async fn a_chain_of_exchanges_is_one_paper() {
    let s = shop(SALES).await;
    ok(
        &s.g,
        "sam",
        "sale.record",
        sold("300.00", vec![pay("card", "300.00")]),
        "s",
    )
    .await;
    let first = ok(
        &s.g,
        "sam",
        "exchange.record",
        swap("s", "200.00", pay("card", "-100.00")),
        "x1",
    )
    .await;
    let next = first["sale"].as_str().unwrap();
    assert_eq!(
        waits(
            &s,
            "sam",
            "exchange.record",
            swap(next, "100.00", pay("card", "-100.00")),
            "x2"
        )
        .await,
        "exchange-limit"
    );
    ok(
        &s.g,
        "sam",
        "sale.record",
        sold("109.00", vec![pay("card", "109.00")]),
        "w",
    )
    .await;
    let dearer = ok(
        &s.g,
        "sam",
        "exchange.record",
        swap("w", "114.00", pay("cash", "5.00")),
        "wx",
    )
    .await;
    let sale = dearer["sale"].as_str().unwrap();
    assert_eq!(
        waits(
            &s,
            "sam",
            "refund.record",
            back(sale, "1", vec![pay("cash", "5.01"), pay("card", "108.99")]),
            "w1"
        )
        .await,
        "refund-other-way"
    );
    ok(
        &s.g,
        "sam",
        "refund.record",
        back(sale, "1", vec![pay("cash", "5.00"), pay("card", "109.00")]),
        "w2",
    )
    .await;
}

/// Every account in the money entry of a sale with both discounts and tax, its total no round one, and which of them is the way
/// it was paid. A new line in that entry fails this: say in `mod_sales.ways_of` what it is, before a refund takes it for money.
#[tokio::test]
async fn what_a_sale_s_entry_holds() {
    let s = shop(SALES).await;
    let mut sale = sold("109.02", vec![pay("cash", "103.02")]);
    sale["lines"][0]["discount"] = json!("5.00");
    sale["order_discount"] = json!("1.00");
    let made = ok(&s.g, "sam", "sale.record", sale, "s").await;
    let mut asked = s.db.owner.begin().await.unwrap();
    sqlx::query(
        "select set_config('ledger.business_id', (select id::text from foundation.business), true)",
    )
    .execute(&mut *asked)
    .await
    .unwrap();
    let accounts: Vec<String> = sqlx::query_scalar(
        "select distinct a.code from kernel.document d join kernel.entry e on e.document_id = d.id and e.kind = 'money' \
           join kernel.entry_line l on l.entry_id = e.id join kernel.account a on a.id = l.account_id \
          where d.number = $1 order by a.code",
    )
    .bind(made["document"].as_str().unwrap())
    .fetch_all(&mut *asked)
    .await
    .unwrap();
    assert_eq!(
        accounts,
        ["CASH", "COGS", "GST-OUTPUT", "INVENTORY", "SALES"]
    );
    let ways: Vec<(String, i64)> = sqlx::query_as(
        "select a.code, w.amount from kernel.document d cross join lateral mod_sales.ways_of(d.id, false) w \
           join kernel.account a on a.id = w.account_id where d.number = $1 order by a.code",
    )
    .bind(made["document"].as_str().unwrap())
    .fetch_all(&mut *asked)
    .await
    .unwrap();
    assert_eq!(ways, [("CASH".to_string(), 10302)]);
}

/// `event.reverse` is a journal's command and undoes a sale whole: an agent asks a person first, of a sale and of goods
/// received, whatever the amount. Its own journal it takes back alone, and a manager is not stopped.
#[tokio::test]
async fn an_agent_undoes_no_sale() {
    let s = shop(SALES).await;
    let undo = |key: &str| json!({"event": key});
    for key in ["s1", "s2"] {
        ok(
            &s.g,
            "sam",
            "sale.record",
            sold("59.00", vec![pay("cash", "59.00")]),
            key,
        )
        .await;
    }
    ok(&s.g, "mei", "stock.receive", received(1), "goods").await;
    let (rule, number) = held(&s.g, OFFICE, "event.reverse", undo("s1"), "u1").await;
    assert_eq!(rule, "agent-undoes-trade");
    assert_eq!(
        waits(&s, OFFICE, "event.reverse", undo("goods"), "u2").await,
        "agent-undoes-trade"
    );
    // nothing moved until a person says so, and then once
    let paper = ok(
        &s.g,
        "owner",
        "approval.approve",
        json!({"request": number}),
        "yes",
    )
    .await;
    assert!(paper.to_string().contains("S-000001"), "{paper}");
    ok(&s.g, "mei", "event.reverse", undo("s2"), "u3").await;
    let lines = json!({"kind": "money", "lines": [{"account": "BANK", "amount_minor": 500, "currency": "SGD"},
                                                  {"account": "CASH", "amount_minor": -500, "currency": "SGD"}]});
    ok(&s.g, OFFICE, "journal.post", lines.clone(), "j").await;
    ok(&s.g, OFFICE, "event.reverse", undo("j"), "u4").await;

    // by the number on the paper the same, however it is typed; a journal by its number is still its own
    ok(
        &s.g,
        "sam",
        "sale.record",
        sold("59.00", vec![pay("cash", "59.00")]),
        "s3",
    )
    .await;
    assert_eq!(
        waits(&s, OFFICE, "event.reverse", undo(" s-000003 "), "u5").await,
        "agent-undoes-trade"
    );
    let moved = ok(&s.g, OFFICE, "journal.post", lines.clone(), "j2").await;
    // typed in small letters too: a journal not found by its number would wait for a person
    let number = moved["document"].as_str().unwrap().to_lowercase();
    ok(
        &s.g,
        OFFICE,
        "event.reverse",
        undo(&format!(" {number} ")),
        "u6",
    )
    .await;
    // a journal whose key is a sale's number opens no way round: the ledger asks which is meant, and the sale waits as before
    ok(&s.g, OFFICE, "journal.post", lines, "S-000003").await;
    let reply = run(&s.g, OFFICE, "event.reverse", undo("S-000003"), "u7").await;
    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(error.rule.as_ref().unwrap().id, "event.two-names");
    assert_eq!(
        waits(&s, OFFICE, "event.reverse", undo("s3"), "u8").await,
        "agent-undoes-trade"
    );
}

/// Whoever writes a rule finds what it may read beside the inputs, and which of it is a cost.
#[tokio::test]
async fn describe_lists_the_facts() {
    let s = shop(SALES).await;
    for (command, facts) in [
        (
            "refund.record",
            vec![
                ("given_back", None),
                ("other_way", None),
                ("goods_not_back", None),
            ],
        ),
        (
            "sale.record",
            vec![("under_cost", Some("cost")), ("tax_short", None)],
        ),
        ("event.reverse", vec![("undoes_trade", None)]),
    ] {
        let said = s.g.describe(command).await.unwrap();
        let listed: Vec<(&str, Option<&str>)> = said["facts"]
            .as_array()
            .unwrap_or_else(|| panic!("{said}"))
            .iter()
            .map(|fact| (fact["name"].as_str().unwrap(), fact["class"].as_str()))
            .collect();
        assert_eq!(listed, facts, "{command}");
    }
    assert!(
        s.g.describe("payment.record")
            .await
            .unwrap()
            .get("facts")
            .is_none()
    );
}

/// The service's own connections to this shop, two at most, whose plans are made once for any value, as a service that has run for a day has them.
async fn old_hands(db: &TestDb) -> sqlx::PgPool {
    let sql = "do $$ begin execute format('alter database %I set plan_cache_mode = force_generic_plan', current_database()); end $$";
    sqlx::raw_sql(sql).execute(&db.owner).await.unwrap();
    signed_in(db, Role::App, 2).await
}

async fn signed_in(db: &TestDb, role: Role, most: u32) -> sqlx::PgPool {
    let values = db.env(role);
    let settings = ledger_kernel::Settings::from_lookup(role, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap();
    ledger_kernel::connect(&settings, most).await.unwrap()
}

/// The rows the service has read so far of each table that is big: each of its connections says at once what it has counted.
async fn rows_of_big_tables(db: &TestDb, app: &sqlx::PgPool) -> BTreeMap<String, i64> {
    let mut all = Vec::new();
    for _ in 0..2 {
        all.push(app.acquire().await.unwrap());
    }
    for one in &mut all {
        sqlx::query("select pg_stat_force_next_flush()")
            .execute(&mut **one)
            .await
            .unwrap();
    }
    sqlx::query_as::<_, (String, i64)>(
        "select s.schemaname || '.' || s.relname, coalesce(s.seq_tup_read, 0) + coalesce(s.idx_tup_fetch, 0) \
           from pg_stat_user_tables s join pg_class c on c.oid = s.relid where c.reltuples > 3000",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .into_iter()
    .collect()
}

/// A shop with years of papers (SAL-014). Of each kind of command one, and the reads a till or an agent asks all day: none reads more than some
/// hundred rows of a table that has thousands, whatever the shop has sold before. The past is one sale, laid five thousand times by SQL, each
/// to a customer of its own, and of five always one undoes the one before.
#[tokio::test]
async fn an_old_shop_is_not_read_through_for_one_command() {
    let s = shop(SALES).await;
    ok(
        &s.g,
        "owner",
        "sale.record",
        sold("50.00", vec![pay("cash", "50.00")]),
        "past",
    )
    .await;
    let admin = signed_in(&s.db, Role::Admin, 1).await;
    let mut tx = admin.begin().await.unwrap();
    for (what, laid, sql) in [
        (
            "no trigger",
            0,
            "set local session_replication_role = replica",
        ),
        (
            "papers",
            5000,
            "create temporary table past on commit drop as select g, uuidv7() as id, uuidv7() as event, d.id as was, d.created_event_id as was_event \
               from generate_series(1, 5000) g, kernel.document d where d.doc_type = 'sale'",
        ),
        (
            "their entries",
            10_000,
            "create temporary table booked on commit drop as select p.g, uuidv7() as id, p.id as paper, p.event, e.id as was \
               from past p join kernel.entry e on e.document_id = p.was",
        ),
        (
            "events",
            5000,
            "insert into kernel.event select (jsonb_populate_record(e, jsonb_build_object('id', p.event, 'seq', 1000000 + p.g, \
                    'idempotency_key', 'past-' || p.g))).* from past p join kernel.event e on e.id = p.was_event",
        ),
        (
            "documents",
            5000,
            "insert into kernel.document select (jsonb_populate_record(d, jsonb_build_object('id', p.id, 'number', 'P-' || p.g, \
                    'created_event_id', p.event, 'party_id', uuidv7()))).* from past p join kernel.document d on d.id = p.was",
        ),
        (
            "document lines",
            5000,
            "insert into kernel.document_line select (jsonb_populate_record(l, jsonb_build_object('document_id', p.id))).* \
               from past p join kernel.document_line l on l.document_id = p.was",
        ),
        (
            "entries",
            10_000,
            "insert into kernel.entry select (jsonb_populate_record(e, jsonb_build_object('id', b.id, 'event_id', b.event, \
                    'document_id', b.paper, 'reverses_entry_id', w.id))).* from booked b join kernel.entry e on e.id = b.was \
               left join booked w on w.was = b.was and w.g = b.g - 1 and b.g % 5 = 0",
        ),
        (
            "",
            0,
            "insert into kernel.entry_line select (jsonb_populate_record(l, jsonb_build_object('entry_id', b.id))).* \
               from booked b join kernel.entry_line l on l.entry_id = b.was",
        ),
        (
            "",
            0,
            "insert into kernel.document_status select (jsonb_populate_record(d, jsonb_build_object('document_id', p.id, 'event_id', p.event))).* \
               from past p join kernel.document_status d on d.document_id = p.was",
        ),
    ] {
        let done = sqlx::raw_sql(sql).execute(&mut *tx).await.unwrap();
        assert!(
            laid == 0 || done.rows_affected() == laid,
            "{what}: {done:?}"
        );
    }
    tx.commit().await.unwrap();
    sqlx::raw_sql("analyze").execute(&admin).await.unwrap();
    admin.close().await;

    let app = old_hands(&s.db).await;
    let g = Gate::open(app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let two = json!([{"sku": "NEW-1"}, {"sku": "NEW-2"}]);
    let cash = |amount: &str| vec![pay("cash", amount)];
    let soon: String =
        sqlx::query_scalar("select to_char(now() + interval '6 days', 'YYYY-MM-DD')")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    // one sale of yesterday waits: what is like it is looked for among yesterday's papers, and not among all there are (GAT-035)
    let asks = json!({"code": "asks.sale", "applies_to": "command:sale.record", "effect": "approval", "condition": "true", "roles": ["staff"]});
    ok(&g, "owner", "rule.set", asks, "asks").await;
    let yesterday: String = sqlx::query_scalar(
        "select ((now() at time zone 'Asia/Singapore')::date - 1)::text || 'T09:00:00+08:00'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    let mut dated = sold("50.00", cash("50.00"));
    dated["effective_at"] = json!(yesterday);
    let (_, waits) = held(&g, "sam", "sale.record", dated, "waits").await;
    let mut read = Vec::new();
    let mut before = rows_of_big_tables(&s.db, &app).await;
    assert!(
        before.len() >= 5,
        "the tables that are big: {:?}",
        before.keys()
    );
    // `{key}` stands for the paper that the command of this key made
    let mut made: BTreeMap<&str, String> = BTreeMap::new();
    for (key, command, mut inputs) in [
        (
            "item",
            "item.add",
            json!({"code": "NEW", "name": "New", "kind": "good", "variants": two}),
        ),
        (
            "came",
            "stock.receive",
            json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY", "lines": [{"sku": "NEW-1", "quantity": "5", "unit_cost": "9.00"}]}),
        ),
        ("again", "stock.receive", received(5)),
        (
            "lost",
            "stock.adjust",
            json!({"location": "LOC-BUGIS", "reason": "damaged", "lines": [{"sku": "SHOE-38", "quantity": "1"}]}),
        ),
        (
            "moved",
            "stock.move",
            json!({"from": "LOC-BUGIS", "to": "LOC-BACK", "lines": [{"sku": "SHOE-38", "quantity": "1"}]}),
        ),
        ("one", "sale.record", sold("50.00", cash("50.00"))),
        ("two", "sale.record", sold("50.00", cash("50.00"))),
        ("three", "sale.record", sold("50.00", cash("50.00"))),
        ("four", "sale.record", sold("50.00", cash("50.00"))),
        ("back", "refund.record", back("{one}", "1", cash("50.00"))),
        (
            "back-by-key",
            "refund.record",
            back("two", "1", cash("50.00")),
        ),
        ("not-back", "refund.reverse", json!({"refund": "{back}"})),
        (
            "swapped",
            "exchange.record",
            swap("{three}", "50.00", pay("cash", "0.00")),
        ),
        ("undone", "event.reverse", json!({"event": "four"})),
        ("bill", "invoice.issue", invoiced("1", "50.00")),
        (
            "paid",
            "payment.record",
            json!({"invoice": "{bill}", "method": "cash", "amount": "50.00"}),
        ),
        ("unpaid", "payment.reverse", json!({"payment": "{paid}"})),
        ("void", "invoice.void", json!({"invoice": "{bill}"})),
        ("paper", "document.get", json!({"number": "{one}"})),
        ("person", "customer.get", json!({"party": "P-AMY"})),
        ("what", "business.describe", json!({})),
        // what is in stock on a day after the last sale: from the balances, not from every line since the beginning (RPT-028)
        (
            "stock",
            "report.run",
            json!({"code": "stock-on-hand", "period": soon}),
        ),
        ("waiting", "approval.list", json!({})),
        ("waits", "approval.get", json!({"request": waits})),
        ("due", "", json!({})),
    ] {
        for value in inputs.as_object_mut().unwrap().values_mut() {
            let name = value
                .as_str()
                .and_then(|v| v.strip_prefix('{'))
                .and_then(|v| v.strip_suffix('}'));
            if let Some(paper) = name.map(|name| made[name].clone()) {
                *value = json!(paper);
            }
        }
        if command.is_empty() {
            assert_eq!(g.expire_due().await.unwrap(), 0);
        } else if command.ends_with(".get")
            || ["business.describe", "report.run", "approval.list"].contains(&command)
        {
            let reply = g
                .read_as(&who("owner"), command, inputs.as_object().unwrap())
                .await;
            assert!(reply.is_ok(), "{command}: {reply:?}");
        } else {
            let answer = ok(&g, "owner", command, inputs, key).await;
            if let Some(number) = answer["document"].as_str() {
                made.insert(key, number.to_string());
            }
        }
        let after = rows_of_big_tables(&s.db, &app).await;
        for (table, rows) in &after {
            let rows = rows - before.get(table).copied().unwrap_or(0);
            if rows > 500 {
                read.push(format!("{key} {command}: {rows} rows of {table}"));
            }
        }
        before = after;
    }
    assert!(read.is_empty(), "one command, of an old shop: {read:#?}");
}

/// Two ways a function comes to read a whole table that no plan of a small shop shows (SAL-015): a column compared with the event's id where
/// that is asked for each row, and a function of a few rows that the planner takes for a thousand.
#[tokio::test]
async fn no_function_asks_the_events_id_for_each_row() {
    let db = support::fresh().await;
    let each: Vec<String> = sqlx::query_scalar(
        "select p.oid::regprocedure::text from pg_proc p join pg_namespace n on n.oid = p.pronamespace \
          where n.nspname in ('kernel', 'control', 'foundation', 'mod_stock', 'mod_sales', 'mod_customers') \
            and p.prosrc ~ '\\m(where|and|on|or)\\s+(?!new\\.)[a-z]+\\.[a-z_]*event_id\\s*=\\s*kernel\\.current_event_id\\(\\)' order by 1",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert!(each.is_empty(), "{each:?}");
    let told: Vec<(String, f32)> = sqlx::query_as(
        "select p.proname::text, p.prorows from pg_proc p where p.oid in ('mod_sales.paper_family(uuid)'::regprocedure, \
                'mod_sales.ways_of(uuid, boolean)'::regprocedure) order by 1",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        told,
        [
            ("paper_family".to_string(), 3.0),
            ("ways_of".to_string(), 3.0)
        ]
    );
}
