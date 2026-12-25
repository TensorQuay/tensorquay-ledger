//! What a tax return is made of (milestone M8, task 7a, change 4; SGP-001's ground): the subject `tax_line`, one row for each line
//! of a document that names a tax code. Its tax is what the tax accounts moved, for any days; and what is undone is taken away on
//! the day it is undone, never from a return that was handed in. Written before the view.
#![cfg(all(feature = "mod-sales", feature = "mod-stock"))]

mod support;

use ledger_api::{CommandRequest, Reply};
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;

const PACKS: [&str; 4] = [
    "reference/ref-stock-country-1.0.toml",
    "reference/ref-sales-country-1.0.toml",
    "domain/stock-1.2.toml",
    "domain/sales-1.3.toml",
];

fn who(actor: &str) -> Principal {
    Principal {
        actor: actor.into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

async fn run(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Reply {
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: Some("the test".into()),
        source: None,
        state_token: None,
    };
    g.run_as(&who(actor), command, &request, Some(key), false)
        .await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, "owner", command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

struct Shop {
    db: TestDb,
    g: Gate,
}

/// Two shops with forty bags each; a manager at each. Prices hold their GST, 9 % from 2024.
async fn shop() -> Shop {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(["init", "--business", "Bugis Shoes"])
        .args(["--time-zone", "Asia/Singapore"])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(init.status.success());
    let modules = || Arc::new(support::all_modules());
    let installer = Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    for path in PACKS {
        let text =
            std::fs::read_to_string(format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR")))
                .unwrap();
        let outcome = install(&installer, &Manifest::parse(&text).unwrap(), false, None).await;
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
        ("sales.method.card", "PLATFORM-CLEARING"),
        ("sales.receivable_account", "RECEIVABLE"),
        ("tax.rounding", "line"),
        ("sales.payout_clearing_account", "PLATFORM-CLEARING"),
        ("sales.payout_account", "BANK"),
        ("sales.fee_account", "FEES"),
        ("tax.input_account", "GST-INPUT"),
    ] {
        let set = json!({"code": code, "value": value});
        ok(&g, "setting.set", set, &format!("set-{code}")).await;
    }
    let fees = json!({"code": "sales.fee_tax_code", "value": "TX", "valid_from": "2024-01-01"});
    ok(&g, "setting.set", fees, "set-fees").await;
    let bag = json!({"code": "BAG", "name": "Bag", "kind": "good", "variants": [{"sku": "BAG-1"}]});
    ok(&g, "item.add", bag, "item").await;
    for (code, role) in [("P-SUPPLY", "supplier"), ("P-LIM", "customer")] {
        let party = json!({"code": code, "kind": "organisation", "name": code, "roles": [role]});
        ok(&g, "party.add", party, code).await;
    }
    for (shop, manager) in [("BUGIS", "mia"), ("TAMP", "tom")] {
        let unit = json!({"code": format!("SHOP-{shop}"), "name": shop, "under": "ROOT"});
        ok(&g, "unit.add", unit, &format!("u-{shop}")).await;
        let place = json!({"code": format!("LOC-{shop}"), "name": shop, "kind": "shop",
                           "unit": format!("SHOP-{shop}")});
        ok(&g, "location.add", place, &format!("l-{shop}")).await;
        let goods = json!({"location": format!("LOC-{shop}"), "supplier": "P-SUPPLY",
                           "lines": [{"sku": "BAG-1", "quantity": "40", "unit_cost": "20.00"}]});
        ok(&g, "stock.receive", goods, &format!("r-{shop}")).await;
        let person = json!({"code": manager, "kind": "person"});
        ok(&g, "actor.add", person, manager).await;
        let grant = json!({"actor": manager, "role": "manager", "units": [format!("SHOP-{shop}")]});
        ok(&g, "role.grant", grant, &format!("g-{manager}")).await;
    }
    Shop { db, g }
}

/// Noon of a day in the shop.
fn at(day: &str) -> String {
    format!("{day}T12:00:00+08:00")
}

/// Bags sold at a shop on a day: each line its price and its tax code. Paid by card, or as an invoice to Lim.
async fn sells(
    s: &Shop,
    command: &str,
    shop: &str,
    day: &str,
    lines: &[(&str, &str)],
    key: &str,
) -> String {
    let lines: Vec<Value> = lines
        .iter()
        .map(|(price, code)| {
            json!({"sku": "BAG-1", "quantity": "1", "unit_price": price, "tax_code": code})
        })
        .collect();
    let total: i64 = lines
        .iter()
        .map(|line| minor(line["unit_price"].as_str().unwrap()))
        .sum();
    let mut inputs = json!({"location": format!("LOC-{shop}"), "lines": lines});
    if command == "sale.record" {
        inputs["effective_at"] = json!(at(day));
        inputs["payments"] = json!([{"method": "card", "amount": words(total)}]);
    } else {
        inputs["party"] = json!("P-LIM");
    }
    let made = ok(&s.g, command, inputs, key).await;
    if command != "sale.record" {
        dated(s, key, day).await;
    }
    made["document"].as_str().unwrap().to_string()
}

/// What a command booked, put on a day by hand: an invoice, its void, a payment and an undone refund are always of the moment, and a
/// test can't wait for next month.
async fn dated(s: &Shop, key: &str, day: &str) {
    let sql = format!(
        "alter table kernel.entry disable trigger user; \
         update kernel.entry e set effective_at = '{}' from kernel.event v \
           where v.business_id = e.business_id and v.id = e.event_id and v.idempotency_key = '{key}'; \
         alter table kernel.entry enable trigger user",
        at(day)
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&s.db.owner)
        .await
        .unwrap();
}

fn minor(amount: &str) -> i64 {
    amount.replace('.', "").parse().unwrap()
}

fn words(amount: i64) -> String {
    format!("{}.{:02}", amount / 100, amount % 100)
}

/// The rows of a report on tax lines, as somebody reads it.
async fn asked(
    s: &Shop,
    actor: &str,
    measures: &[&str],
    by: &[&str],
    period: Option<&str>,
) -> Vec<Value> {
    let mut inputs = json!({"measures": measures, "group_by": by});
    if let Some(period) = period {
        inputs["period"] = json!(period);
    }
    let inputs = inputs.as_object().unwrap().clone();
    let reply = s.g.read_as(&who(actor), "report.query", &inputs).await;
    assert!(reply.is_ok(), "{actor}: {reply:?}");
    reply.result_value().unwrap()["rows"]
        .as_array()
        .unwrap()
        .clone()
}

/// The tax lines of a side in a month, together: the value before tax, and the tax.
async fn boxes(s: &Shop, side: &str, period: &str) -> (i64, i64) {
    asked(
        s,
        "owner",
        &["tax_value", "tax_amount"],
        &["tax_side"],
        Some(period),
    )
    .await
    .iter()
    .find(|row| row["tax_side"] == side)
    .map(|row| {
        (
            row["tax_value"].as_i64().unwrap(),
            row["tax_amount"].as_i64().unwrap(),
        )
    })
    .unwrap_or_default()
}

/// What an account moved in a month, by the journal.
async fn moved(s: &Shop, account: &str, period: &str) -> i64 {
    asked(s, "owner", &["amount_total"], &["account"], Some(period))
        .await
        .iter()
        .find(|row| row["account"] == account)
        .map_or(0, |row| row["amount_total"].as_i64().unwrap())
}

const MONTHS: [&str; 5] = ["2026-01", "2026-02", "2026-03", "2026-04", "2026-05"];

/// For any month the tax of the lines is what the tax accounts moved: asked after every scenario here.
async fn the_lines_are_the_books(s: &Shop) {
    for month in MONTHS {
        let (_, output) = boxes(s, "sale", month).await;
        assert_eq!(
            output,
            -moved(s, "GST-OUTPUT", month).await,
            "{month}: sales"
        );
        // what is claimed: the lines of codes that may be
        let claimed: i64 = asked(
            s,
            "owner",
            &["tax_amount"],
            &["tax_side", "claimable"],
            Some(month),
        )
        .await
        .iter()
        .filter(|row| row["tax_side"] == "purchase" && row["claimable"] == "yes")
        .map(|row| row["tax_amount"].as_i64().unwrap())
        .sum();
        assert_eq!(
            claimed,
            moved(s, "GST-INPUT", month).await,
            "{month}: purchases"
        );
    }
    // every kind of paper with a tax code has its side
    let sides = asked(
        s,
        "owner",
        &["tax_line_count"],
        &["document_type", "tax_side"],
        None,
    )
    .await;
    assert!(
        sides.iter().all(|row| row["tax_side"].is_string()),
        "{sides:?}"
    );
    // and each document has one entry of money: were there two, its lines would count twice
    let twice: i64 = sqlx::query_scalar(
        "select count(*) from (select e.document_id from kernel.entry e where e.kind = 'money' and e.phase = 'posted' \
            and e.reverses_entry_id is null and e.document_id is not null group by e.document_id having count(*) > 1) x",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(twice, 0);
}

#[tokio::test]
async fn each_line_has_its_code_its_value_and_its_tax() {
    let s = shop().await;
    // 109.00 holds 9.00 of GST; the other line has none
    sells(
        &s,
        "sale.record",
        "BUGIS",
        "2026-02-03",
        &[("109.00", "SR"), ("50.00", "ZR")],
        "a",
    )
    .await;
    sells(
        &s,
        "invoice.issue",
        "BUGIS",
        "2026-02-04",
        &[("218.00", "SR")],
        "b",
    )
    .await;
    let measures = ["tax_value", "tax_amount", "tax_gross", "tax_line_count"];
    let rows = asked(&s, "owner", &measures, &["tax_code"], Some("2026-02")).await;
    assert_eq!(
        json!(rows),
        json!([
            {"tax_code": "SR", "currency": "SGD", "tax_value": 30000, "tax_amount": 2700, "tax_gross": 32700, "tax_line_count": 2},
            {"tax_code": "ZR", "currency": "SGD", "tax_value": 5000, "tax_amount": 0, "tax_gross": 5000, "tax_line_count": 1}
        ])
    );
    let by = [
        "document_type",
        "party",
        "item",
        "tax_side",
        "undone",
        "unit",
    ];
    let rows = asked(&s, "owner", &["tax_amount"], &by, Some("2026-02")).await;
    let invoice = rows
        .iter()
        .find(|row| row["document_type"] == "invoice")
        .unwrap();
    assert_eq!(invoice["party"], "P-LIM", "{invoice}");
    assert_eq!(invoice["item"], "BAG-1", "{invoice}");
    assert_eq!(invoice["tax_side"], "sale", "{invoice}");
    assert_eq!(invoice["undone"], "no", "{invoice}");
    assert_eq!(invoice["unit"], "SHOP-BUGIS", "{invoice}");
    the_lines_are_the_books(&s).await;
}

/// March's return is handed in. In April an invoice of March is voided, a sale of March undone and another refunded: March stays as it
/// was, and April has all three, below zero.
#[tokio::test]
async fn a_filed_month_stays() {
    let s = shop().await;
    let one = [("109.00", "SR")];
    let invoice = sells(&s, "invoice.issue", "BUGIS", "2026-03-05", &one, "i").await;
    let undone = sells(&s, "sale.record", "BUGIS", "2026-03-06", &one, "u").await;
    let back = sells(&s, "sale.record", "BUGIS", "2026-03-07", &one, "b").await;
    let by = ["document", "tax_code", "undone"];
    let measures = ["tax_value", "tax_amount"];
    let filed = asked(&s, "owner", &measures, &by, Some("2026-03")).await;
    assert_eq!(boxes(&s, "sale", "2026-03").await, (30000, 2700));
    let april = at("2026-04-10");
    ok(&s.g, "invoice.void", json!({"invoice": invoice}), "void").await;
    dated(&s, "void", "2026-04-10").await;
    ok(
        &s.g,
        "event.reverse",
        json!({"event": undone, "effective_at": april}),
        "undo",
    )
    .await;
    let refund = json!({"of": back, "restock": true, "effective_at": april,
                        "lines": [{"sku": "BAG-1", "quantity": "1"}],
                        "payments": [{"method": "card", "amount": "109.00"}]});
    let refunded = ok(&s.g, "refund.record", refund, "refund").await;
    assert_eq!(
        asked(&s, "owner", &measures, &by, Some("2026-03")).await,
        filed
    );
    assert_eq!(boxes(&s, "sale", "2026-04").await, (-30000, -2700));
    // which papers of an earlier month were undone is told by their own day
    let rows = asked(
        &s,
        "owner",
        &["tax_amount"],
        &["document", "document_day", "undone"],
        Some("2026-04"),
    )
    .await;
    for number in [&invoice, &undone] {
        let row = rows
            .iter()
            .find(|row| row["document"] == number.as_str())
            .unwrap();
        assert_eq!(row["undone"], "yes", "{row}");
        assert!(
            row["document_day"]
                .as_str()
                .unwrap()
                .starts_with("2026-03-0"),
            "{row}"
        );
        assert_eq!(row["tax_amount"], -900, "{row}");
    }
    the_lines_are_the_books(&s).await;
    // the refund undone in May: its row again, above zero
    let again = json!({"refund": refunded["document"]});
    ok(&s.g, "refund.reverse", again, "again").await;
    dated(&s, "again", "2026-05-02").await;
    assert_eq!(boxes(&s, "sale", "2026-04").await, (-30000, -2700));
    assert_eq!(boxes(&s, "sale", "2026-05").await, (10000, 900));
    the_lines_are_the_books(&s).await;
}

/// A part of a line given back takes its part of the tax away, by the line's own figures.
#[tokio::test]
async fn a_part_refund_takes_its_part() {
    let s = shop().await;
    let three = json!({"location": "LOC-BUGIS", "effective_at": at("2026-02-01"),
                       "lines": [{"sku": "BAG-1", "quantity": "3", "unit_price": "10.00", "tax_code": "SR"}],
                       "payments": [{"method": "cash", "amount": "30.00"}]});
    let sale = ok(&s.g, "sale.record", three, "three").await;
    let (value, tax) = boxes(&s, "sale", "2026-02").await;
    assert_eq!((value + tax, tax), (3000, 248));
    for (n, month) in ["2026-03", "2026-04", "2026-05"].iter().enumerate() {
        let back = json!({"of": sale["document"], "restock": true, "effective_at": at(&format!("{month}-09")),
                          "lines": [{"sku": "BAG-1", "quantity": "1"}],
                          "payments": [{"method": "cash", "amount": "10.00"}]});
        ok(&s.g, "refund.record", back, &format!("back-{n}")).await;
    }
    let mut all = (0, 0);
    for month in MONTHS {
        let (value, tax) = boxes(&s, "sale", month).await;
        all = (all.0 + value, all.1 + tax);
    }
    assert_eq!(all, (0, 0), "all given back: nothing is left, to the cent");
    the_lines_are_the_books(&s).await;
}

/// A payout's fee is a purchase with GST that is claimed; a quote and a payment are in no return.
#[tokio::test]
async fn a_fee_is_a_purchase_and_a_quote_is_nothing() {
    let s = shop().await;
    let online = json!({"location": "LOC-BUGIS", "source": "shopee", "outside_ref": "1001", "effective_at": at("2026-02-01"),
                        "lines": [{"sku": "BAG-1", "quantity": "1", "unit_price": "109.00", "tax_code": "SR"}],
                        "payments": [{"method": "card", "amount": "109.00"}]});
    ok(&s.g, "sale.record", online, "online").await;
    let paid = json!({"reference": "PO-1", "paid_on": "2026-02-09", "net": "98.10",
                      "transactions": [{"kind": "charge", "order": "1001", "amount": "109.00", "fee": "10.90"}]});
    ok(&s.g, "payout.record", paid, "payout").await;
    assert_eq!(boxes(&s, "purchase", "2026-02").await, (1000, 90));
    let before = asked(&s, "owner", &["tax_line_count"], &["month"], None).await;
    let quote = json!({"party": "P-LIM", "location": "LOC-BUGIS", "valid_until": "2099-12-31",
                       "lines": [{"sku": "BAG-1", "quantity": "1", "unit_price": "109.00", "tax_code": "SR"}]});
    ok(&s.g, "quote.create", quote, "quote").await;
    let invoice = sells(
        &s,
        "invoice.issue",
        "BUGIS",
        "2026-02-10",
        &[("109.00", "SR")],
        "i",
    )
    .await;
    let pay = json!({"invoice": invoice, "method": "cash", "amount": "109.00"});
    ok(&s.g, "payment.record", pay, "pay").await;
    dated(&s, "pay", "2026-02-11").await;
    let after = asked(&s, "owner", &["tax_line_count"], &["month"], None).await;
    assert_eq!(before[0]["tax_line_count"], 2, "{before:?}");
    assert_eq!(after.len(), 1, "{after:?}");
    assert_eq!(
        after[0]["tax_line_count"], 3,
        "the invoice alone: {after:?}"
    );
    the_lines_are_the_books(&s).await;
}

/// The manager of a shop reads its lines, and no other's.
#[tokio::test]
async fn a_shop_s_lines_are_its_own() {
    let s = shop().await;
    sells(
        &s,
        "sale.record",
        "BUGIS",
        "2026-02-03",
        &[("109.00", "SR")],
        "a",
    )
    .await;
    let other = sells(
        &s,
        "sale.record",
        "TAMP",
        "2026-02-03",
        &[("218.00", "SR")],
        "b",
    )
    .await;
    ok(
        &s.g,
        "event.reverse",
        json!({"event": other, "effective_at": at("2026-02-20")}),
        "c",
    )
    .await;
    for (actor, tax, lines) in [("owner", 900, 3), ("mia", 900, 1), ("tom", 0, 2)] {
        let rows = asked(
            &s,
            actor,
            &["tax_amount", "tax_line_count"],
            &["month"],
            None,
        )
        .await;
        assert_eq!(rows[0]["tax_amount"], tax, "{actor}: {rows:?}");
        assert_eq!(rows[0]["tax_line_count"], lines, "{actor}: {rows:?}");
    }
    the_lines_are_the_books(&s).await;
}

/// A code that papers carry keeps its side and whether its tax is claimed: defined anew, a filed month would move from box to box. Its
/// name may change; and one that no paper carries may change whole.
#[tokio::test]
async fn a_code_on_papers_keeps_its_meaning() {
    let s = shop().await;
    let online = json!({"location": "LOC-BUGIS", "source": "shopee", "outside_ref": "1001", "effective_at": at("2026-02-01"),
                        "lines": [{"sku": "BAG-1", "quantity": "1", "unit_price": "109.00", "tax_code": "SR"}],
                        "payments": [{"method": "card", "amount": "109.00"}]});
    ok(&s.g, "sale.record", online, "online").await;
    let paid = json!({"reference": "PO-1", "paid_on": "2026-02-09", "net": "98.10",
                      "transactions": [{"kind": "charge", "order": "1001", "amount": "109.00", "fee": "10.90"}]});
    ok(&s.g, "payout.record", paid, "payout").await;
    let define = |code: &'static str, applies_to: &'static str, claimable: bool| {
        let given = json!({"code": code, "name": "Another name", "applies_to": applies_to, "claimable": claimable,
                           "rate_table": "gst", "rate_keys": {"band": "standard"}});
        let owner = s.db.owner.clone();
        async move {
            let mut tx = owner.begin().await.unwrap();
            sqlx::query("select set_config('ledger.business_id', (select id::text from foundation.business), true)")
                .execute(&mut *tx)
                .await
                .unwrap();
            let done = sqlx::query("select kernel.define_tax_code($1)")
                .bind(given)
                .execute(&mut *tx)
                .await;
            tx.commit().await.ok();
            done.map(|_| ()).map_err(|problem| problem.to_string())
        }
    };
    let claimed = define("TX", "purchase", false).await.unwrap_err();
    assert!(claimed.contains("TX is on papers"), "{claimed}");
    let side = define("SR", "both", true).await.unwrap_err();
    assert!(side.contains("SR is on papers"), "{side}");
    define("TX", "purchase", true).await.unwrap();
    define("BL", "purchase", true).await.unwrap();
    the_lines_are_the_books(&s).await;
}
