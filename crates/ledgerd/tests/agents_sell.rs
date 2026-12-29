//! The agent roles sell as phase 1's table has it (milestone M8; `docs/design/phase-1-first-shop.md`, section 8), by the
//! permissions and rules of the domain packs, version 1.1. The assistant agent records sales and quotes and only
//! proposes a refund or an exchange; the back-office agent also invoices, takes payments, refunds within the limits, and
//! does the day's stock work, its losses and counts' posts waiting for approval; both serve customers. Neither gets
//! more than its person may. Written before the packs.
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, PageView, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install, upgrade};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;

const COUNTRY: [&str; 2] = [
    "reference/ref-stock-country-1.0.toml",
    "reference/ref-sales-country-1.0.toml",
];
const DOMAIN: [&str; 3] = ["stock", "sales", "customers"];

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

/// The shop at LOC-BUGIS, twenty shoes in it, its packs at a version; `mei` manages it, `sam` is staff, `acct` keeps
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
    let domain = DOMAIN.map(|pack| format!("domain/{pack}-{version}.toml"));
    for path in COUNTRY.iter().map(|p| p.to_string()).chain(domain) {
        let outcome = install(&installer, &manifest(&path), false, None).await;
        assert!(
            matches!(outcome, Outcome::Installed { .. }),
            "{path}: {outcome:?}"
        );
    }
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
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
    ok(&g, "owner", "stock.receive", received(20), "r0").await;
    for (person, role) in [("mei", "manager"), ("sam", "staff"), ("acct", "accountant")] {
        ok(
            &g,
            "owner",
            "actor.add",
            json!({"code": person, "kind": "person"}),
            person,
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
                &code,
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

const MEI_ASSISTANT: &str = "mei-assistant for mei";
const MEI_OFFICE: &str = "mei-office for mei";
const SAM_ASSISTANT: &str = "sam-assistant for sam";
const SAM_OFFICE: &str = "sam-office for sam";
const ACCT_ASSISTANT: &str = "acct-assistant for acct";
const ACCT_OFFICE: &str = "acct-office for acct";

fn received(quantity: i64) -> Value {
    json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
           "lines": [{"sku": "SHOE-38", "quantity": quantity.to_string(), "unit_cost": "26.00"}]})
}

fn line(price: &str) -> Value {
    json!({"sku": "SHOE-38", "quantity": "1", "unit_price": price, "tax_code": "SR"})
}

fn sold(price: &str) -> Value {
    json!({"location": "LOC-BUGIS", "lines": [line(price)], "payments": [{"method": "cash", "amount": price}]})
}

fn refund(of: &str, price: &str) -> Value {
    json!({"of": of, "lines": [{"sku": "SHOE-38", "quantity": "1"}], "restock": true,
           "payments": [{"method": "cash", "amount": price}]})
}

async fn documents(s: &Shop, doc_type: &str) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.document where doc_type = $1")
        .bind(doc_type)
        .fetch_one(&s.db.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn an_agent_records_a_sale_for_one_who_may() {
    let s = shop("1.1").await;
    for (n, agent) in [MEI_ASSISTANT, MEI_OFFICE, SAM_ASSISTANT, SAM_OFFICE]
        .iter()
        .enumerate()
    {
        ok(&s.g, agent, "sale.record", sold("59.00"), &format!("s{n}")).await;
    }
    assert_eq!(documents(&s, "sale").await, 4);
}

/// The packs give the agents' roles these commands, and `acct`'s own role has none of them.
#[tokio::test]
async fn an_agent_gets_no_more_than_its_person() {
    let s = shop("1.1").await;
    for agent in [ACCT_ASSISTANT, ACCT_OFFICE] {
        forbidden(&s.g, agent, "sale.record", sold("59.00")).await;
        forbidden(
            &s.g,
            agent,
            "note.add",
            json!({"party": "P-AMY", "body": "likes boots"}),
        )
        .await;
    }
    forbidden(&s.g, ACCT_OFFICE, "stock.receive", received(1)).await;
    // a refund is not even proposed where the person may not make one
    ok(&s.g, "owner", "sale.record", sold("59.00"), "sold").await;
    forbidden(
        &s.g,
        ACCT_ASSISTANT,
        "refund.record",
        refund("sold", "59.00"),
    )
    .await;
}

#[tokio::test]
async fn the_assistant_agent_only_proposes_a_refund() {
    let s = shop("1.1").await;
    ok(&s.g, SAM_ASSISTANT, "sale.record", sold("59.00"), "sold").await;
    let (rule, number) = held(
        &s.g,
        SAM_ASSISTANT,
        "refund.record",
        refund("sold", "59.00"),
        "back",
    )
    .await;
    assert_eq!(rule, "propose-only");
    assert_eq!(documents(&s, "refund").await, 0);
    let exchange = json!({"of": "sold", "returns": [{"sku": "SHOE-38", "quantity": "1"}], "lines": [line("65.00")],
                          "payments": [{"method": "cash", "amount": "6.00"}]});
    let (rule, _) = held(&s.g, SAM_ASSISTANT, "exchange.record", exchange, "swap").await;
    assert_eq!(rule, "propose-only");
    // staff refund, and approve nothing: sam's agent waits for a manager
    forbidden(&s.g, "sam", "approval.approve", json!({"request": number})).await;
    ok(
        &s.g,
        "mei",
        "approval.approve",
        json!({"request": number}),
        "yes",
    )
    .await;
    assert_eq!(documents(&s, "refund").await, 1);
    // and a manager decides what their own agent only proposed
    ok(&s.g, MEI_ASSISTANT, "sale.record", sold("59.00"), "sold-2").await;
    let (_, number) = held(
        &s.g,
        MEI_ASSISTANT,
        "refund.record",
        refund("sold-2", "59.00"),
        "back-2",
    )
    .await;
    ok(
        &s.g,
        "mei",
        "approval.approve",
        json!({"request": number}),
        "yes-2",
    )
    .await;
    assert_eq!(documents(&s, "refund").await, 2);
}

#[tokio::test]
async fn the_assistant_agent_has_no_invoices_no_payouts_and_no_stock() {
    let s = shop("1.1").await;
    let invoice = json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [line("59.00")]});
    let i1 = ok(&s.g, "mei", "invoice.issue", invoice.clone(), "i1").await["document"].clone();
    let quote = async |key: &str| {
        let today: String =
            sqlx::query_scalar("select (now() at time zone 'Asia/Singapore')::date::text")
                .fetch_one(&s.db.owner)
                .await
                .unwrap();
        ok(
            &s.g,
            MEI_ASSISTANT,
            "quote.create",
            json!({"location": "LOC-BUGIS", "party": "P-AMY", "lines": [line("59.00")], "valid_until": today}),
            key,
        )
        .await["document"]
            .clone()
    };
    let (q1, q2) = (quote("q1").await, quote("q2").await);
    forbidden(&s.g, MEI_ASSISTANT, "invoice.issue", invoice).await;
    forbidden(
        &s.g,
        MEI_ASSISTANT,
        "payment.record",
        json!({"invoice": i1, "method": "bank", "amount": "1.00"}),
    )
    .await;
    forbidden(&s.g, MEI_ASSISTANT, "invoice.void", json!({"invoice": i1})).await;
    forbidden(
        &s.g,
        MEI_ASSISTANT,
        "quote.accept",
        json!({"quote": q1, "as": "invoice", "location": "LOC-BUGIS"}),
    )
    .await;
    forbidden(&s.g, MEI_ASSISTANT, "stock.receive", received(1)).await;
    forbidden(
        &s.g,
        MEI_ASSISTANT,
        "stockcount.open",
        json!({"location": "LOC-BUGIS"}),
    )
    .await;
    ok(
        &s.g,
        MEI_ASSISTANT,
        "quote.accept",
        json!({"quote": q2, "as": "sale", "location": "LOC-BUGIS", "payments": [{"method": "cash", "amount": "59.00"}]}),
        "q2-sale",
    )
    .await;
}

#[tokio::test]
async fn the_back_office_agent_works_within_the_limits() {
    let s = shop("1.1").await;
    let invoice = |discount: &str| {
        let mut one = line("200.00");
        one["discount"] = json!(discount);
        json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [one]})
    };
    let i1 =
        ok(&s.g, MEI_OFFICE, "invoice.issue", invoice("40.00"), "i1").await["document"].clone();
    ok(
        &s.g,
        MEI_OFFICE,
        "payment.record",
        json!({"invoice": i1, "method": "bank", "amount": "10.00"}),
        "p1",
    )
    .await;
    let limit = async |command: &str, inputs: Value, rule: &str, key: &str| {
        assert_eq!(
            held(&s.g, MEI_OFFICE, command, inputs, key).await.0,
            rule,
            "{key}"
        );
    };
    limit(
        "invoice.issue",
        invoice("40.01"),
        "invoice-discount-limit",
        "i2",
    )
    .await;
    let mut cheap = sold("59.00");
    cheap["lines"][0]["discount"] = json!("20.00");
    cheap["payments"][0]["amount"] = json!("39.00");
    limit("sale.record", cheap, "sale-discount-limit", "s-cheap").await;
    let mut past = sold("59.00");
    past["effective_at"] = json!("2026-12-01T10:00:00+08:00");
    // for another day: held by the gate itself, for its own person
    limit("sale.record", past, "agent-other-day", "s-past").await;
    for (key, price) in [("at", "150.00"), ("over", "150.01"), ("dear", "200.00")] {
        ok(&s.g, "owner", "sale.record", sold(price), key).await;
    }
    ok(
        &s.g,
        MEI_OFFICE,
        "refund.record",
        refund("at", "150.00"),
        "r-at",
    )
    .await;
    limit(
        "refund.record",
        refund("over", "150.01"),
        "refund-limit",
        "r-over",
    )
    .await;
    // two hundred brought back for forty: a hundred and sixty goes out
    let swap = |price: &str, paid: &str| {
        json!({"of": "dear", "returns": [{"sku": "SHOE-38", "quantity": "1"}], "lines": [line(price)],
               "payments": [{"method": "cash", "amount": paid}]})
    };
    limit(
        "exchange.record",
        swap("40.00", "-160.00"),
        "exchange-limit",
        "x-over",
    )
    .await;
    ok(
        &s.g,
        MEI_OFFICE,
        "exchange.record",
        swap("50.00", "-150.00"),
        "x-at",
    )
    .await;
    // what undoes an invoice, a payment or a refund, and a payout, stay with people
    forbidden(&s.g, MEI_OFFICE, "invoice.void", json!({"invoice": i1})).await;
    forbidden(
        &s.g,
        MEI_OFFICE,
        "refund.reverse",
        json!({"refund": "R-000001"}),
    )
    .await;
}

#[tokio::test]
async fn the_back_office_agent_does_the_day_s_stock_work() {
    let s = shop("1.1").await;
    ok(&s.g, MEI_OFFICE, "stock.receive", received(5), "r1").await;
    ok(
        &s.g,
        MEI_OFFICE,
        "stock.move",
        json!({"from": "LOC-BUGIS", "to": "LOC-BACK", "lines": [{"sku": "SHOE-38", "quantity": "2"}]}),
        "m1",
    )
    .await;
    let count = ok(
        &s.g,
        MEI_OFFICE,
        "stockcount.open",
        json!({"location": "LOC-BACK"}),
        "c1",
    )
    .await["count"]
        .clone();
    ok(
        &s.g,
        MEI_OFFICE,
        "stockcount.record",
        json!({"count": count, "lines": [{"sku": "SHOE-38", "counted": "1"}]}),
        "c1-r",
    )
    .await;
    let (rule, _) = held(
        &s.g,
        MEI_OFFICE,
        "stockcount.post",
        json!({"count": count}),
        "c1-p",
    )
    .await;
    assert_eq!(rule, "stock-needs-approval");
    let lost = json!({"location": "LOC-BUGIS", "reason": "lost", "lines": [{"sku": "SHOE-38", "quantity": "1"}]});
    let (rule, _) = held(&s.g, MEI_OFFICE, "stock.adjust", lost, "a1").await;
    assert_eq!(rule, "stock-needs-approval");
    assert_eq!(documents(&s, "stock_adjustment").await, 0);
    for agent in [MEI_OFFICE, MEI_ASSISTANT] {
        forbidden(
            &s.g,
            agent,
            "location.add",
            json!({"code": "LOC-X", "name": "X", "kind": "shop"}),
        )
        .await;
    }
}

#[tokio::test]
async fn who_serves_customers_may_keep_their_notes() {
    let s = shop("1.1").await;
    for (n, actor) in [
        "mei",
        "sam",
        MEI_ASSISTANT,
        MEI_OFFICE,
        SAM_ASSISTANT,
        SAM_OFFICE,
    ]
    .iter()
    .enumerate()
    {
        ok(
            &s.g,
            actor,
            "note.add",
            json!({"party": "P-AMY", "body": "likes boots"}),
            &format!("n{n}"),
        )
        .await;
    }
    forbidden(
        &s.g,
        "acct",
        "note.add",
        json!({"party": "P-AMY", "body": "owes"}),
    )
    .await;
}

/// Five refunds a day are the back-office agent's: the rule on the amount holds each alone, and ten of 149.00 are 1,490.00. The
/// sixth is the person's, and exchanges have five of their own.
#[tokio::test]
async fn the_back_office_agent_refunds_five_times_a_day() {
    let s = shop("1.1").await;
    for n in 0..7 {
        ok(
            &s.g,
            "owner",
            "sale.record",
            sold("59.00"),
            &format!("s{n}"),
        )
        .await;
    }
    for n in 0..5 {
        ok(
            &s.g,
            MEI_OFFICE,
            "refund.record",
            refund(&format!("s{n}"), "59.00"),
            &format!("back-{n}"),
        )
        .await;
    }
    let sixth = run(
        &s.g,
        MEI_OFFICE,
        "refund.record",
        refund("s5", "59.00"),
        "back-5",
    )
    .await;
    let error = sixth.error_body().unwrap_or_else(|| panic!("{sixth:?}"));
    assert_eq!(
        error.rule.as_ref().unwrap().id,
        "access.limit-per-day",
        "{error:?}"
    );
    assert_eq!(documents(&s, "refund").await, 5);
    ok(
        &s.g,
        "mei",
        "refund.record",
        refund("s5", "59.00"),
        "r5-mei",
    )
    .await;
    let swap = json!({"of": "s6", "returns": [{"sku": "SHOE-38", "quantity": "1"}], "lines": [line("59.00")],
                      "payments": [{"method": "cash", "amount": "0.00"}]});
    ok(&s.g, MEI_OFFICE, "exchange.record", swap, "x1").await;
}

/// A business with the packs of 1.0 gets the agents' permissions by upgrading them, and nothing else of it changes.
#[tokio::test]
async fn an_upgrade_from_1_0_gives_the_agents_their_permissions() {
    let s = shop("1.0").await;
    forbidden(&s.g, MEI_ASSISTANT, "sale.record", sold("59.00")).await;
    forbidden(&s.g, MEI_OFFICE, "stock.receive", received(1)).await;
    forbidden(
        &s.g,
        "mei",
        "note.add",
        json!({"party": "P-AMY", "body": "likes boots"}),
    )
    .await;
    ok(&s.g, "mei", "sale.record", sold("59.00"), "before").await;
    for pack in DOMAIN {
        let outcome = upgrade(
            &s.installer,
            &manifest(&format!("domain/{pack}-1.1.toml")),
            false,
            None,
        )
        .await;
        assert!(
            matches!(outcome, Outcome::Upgraded { .. }),
            "{pack}: {outcome:?}"
        );
    }
    ok(&s.g, MEI_ASSISTANT, "sale.record", sold("59.00"), "after").await;
    ok(&s.g, MEI_OFFICE, "stock.receive", received(1), "after-r").await;
    ok(
        &s.g,
        "mei",
        "note.add",
        json!({"party": "P-AMY", "body": "likes boots"}),
        "after-n",
    )
    .await;
    ok(&s.g, "owner", "sale.record", sold("200.00"), "dear").await;
    let (rule, _) = held(
        &s.g,
        MEI_OFFICE,
        "refund.record",
        refund("dear", "200.00"),
        "back",
    )
    .await;
    assert_eq!(rule, "refund-limit", "a rule of 1.0 now names the agent");
    let (rule, _) = held(
        &s.g,
        MEI_ASSISTANT,
        "refund.record",
        refund("before", "59.00"),
        "back-2",
    )
    .await;
    assert_eq!(rule, "propose-only");
}

/// Where a business starts says how a sale is paid and taxed: `sale.record` asks for both, and no one should guess.
#[tokio::test]
async fn the_business_described_says_how_a_sale_is_paid_and_taxed() {
    let s = shop("1.1").await;
    let described =
        s.g.read_as(
            &who(MEI_ASSISTANT),
            "business.describe",
            &Default::default(),
        )
        .await;
    let sales = &described.result_value().unwrap()["sales"];
    // PayNow has its account by the country pack's default; the card has none here
    assert_eq!(
        sales["ways_to_pay"],
        json!(["bank", "cash", "paynow"]),
        "{sales}"
    );
    assert!(sales["note"].is_null(), "{sales}");
    let codes: Vec<(&str, Option<&str>)> = sales["tax_codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|code| (code["code"].as_str().unwrap(), code["rate"].as_str()))
        .collect();
    // a purchase's codes are not a sale's; the rate is today's, and a code without a rate table has none
    assert_eq!(codes, [("ES", None), ("SR", Some("9")), ("ZR", Some("0"))]);
}

/// The sales pack installed and nothing set up: `business.describe` says so, and the skill then keeps a goods journal.
#[tokio::test]
async fn a_shop_with_no_way_to_pay_is_told_so() {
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
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let sales = async || {
        let described = g
            .read_as(&who("owner"), "business.describe", &Default::default())
            .await;
        described.result_value().unwrap()["sales"].clone()
    };
    assert!(sales().await.is_null(), "no sales pack: nothing of sales");
    let installer = Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    // without the country's pack no method has an account
    install(&installer, &manifest("domain/sales-1.1.toml"), false, None).await;
    let said = sales().await;
    assert_eq!(said["ways_to_pay"], json!([]), "{said}");
    assert_eq!(said["note"], "no way to pay is set", "{said}");
}

/// The customers pack's grants open the contacts, not the personal fields: those keep their class (M3).
#[tokio::test]
async fn a_customer_s_phone_keeps_its_class() {
    let s = shop("1.1").await;
    ok(
        &s.g,
        "owner",
        "party.add",
        json!({"code": "P-BEA", "kind": "person", "name": "Bea", "phone": "+6581234567", "roles": ["customer"]}),
        "bea",
    )
    .await;
    // a role of the business, given the customers and no class
    ok(
        &s.g,
        "owner",
        "role.add",
        json!({"code": "caller", "name": "Caller", "for_kind": "person"}),
        "r-caller",
    )
    .await;
    for (n, resource) in ["group:customers", "group:master-data-read"]
        .iter()
        .enumerate()
    {
        ok(
            &s.g,
            "owner",
            "permission.set",
            json!({"role": "caller", "resource": resource, "scope": "unit"}),
            &format!("p-caller-{n}"),
        )
        .await;
    }
    ok(
        &s.g,
        "owner",
        "actor.add",
        json!({"code": "cal", "kind": "person"}),
        "a-cal",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "role.grant",
        json!({"actor": "cal", "role": "caller", "units": ["ROOT"]}),
        "g-cal",
    )
    .await;
    let inputs = json!({"party": "P-BEA"}).as_object().cloned().unwrap();
    let phone = async |actor: &str| {
        let reply = s.g.read_as(&who(actor), "customer.get", &inputs).await;
        assert!(reply.is_ok(), "{actor}: {reply:?}");
        format!("{reply:?}").contains("81234567")
    };
    assert!(
        phone(SAM_ASSISTANT).await,
        "the assistant holds the personal class, as its person does"
    );
    assert!(!phone("cal").await, "a role without the class");
}

// ---------------------------------------------------------------- the day (M8)

/// A time of the business's own clock, some days from today: `2026-12-21T20:00:00+08:00`.
async fn at(s: &Shop, days: i32, clock: &str) -> String {
    let day: String =
        sqlx::query_scalar("select ((now() at time zone 'Asia/Singapore')::date + $1::int)::text")
            .bind(days)
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    format!("{day}T{clock}+08:00")
}

fn sold_on(when: &str) -> Value {
    let mut sale = sold("59.00");
    sale["effective_at"] = json!(when);
    sale
}

async fn preview(g: &Gate, actor: &str, command: &str, inputs: Value) -> Reply {
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    };
    g.run_as(&who(actor), command, &request, None, true).await
}

/// The words of a reply's warnings about the day.
fn day_said(reply: &Reply) -> Vec<String> {
    reply
        .warnings()
        .iter()
        .filter(|warning| warning["rule"] == "recorded-for-another-day")
        .map(|warning| warning["message"].as_str().unwrap().to_string())
        .collect()
}

/// An agent's sale for another day is not recorded: it waits for its own person, who is told the day in words and
/// decides alone, as the owner of a business of one must. A sale for today, named or not, is recorded.
#[tokio::test]
async fn an_agent_s_sale_of_another_day_waits_for_its_person() {
    let s = shop("1.1").await;
    let yesterday = at(&s, -1, "15:00:00").await;
    let said = preview(&s.g, MEI_ASSISTANT, "sale.record", sold_on(&yesterday)).await;
    let e = said.error_body().unwrap();
    assert_eq!(
        e.code,
        ErrorCode::NeedsApproval,
        "the preview says so: {e:?}"
    );
    assert!(
        e.message.contains(", yesterday: a person decides"),
        "{}",
        e.message
    );
    let (rule, number) = held(
        &s.g,
        MEI_ASSISTANT,
        "sale.record",
        sold_on(&yesterday),
        "past",
    )
    .await;
    assert_eq!(rule, "agent-other-day");
    assert_eq!(documents(&s, "sale").await, 0);
    // the page says the day by itself
    let PageView::Request(page) = s.g.page_request("mei", &number).await.unwrap() else {
        panic!("mei finds {number}");
    };
    assert!(
        page["dated"].as_str().unwrap().ends_with(", yesterday"),
        "{page}"
    );
    assert!(
        page["rules"][0]["words"]
            .as_str()
            .unwrap()
            .contains("another day"),
        "{page}"
    );
    // its own person decides, and is told once more
    let done = run(
        &s.g,
        "mei",
        "approval.approve",
        json!({"request": number}),
        "yes",
    )
    .await;
    assert!(done.is_ok(), "{done:?}");
    assert!(day_said(&done)[0].ends_with(", yesterday"), "{done:?}");
    let day: String = sqlx::query_scalar(
        "select (effective_at at time zone 'Asia/Singapore')::date::text from kernel.document where doc_type = 'sale'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert!(yesterday.starts_with(&day), "on its own day: {day}");
    // the agent sends it once more: it is done, and named, so no second sale is made under another key
    let again = run(
        &s.g,
        MEI_ASSISTANT,
        "sale.record",
        sold_on(&yesterday),
        "past",
    )
    .await;
    assert!(again.is_ok() && again.is_replayed(), "{again:?}");
    let sale: String =
        sqlx::query_scalar("select number from kernel.document where doc_type = 'sale'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    let told = again.result_value().unwrap();
    assert_eq!(told["documents"], json!([sale]), "{told}");
    assert_eq!(told["decided_by"], "mei", "{told}");
    assert_eq!(documents(&s, "sale").await, 1);
    // tomorrow is another day too, of what may be dated ahead
    let ahead = json!({"kind": "money", "effective_at": at(&s, 1, "09:00:00").await, "lines": [
        {"account": "CASH", "amount_minor": 100, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -100, "currency": "SGD"}]});
    assert_eq!(
        held(&s.g, MEI_OFFICE, "journal.post", ahead, "ahead")
            .await
            .0,
        "agent-other-day"
    );
    // today: named, and not
    let today = at(&s, 0, "00:00:00").await;
    for (inputs, key) in [(sold_on(&today), "named"), (sold("59.00"), "now")] {
        let reply = run(&s.g, MEI_ASSISTANT, "sale.record", inputs, key).await;
        assert!(reply.is_ok(), "{key}: {reply:?}");
        assert_eq!(day_said(&reply), Vec::<String>::new());
    }
}

/// A person's entry for another day is recorded, and the answer says the day, in the preview as in the commit.
#[tokio::test]
async fn a_person_is_told_the_day() {
    let s = shop("1.1").await;
    let when = at(&s, -166, "10:00:00").await;
    let before = preview(&s.g, "owner", "sale.record", sold_on(&when)).await;
    let done = run(&s.g, "owner", "sale.record", sold_on(&when), "july").await;
    for reply in [&before, &done] {
        assert!(reply.is_ok(), "{reply:?}");
        let said = day_said(reply);
        assert_eq!(said.len(), 1, "{reply:?}");
        assert!(
            said[0].starts_with("recorded for ") && said[0].ends_with(", 166 days ago"),
            "{said:?}"
        );
    }
    let now = run(&s.g, "owner", "sale.record", sold("59.00"), "now").await;
    assert_eq!(day_said(&now), Vec::<String>::new());
}

/// The day is the business's, whatever offset the time was written with: neither the gate's hold nor a rule on `date`
/// is passed by writing yesterday evening as this morning somewhere else.
#[tokio::test]
async fn a_day_is_not_what_the_offset_makes_of_it() {
    let s = shop("1.1").await;
    // yesterday at 20:00 here is today at 02:00, fourteen hours ahead of Greenwich
    let today = at(&s, 0, "02:00:00").await;
    let elsewhere = today.replace("+08:00", "+14:00");
    assert_eq!(
        held(&s.g, "sam", "sale.record", sold_on(&elsewhere), "sam-past")
            .await
            .0,
        "sale-back-dated"
    );
    assert_eq!(
        held(
            &s.g,
            MEI_ASSISTANT,
            "sale.record",
            sold_on(&elsewhere),
            "mei-past"
        )
        .await
        .0,
        "agent-other-day"
    );
    // and midnight here is still yesterday in Greenwich, and west of it
    for (clock, offset) in [("16:00:00", "Z"), ("04:00:00", "-12:00")] {
        let midnight = at(&s, -1, clock).await.replace("+08:00", offset);
        ok(
            &s.g,
            "sam",
            "sale.record",
            sold_on(&midnight),
            &format!("sam{offset}"),
        )
        .await;
        ok(
            &s.g,
            MEI_ASSISTANT,
            "sale.record",
            sold_on(&midnight),
            &format!("mei{offset}"),
        )
        .await;
    }
}

/// Beside a rule that asks for another person, that rule stands: the staff's own agent is no way around it.
#[tokio::test]
async fn a_rule_s_approval_is_not_given_by_the_agent_s_person() {
    let s = shop("1.1").await;
    let yesterday = at(&s, -1, "15:00:00").await;
    let reply = run(
        &s.g,
        SAM_ASSISTANT,
        "sale.record",
        sold_on(&yesterday),
        "past",
    )
    .await;
    let e = reply.error_body().unwrap();
    let rules: Vec<&str> = e.facts["rules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["code"].as_str().unwrap())
        .collect();
    assert_eq!(rules, ["sale-back-dated", "agent-other-day"], "{e:?}");
    let number = e.facts["request"].as_str().unwrap();
    let own = run(
        &s.g,
        "sam",
        "approval.approve",
        json!({"request": number}),
        "sam-yes",
    )
    .await;
    assert_eq!(own.error_body().unwrap().code, ErrorCode::Forbidden);
    // and of mei's agent a refund over the limit and of another day is not mei's to approve
    ok(&s.g, "owner", "sale.record", sold("200.00"), "dear").await;
    let mut back = refund("dear", "200.00");
    back["effective_at"] = json!(at(&s, -1, "15:00:00").await);
    let reply = run(&s.g, MEI_OFFICE, "refund.record", back, "back").await;
    let number = reply.error_body().unwrap().facts["request"].clone();
    let own = run(
        &s.g,
        "mei",
        "approval.approve",
        json!({"request": number}),
        "mei-yes",
    )
    .await;
    assert_eq!(
        own.error_body().unwrap().code,
        ErrorCode::Forbidden,
        "{own:?}"
    );
}

/// The codes of the gate's own holds are not to be had: a rule of that code would be the agent's person's to approve.
#[tokio::test]
async fn no_rule_takes_the_gate_s_own_codes() {
    let s = shop("1.1").await;
    for code in ["agent-other-day", "propose-only"] {
        let rule = json!({"code": code, "applies_to": "command:sale.record", "effect": "approval", "condition": "date < today"});
        let reply = run(&s.g, "owner", "rule.set", rule, code).await;
        assert_eq!(
            reply.error_body().unwrap().code,
            ErrorCode::Invalid,
            "{code}: {reply:?}"
        );
    }
}

/// Each date a command takes is the day it is recorded for, and then the gate looks at it, or of something else, and
/// then it is named here. A new one fails this test until somebody has decided.
#[tokio::test]
async fn every_date_of_a_command_is_known() {
    fn walk(
        command: &str,
        within: &str,
        inputs: &[ledger_api::InputSpec],
        unknown: &mut Vec<String>,
    ) {
        let of_something_else = ["valid_from", "valid_to", "expires_at"];
        for input in inputs {
            let dates = matches!(
                input.kind,
                ledger_api::InputKind::Date | ledger_api::InputKind::Time
            );
            let name = input.name.as_str();
            // a day inside a list is not looked at by the gate, whatever its name
            let looked_at = within.is_empty() && ledger_control::rules::DAYS.contains(&name);
            if dates && !looked_at && !of_something_else.contains(&name) {
                unknown.push(format!("{command} {within}{name}"));
            }
            walk(command, &format!("{within}{name}."), &input.fields, unknown);
        }
    }
    let s = shop("1.1").await;
    let mut unknown = Vec::new();
    for command in &s.g.registry().commands {
        walk(&command.name, "", &command.inputs, &mut unknown);
        let days = command
            .inputs
            .iter()
            .filter(|input| ledger_control::rules::DAYS.contains(&input.name.as_str()));
        assert!(
            days.count() < 2,
            "{} names two days: the gate looks at the first",
            command.name
        );
    }
    // each is a day of its own, not the day the command is recorded for
    assert_eq!(
        unknown,
        [
            "pack.begin review.on",             // when an accountant looked at the pack
            "customer.add consent.at",          // when the customer said it
            "consent.record at",                // the same
            "contact.plan due_on",              // a day to come
            "contact.plan registry_checked_on", // when somebody looked
            "invoice.issue due_on",             // when it is to be paid
            "quote.create valid_until",         // the quote's last day
            "quote.accept due_on",              // its invoice's
            // when the platform took or gave the money. A day before the first one moves a row's fee, so no agent says it: see below
            "payout.record transactions.happened_at",
            "stock.receive invoiced_on", // the day on the supplier's tax invoice
            "stock.invoice invoiced_on", // the same
        ]
    );
    let row = json!({"kind": "charge", "order": "1001", "amount": "20.00", "fee": "1.00", "net": "19.00",
                     "happened_at": "2024-01-02T10:00:00+08:00"});
    let payout = json!({"reference": "PAY-1", "paid_on": "2024-01-05", "transactions": [row], "net": "19.00"});
    for agent in [MEI_ASSISTANT, MEI_OFFICE] {
        forbidden(&s.g, agent, "payout.record", payout.clone()).await;
    }
}

/// An agent's file of opening balances for another day is refused once, before any row runs; a person applies it.
#[tokio::test]
async fn an_agent_s_file_of_another_day_is_refused_once() {
    let s = shop("1.1").await;
    let headers = ["account", "sku", "quantity", "amount"];
    let rows: Vec<Value> = (1..=3)
        .map(|n| json!({"n": n, "cells": ["CASH", "", "", format!("{n}.00")]}))
        .collect();
    ok(
        &s.g,
        "owner",
        "account.add",
        json!({"code": "OPENING", "name": "Opening", "kind": "money", "currency": "SGD", "allow_negative": true}),
        "op",
    )
    .await;
    let up = json!({"kind": "opening_balances", "file_name": "open.csv", "file_digest": "a".repeat(128),
                    "headers": headers, "total_rows": rows.len(), "rows": rows});
    let batch = ok(&s.g, MEI_OFFICE, "import.upload", up, "up").await["batch"].clone();
    let when = at(&s, -30, "00:00:00").await;
    ok(
        &s.g,
        MEI_OFFICE,
        "import.map",
        json!({"batch": batch, "proposed": true, "fixed": {"effective_at": when}}),
        "map",
    )
    .await;
    ok(
        &s.g,
        MEI_OFFICE,
        "import.preview",
        json!({"batch": batch}),
        "pv",
    )
    .await;
    let apply = async |actor: &str, key: &str| {
        let request = CommandRequest {
            inputs: json!({"batch": batch}).as_object().cloned().unwrap(),
            reason: None,
            source: None,
            state_token: None,
        };
        ledger_services::run_as(
            &s.g,
            &who(actor),
            "import.apply",
            &request,
            Some(key),
            false,
        )
        .await
    };
    let events = "select count(*) from kernel.event";
    let before: i64 = sqlx::query_scalar(events)
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    let refused = apply(MEI_OFFICE, "a1").await;
    let e = refused.error_body().unwrap();
    assert_eq!(
        (e.code, e.rule.as_ref().unwrap().id.as_str()),
        (ErrorCode::Refused, "agent-other-day")
    );
    assert!(
        e.message.starts_with("3 of this page's 3 rows") && e.message.contains("30 days ago"),
        "{}",
        e.message
    );
    let after: i64 = sqlx::query_scalar(events)
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    assert_eq!(after, before, "no row ran, and no request was made");
    let done = apply("mei", "a2").await;
    assert_eq!(
        done.result_value().unwrap()["counts"]["applied"],
        3,
        "{done:?}"
    );
}

/// Hours ahead of Greenwich where it is between 23:00 and midnight, and where midnight has just been, at this hour of UTC.
fn around_midnight(hour: i32) -> [i32; 2] {
    // one hour further east than the late one, never a zone of its own: that could be a day behind
    let late = (23 - hour + 11).rem_euclid(24) - 11;
    [late, late + 1]
}

/// The two are two days at every hour, so the test below holds whenever it is run.
#[test]
fn around_midnight_is_two_days_at_every_hour() {
    for hour in 0..24 {
        let [late, early] = around_midnight(hour);
        assert_eq!((hour + late).rem_euclid(24), 23, "at {hour} UTC");
        assert_eq!((hour + early).rem_euclid(24), 0, "at {hour} UTC");
        assert_ne!(
            (hour + late).div_euclid(24),
            (hour + early).div_euclid(24),
            "one day in both zones at {hour} UTC"
        );
    }
}

/// `business describe` says which day it is where the business is: checked in a zone where it is about to be midnight and
/// in one where it has just been, whatever the hour of the test.
#[tokio::test]
async fn the_business_described_says_its_own_day() {
    let s = shop("1.1").await;
    let hour: i32 = sqlx::query_scalar("select extract(hour from now() at time zone 'UTC')::int")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    let mut days = Vec::new();
    for ahead in around_midnight(hour) {
        // the names of these zones have the sign turned
        let zone = format!("Etc/GMT{:+}", -ahead);
        sqlx::query("update foundation.business set time_zone = $1")
            .bind(&zone)
            .execute(&s.db.owner)
            .await
            .unwrap();
        // counted here from the seconds since 1970, not by the zone's name
        let expected: (String, String) = sqlx::query_as(
            "select to_char(d, 'YYYY-MM-DD'), trim(to_char(d, 'Day')) \
               from (select timestamp 'epoch' + (extract(epoch from now()) + $1 * 3600) * interval '1 second' as d) t",
        )
        .bind(ahead)
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
        let reply =
            s.g.read_as(
                &who(MEI_ASSISTANT),
                "business.describe",
                &Default::default(),
            )
            .await;
        let described = reply.result_value().unwrap();
        let today = &described["today"];
        assert_eq!(
            (&today["date"], &today["weekday"]),
            (&json!(expected.0), &json!(expected.1)),
            "{zone}"
        );
        assert_eq!(today["offset"], format!("{ahead:+03}:00"), "{zone}");
        assert!(
            described["held_by"]
                .as_array()
                .unwrap()
                .iter()
                .any(|rule| rule["code"] == "agent-other-day")
        );
        days.push(expected.0);
    }
    assert_ne!(days[0], days[1], "two zones, two days, at one moment");
    let owner =
        s.g.read_as(&who("owner"), "business.describe", &Default::default())
            .await;
    let held_by = owner.result_value().unwrap()["held_by"].clone();
    assert!(
        !held_by.to_string().contains("agent-other-day"),
        "a person's isn't held: {held_by}"
    );
}

/// A file of opening balances of cash, a day to each row: its batch, mapped and previewed by mei's agent.
async fn openings(s: &Shop, days: &[String], key: &str) -> String {
    let made = run(
        &s.g,
        "owner",
        "account.add",
        json!({"code": "OPENING", "name": "Opening", "kind": "money", "currency": "SGD", "allow_negative": true}),
        "op",
    )
    .await;
    assert!(made.is_ok(), "{made:?}");
    let rows: Vec<Value> = days
        .iter()
        .enumerate()
        .map(|(n, day)| json!({"n": n + 1, "cells": ["CASH", format!("{}.00", n + 1), day]}))
        .collect();
    let up = json!({"kind": "opening_balances", "file_name": "open.csv", "file_digest": "b".repeat(128),
                    "headers": ["account", "amount", "day"], "total_rows": rows.len(), "rows": rows});
    let batch = ok(&s.g, MEI_OFFICE, "import.upload", up, &format!("{key}-up")).await["batch"]
        .as_str()
        .unwrap()
        .to_string();
    let columns = json!({"1": "account", "2": "amount", "3": "effective_at"});
    ok(
        &s.g,
        MEI_OFFICE,
        "import.map",
        json!({"batch": batch, "columns": columns}),
        &format!("{key}-map"),
    )
    .await;
    ok(
        &s.g,
        MEI_OFFICE,
        "import.preview",
        json!({"batch": batch}),
        &format!("{key}-pv"),
    )
    .await;
    batch
}

async fn apply(s: &Shop, actor: &str, inputs: Value, key: &str) -> Reply {
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap(),
        reason: None,
        source: None,
        state_token: None,
    };
    ledger_services::run_as(
        &s.g,
        &who(actor),
        "import.apply",
        &request,
        Some(key),
        false,
    )
    .await
}

/// A row whose day does not exist hides nothing: the others of another day are counted, and the page is refused once.
#[tokio::test]
async fn an_impossible_day_does_not_open_the_gate_for_its_page() {
    let s = shop("1.1").await;
    let past = at(&s, -1, "00:00:00").await;
    let days = [past.clone(), "2026-11-31T00:00:00+08:00".to_string(), past];
    let batch = openings(&s, &days, "bad").await;
    let refused = apply(&s, MEI_OFFICE, json!({"batch": batch}), "a1").await;
    let e = refused.error_body().unwrap();
    assert_eq!(e.rule.as_ref().unwrap().id, "agent-other-day", "{e:?}");
    assert!(
        e.message.starts_with("2 of this page's 3 rows"),
        "{}",
        e.message
    );
    let requests: i64 = sqlx::query_scalar("select count(*) from control.pending_command")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    assert_eq!(requests, 0);
}

/// A file is applied by pages: the page of today stands, the page of yesterday is refused, and the person's own apply
/// does what is left, each row once.
#[tokio::test]
async fn a_page_of_today_stands_and_the_rest_waits_for_a_person() {
    let s = shop("1.1").await;
    let (today, past) = (at(&s, 0, "00:00:00").await, at(&s, -1, "00:00:00").await);
    let batch = openings(&s, &[today.clone(), today, past.clone(), past], "two").await;
    let first = apply(&s, MEI_OFFICE, json!({"batch": batch, "limit": 2}), "p1").await;
    assert_eq!(
        first.result_value().unwrap()["counts"]["applied"],
        2,
        "{first:?}"
    );
    let second = apply(
        &s,
        MEI_OFFICE,
        json!({"batch": batch, "after": 2, "limit": 2}),
        "p2",
    )
    .await;
    assert_eq!(
        second.error_body().unwrap().rule.as_ref().unwrap().id,
        "agent-other-day"
    );
    let rest = apply(&s, "mei", json!({"batch": batch}), "p3").await;
    let counts = &rest.result_value().unwrap()["counts"];
    assert_eq!(
        (&counts["done"], &counts["applied"]),
        (&json!(2), &json!(2)),
        "{rest:?}"
    );
    let entries: i64 =
        sqlx::query_scalar("select count(*) from kernel.event where command = 'journal.post'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(entries, 4);
}

/// A day that does not exist is an input to correct, for a person and an agent, not a fault to try again.
#[tokio::test]
async fn a_day_that_does_not_exist_is_invalid() {
    let s = shop("1.1").await;
    let journal = json!({"kind": "money", "effective_at": "2026-11-31T10:00:00+08:00", "lines": [
        {"account": "CASH", "amount_minor": 100, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -100, "currency": "SGD"}]});
    let rule = json!({"code": "r", "applies_to": "*", "effect": "warn", "condition": "date < today", "valid_from": "2026-02-30"});
    for (actor, command, inputs, says) in [
        (
            "owner",
            "journal.post",
            journal.clone(),
            "effective_at: there is no such day or time: 2026-11-31T10:00:00+08:00",
        ),
        (
            MEI_OFFICE,
            "journal.post",
            journal,
            "effective_at: there is no such day or time: 2026-11-31T10:00:00+08:00",
        ),
        (
            "owner",
            "rule.set",
            rule,
            "valid_from: there is no such day or time: 2026-02-30",
        ),
    ] {
        let reply = run(
            &s.g,
            actor,
            command,
            inputs,
            &format!("no-{actor}-{command}"),
        )
        .await;
        let e = reply.error_body().unwrap();
        assert_eq!(
            (e.code, e.message.as_str(), e.retry),
            (ErrorCode::Invalid, says, false),
            "{actor}"
        );
    }
}

/// What judges the rules gives a list; if it ever gives anything else, nothing is recorded, by anyone.
#[tokio::test]
async fn rules_that_cannot_be_judged_stop_the_command() {
    for function in ["control.judge", "control.expression_rules"] {
        let s = shop("1.1").await;
        // a fault made here: the function answers with something that is no list
        let broken = format!(
            "create or replace function {function}(facts jsonb) returns jsonb language sql stable security definer \
             set search_path = pg_catalog, pg_temp as $$ select '{{}}'::jsonb $$"
        );
        sqlx::query(sqlx::AssertSqlSafe(broken))
            .execute(&s.db.owner)
            .await
            .unwrap();
        for (actor, key) in [("owner", "o"), (MEI_ASSISTANT, "a")] {
            let reply = run(&s.g, actor, "sale.record", sold("59.00"), key).await;
            assert_eq!(
                reply.error_body().unwrap().code,
                ErrorCode::Error,
                "{function} {actor}: {reply:?}"
            );
        }
        assert_eq!(documents(&s, "sale").await, 0, "{function}");
    }
}

// ---------------------------------------------------------------- the day a request was asked (M8)

/// A request made to have waited: asked some days ago, as its row says. Nothing in the service can do this.
async fn asked_days_ago(s: &Shop, number: &str, days: i32) {
    let mut tx = s.db.owner.begin().await.unwrap();
    sqlx::query("alter table control.pending_command disable trigger user")
        .execute(&mut *tx)
        .await
        .unwrap();
    let moved = sqlx::query(
        "update control.pending_command set created_at = created_at - $2 * interval '1 day' where number = $1",
    )
    .bind(number)
    .bind(days)
    .execute(&mut *tx)
    .await
    .unwrap();
    assert_eq!(moved.rows_affected(), 1);
    sqlx::query("alter table control.pending_command enable trigger user")
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

/// The newest document of a type: its business day, and the day its event's entries take effect.
async fn day_of(s: &Shop, doc_type: &str) -> (String, String) {
    sqlx::query_as(
        "select (d.effective_at at time zone 'Asia/Singapore')::date::text, \
                (select max((e.effective_at at time zone 'Asia/Singapore')::date)::text from kernel.entry e \
                  where e.business_id = d.business_id and e.event_id = d.created_event_id) \
           from kernel.document d where d.doc_type = $1 order by d.id desc limit 1",
    )
    .bind(doc_type)
    .fetch_one(&s.db.owner)
    .await
    .unwrap()
}

async fn approve(s: &Shop, who: &str, number: &str, key: &str) -> Reply {
    run(
        &s.g,
        who,
        "approval.approve",
        json!({"request": number}),
        key,
    )
    .await
}

fn cheap() -> Value {
    let mut sale = sold("59.00");
    sale["lines"][0]["discount"] = json!("20.00");
    sale["payments"][0]["amount"] = json!("39.00");
    sale
}

/// A refund asked on Monday evening and approved on Wednesday stands on Monday; the page says so before, the answer after,
/// and who asked was told the day at once.
#[tokio::test]
async fn a_request_is_recorded_on_the_day_it_was_asked() {
    let s = shop("1.1").await;
    let mut sale = sold("200.00");
    sale["effective_at"] = json!(at(&s, -5, "10:00:00").await);
    ok(&s.g, "owner", "sale.record", sale, "dear").await;
    let reply = run(
        &s.g,
        "sam",
        "refund.record",
        refund("dear", "200.00"),
        "back",
    )
    .await;
    let facts = &reply.error_body().unwrap().facts;
    let today = at(&s, 0, "00:00:00").await;
    assert_eq!(facts["recorded_for"], today[..10], "{facts:?}");
    let number = facts["request"].as_str().unwrap().to_string();
    let page = async || match s.g.page_request("mei", &number).await.unwrap() {
        PageView::Request(page) => page,
        _ => panic!("mei finds {number}"),
    };
    assert!(
        page().await["dated"].is_null(),
        "asked today: nothing to say"
    );
    asked_days_ago(&s, &number, 2).await;
    let waiting = ok_read(&s, "approval.get", json!({"request": number})).await;
    assert_eq!(
        waiting["recorded_for"],
        json!(at(&s, -2, "00:00:00").await[..10]),
        "{waiting}"
    );
    assert!(
        waiting["because"].is_string() && waiting["inputs"]["effective_at"].is_null(),
        "{waiting}"
    );
    assert!(
        page().await["dated"]
            .as_str()
            .unwrap()
            .ends_with(", 2 days ago")
    );
    // the list says the same day, and nothing of one asked today
    let line = async || {
        let list = ok_read(&s, "approval.list", json!({})).await;
        let all = list["requests"].as_array().unwrap();
        all.iter()
            .find(|one| one["request"] == number)
            .unwrap()
            .clone()
    };
    assert!(line().await["day"].is_string(), "{}", line().await);
    let done = approve(&s, "mei", &number, "yes").await;
    assert!(done.is_ok(), "{done:?}");
    assert!(day_said(&done)[0].ends_with(", 2 days ago"), "{done:?}");
    assert!(
        done.result_value().unwrap()["because"].is_string(),
        "{done:?}"
    );
    let asked = at(&s, -2, "00:00:00").await[..10].to_string();
    assert_eq!(day_of(&s, "refund").await, (asked.clone(), asked.clone()));
    // the event holds a moment that nobody sent, and says so
    let result: Value = sqlx::query_scalar(
        "select result from kernel.event where command = 'refund.record' order by seq desc limit 1",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(result["recorded_for"], json!(asked), "{result}");
    assert!(
        result["because"]
            .as_str()
            .unwrap()
            .contains("the request named no day"),
        "{result}"
    );
}

/// The days it waited are not held against it: a rule on `date < today` judges it by the today of the day it was asked,
/// whether it named that day or none. One approval settles it.
#[tokio::test]
async fn waiting_makes_no_back_dated_sale() {
    let s = shop("1.1").await;
    let mut named = cheap();
    named["effective_at"] = json!(at(&s, 0, "00:00:00").await);
    for (key, sale) in [("none", cheap()), ("named", named)] {
        let (rule, number) = held(&s.g, "sam", "sale.record", sale, key).await;
        assert_eq!(rule, "sale-discount-limit");
        asked_days_ago(&s, &number, 1).await;
        let done = approve(&s, "mei", &number, &format!("yes-{key}")).await;
        assert!(done.is_ok(), "{key}: {done:?}");
    }
    assert_eq!(documents(&s, "sale").await, 2);
}

/// An agent's own hold keeps the day the agent named, not the day it asked.
#[tokio::test]
async fn a_day_that_was_named_stays() {
    let s = shop("1.1").await;
    let when = at(&s, -9, "15:00:00").await;
    let (_, number) = held(&s.g, MEI_ASSISTANT, "sale.record", sold_on(&when), "past").await;
    asked_days_ago(&s, &number, 3).await;
    assert!(approve(&s, "mei", &number, "yes").await.is_ok());
    assert_eq!(day_of(&s, "sale").await.0, when[..10]);
    // the agent's own word: nothing is said of another
    let result: Value = sqlx::query_scalar(
        "select result from kernel.event where command = 'sale.record' order by seq desc limit 1",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert!(result["because"].is_null(), "{result}");
}

/// A change of a record holds from its approval: kept to the day it was asked, it would come to lie behind a change made
/// since, and nobody would notice that what they approved never took effect.
#[tokio::test]
async fn a_change_of_a_record_holds_from_its_approval() {
    let s = shop("1.1").await;
    let rule = json!({"code": "names", "applies_to": "command:party.update", "effect": "approval",
                      "condition": "actor.kind == \"person\"", "roles": ["manager"]});
    ok(&s.g, "owner", "rule.set", rule, "names").await;
    let named = |name: &str| json!({"code": "P-AMY", "name": name});
    let (_, number) = held(&s.g, "mei", "party.update", named("Amy Two"), "two").await;
    asked_days_ago(&s, &number, 1).await;
    ok(&s.g, "owner", "party.update", named("Amy One"), "one").await;
    let done = approve(&s, "owner", &number, "yes").await;
    assert!(done.is_ok(), "{done:?}");
    // and it is said, as the command stands on another day than it was asked
    assert!(day_said(&done)[0].starts_with("asked on "), "{done:?}");
    let seen =
        s.g.read_as(
            &who("owner"),
            "record.get",
            json!({"type": "party", "code": "P-AMY"})
                .as_object()
                .unwrap(),
        )
        .await;
    assert!(seen.to_json().contains("Amy Two"), "{seen:?}");
}

/// A command that takes no day stands on the day it is approved, and both the page and the answer say so.
#[tokio::test]
async fn a_command_without_a_day_says_where_it_stands() {
    let s = shop("1.1").await;
    let mut one = line("200.00");
    one["discount"] = json!("40.01");
    let invoice = json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [one]});
    let reply = run(&s.g, MEI_OFFICE, "invoice.issue", invoice, "inv").await;
    let facts = &reply.error_body().unwrap().facts;
    assert!(
        facts.get("recorded_for").is_none(),
        "no day to promise: {facts:?}"
    );
    let number = facts["request"].as_str().unwrap().to_string();
    asked_days_ago(&s, &number, 1).await;
    let PageView::Request(page) = s.g.page_request("owner", &number).await.unwrap() else {
        panic!("the owner finds {number}");
    };
    assert!(
        page["asked"]
            .as_str()
            .unwrap()
            .contains(", yesterday; recorded on the day it is approved"),
        "{page}"
    );
    let done = approve(&s, "owner", &number, "yes").await;
    assert!(
        day_said(&done)[0].contains("recorded on the day it is approved"),
        "{done:?}"
    );
}

/// What is there is asked on the day of the approval: only the date is kept.
#[tokio::test]
async fn the_stock_is_asked_when_it_is_approved() {
    let s = shop("1.1").await;
    let mut many = cheap();
    many["lines"][0]["quantity"] = json!("15");
    many["lines"][0]["discount"] = json!("300.00");
    many["payments"][0]["amount"] = json!("585.00");
    let (_, number) = held(&s.g, "sam", "sale.record", many, "many").await;
    asked_days_ago(&s, &number, 1).await;
    let mut rest = sold("59.00");
    rest["lines"][0]["quantity"] = json!("10");
    rest["payments"][0]["amount"] = json!("590.00");
    ok(&s.g, "owner", "sale.record", rest, "rest").await;
    let done = approve(&s, "mei", &number, "yes").await;
    assert_eq!(
        done.error_body().unwrap().code,
        ErrorCode::Refused,
        "{done:?}"
    );
    assert_eq!(documents(&s, "sale").await, 1);
}

async fn ok_read(s: &Shop, read: &str, inputs: Value) -> Value {
    let reply =
        s.g.read_as(&who("owner"), read, inputs.as_object().unwrap())
            .await;
    reply
        .result_value()
        .unwrap_or_else(|| panic!("{read}: {reply:?}"))
        .clone()
}
