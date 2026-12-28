//! Registered for GST, or not (M8, task 7a, second part): what a line without a tax code is, which codes a day takes, and from
//! which day a registration can stand. The shop is the country pack's, with no account made by hand.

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

const SG: &str = "country/sg-1.1.toml";
const STOCK: &str = "domain/stock-1.2.toml";
const SALES: &str = "domain/sales-1.3.toml";

fn pack_text(path: &str) -> String {
    std::fs::read_to_string(format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR")))
        .unwrap_or_else(|problem| panic!("{path}: {problem}"))
}

fn manifest(path: &str) -> Manifest {
    Manifest::parse(&pack_text(path)).unwrap()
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

async fn run(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Reply {
    let who = Principal {
        actor: actor.into(),
        kind: "person".into(),
        on_behalf_of: None,
    };
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap(),
        reason: None,
        source: None,
        state_token: None,
    };
    g.run_as(&who, command, &request, Some(key), false).await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, "owner", command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// Refused by this rule; its words.
async fn refused(g: &Gate, command: &str, inputs: Value, key: &str, rule: &str) -> String {
    let reply = run(g, "owner", command, inputs, key).await;
    let e = reply
        .error_body()
        .unwrap_or_else(|| panic!("{key}: {reply:?}"));
    assert_eq!(e.code, ErrorCode::Refused, "{key}: {e:?}");
    assert_eq!(e.rule.as_ref().unwrap().id, rule, "{key}");
    e.message.clone()
}

struct Shop {
    db: TestDb,
    g: Gate,
    installer: Gate,
}

async fn business() -> Shop {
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
    Shop { db, g, installer }
}

/// Installed; what was there already and is kept.
async fn installed(s: &Shop, path: &str) -> Vec<String> {
    match install(&s.installer, &manifest(path), false, None).await {
        Outcome::Installed { kept, .. } => kept,
        other => panic!("{path}: {other:?}"),
    }
}

/// A shop on the Singapore pack and nothing else of a country's: what the first day's page sets, no account made by hand, and a
/// hundred shoes at 20.00 in it.
async fn shop() -> Shop {
    let s = business().await;
    for path in [SG, STOCK, SALES] {
        installed(&s, path).await;
    }
    opened(&s).await;
    s
}

async fn opened(s: &Shop) {
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.receivable_account", "RECEIVABLE"),
        ("sales.method.cash", "CASH"),
        ("sales.method.card", "CARD-CLEARING"),
    ] {
        ok(
            &s.g,
            "setting.set",
            json!({"code": code, "value": value, "valid_from": "2022-01-01"}),
            code,
        )
        .await;
    }
    ok(
        &s.g,
        "location.add",
        json!({"code": "LOC-BUGIS", "name": "Bugis", "kind": "shop"}),
        "l",
    )
    .await;
    ok(
        &s.g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-38"}]}),
        "i",
    )
    .await;
    for (code, role) in [("P-SUPPLY", "supplier"), ("P-AMY", "customer")] {
        ok(
            &s.g,
            "party.add",
            json!({"code": code, "kind": "organisation", "name": code, "roles": [role]}),
            code,
        )
        .await;
    }
    let goods = json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY","lines": [{"sku": "SHOE-38", "quantity": "100", "unit_cost": "20.00"}]});
    ok(&s.g, "stock.receive", goods, "goods").await;
}

fn line(price: &str, code: &str) -> Value {
    json!({"sku": "SHOE-38", "quantity": "1", "unit_price": price, "tax_code": code})
}

/// Sold for cash, on a day at ten in the morning when one is given.
fn sold(lines: Vec<Value>, total: &str, day: Option<&str>) -> Value {
    let mut sale = json!({"location": "LOC-BUGIS", "lines": lines, "payments": [{"method": "cash", "amount": total}]});
    if let Some(day) = day {
        sale["effective_at"] = json!(format!("{day}T10:00:00+08:00"));
    }
    sale
}

fn back(of: &Value, quantity: &str, total: &str) -> Value {
    json!({"of": of, "restock": true, "lines": [{"sku": "SHOE-38", "quantity": quantity}],
           "payments": [{"method": "cash", "amount": total}]})
}

fn tax(result: &Value) -> i64 {
    result["tax_minor"]
        .as_i64()
        .unwrap_or_else(|| panic!("{result}"))
}

/// A day of the business's calendar, so many days from today.
async fn day(s: &Shop, from_today: i32) -> String {
    sqlx::query_scalar(
        "select ((clock_timestamp() at time zone 'Asia/Singapore')::date + $1)::text",
    )
    .bind(from_today)
    .fetch_one(&s.db.owner)
    .await
    .unwrap()
}

/// Registered or not from a day, with its number when it is.
async fn registered(s: &Shop, is: bool, from: &str) {
    if is {
        let number =
            json!({"code": "tax.registration_no", "value": "M21234567K", "valid_from": from});
        ok(&s.g, "setting.set", number, &format!("number-{from}")).await;
    }
    ok(
        &s.g,
        "setting.set",
        registration(is, from),
        &format!("registered-{is}-{from}"),
    )
    .await;
}

fn registration(is: bool, from: &str) -> Value {
    json!({"code": "tax.registered", "value": is.to_string(), "valid_from": from})
}

/// A line that names no tax code.
fn bare(price: &str) -> Value {
    json!({"sku": "SHOE-38", "quantity": "1", "unit_price": price})
}

/// The code each line of a paper stands under.
async fn codes(s: &Shop, number: &Value) -> Vec<String> {
    sqlx::query_scalar(
        "select l.tax_code from kernel.document_line l join kernel.document d on d.business_id = l.business_id and d.id = l.document_id \
          where d.number = $1 order by l.line_no",
    )
    .bind(number.as_str().unwrap())
    .fetch_all(&s.db.owner)
    .await
    .unwrap()
}

/// A business that isn't registered names no code: the line has no GST, and the answer says under which code it stands.
#[tokio::test]
async fn a_line_without_a_code_is_not_registered() {
    let s = shop().await;
    registered(&s, false, "2020-01-01").await;
    let sale = ok(
        &s.g,
        "sale.record",
        sold(vec![bare("109.00")], "109.00", None),
        "s",
    )
    .await;
    assert_eq!(tax(&sale), 0);
    assert_eq!(sale["lines"][0]["tax_code"], "NR", "{sale}");
    let bill = json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [bare("109.00")]});
    let bill = ok(&s.g, "invoice.issue", bill, "bill").await;
    assert_eq!(
        (tax(&bill), codes(&s, &bill["document"]).await),
        (0, vec!["NR".to_string()])
    );
    let swap = json!({"of": sale["document"], "returns": [{"sku": "SHOE-38", "quantity": "1"}], "lines": [bare("109.00")],
                      "payments": [{"method": "cash", "amount": "0.00"}]});
    ok(&s.g, "exchange.record", swap, "x").await;
}

/// SGP-007: GST from the first of March, by every way that sells; the refusal names the day it begins. From it on the code of who
/// isn't registered is not taken, nor none at all.
#[tokio::test]
async fn sgp_007_registered_from_1_march() {
    let s = shop().await;
    registered(&s, false, "2020-01-01").await;
    registered(&s, true, "2024-03-01").await;
    let on = |lines: Vec<Value>, day: &str| sold(lines, "109.00", Some(day));
    let words = refused(
        &s.g,
        "sale.record",
        on(vec![line("109.00", "SR")], "2024-02-29"),
        "early",
        "tax.not-registered",
    )
    .await;
    assert!(
        words.contains("2024-03-01") && words.contains("Leave the tax code out"),
        "{words}"
    );
    for (key, line, day) in [
        ("bare", bare("109.00"), "2024-02-29"),
        ("nr-before", line("109.00", "NR"), "2024-02-29"),
        ("zr", line("109.00", "ZR"), "2024-03-01"),
        ("es", line("109.00", "ES"), "2024-03-01"),
    ] {
        assert_eq!(
            tax(&ok(&s.g, "sale.record", on(vec![line], day), key).await),
            0
        );
    }
    let first = ok(
        &s.g,
        "sale.record",
        on(vec![line("109.00", "SR")], "2024-03-01"),
        "first",
    )
    .await;
    assert_eq!(tax(&first), 900);
    refused(
        &s.g,
        "sale.record",
        on(vec![line("109.00", "NR")], "2024-03-01"),
        "nr",
        "tax.registered",
    )
    .await;
    let words = refused(
        &s.g,
        "sale.record",
        on(vec![bare("109.00")], "2024-03-01"),
        "none",
        "sale.tax-code",
    )
    .await;
    assert!(
        words.contains("names no tax code") && words.contains("SR"),
        "{words}"
    );
    assert!(
        !words.contains("NR"),
        "it offers what it refuses next: {words}"
    );
}

/// Zero-rated, exempt and out of scope are what a registered business says of a sale: they stand in boxes of its return. Who isn't
/// registered has one code, and is told to leave the code out.
#[tokio::test]
async fn who_is_not_registered_has_one_code() {
    let s = shop().await;
    registered(&s, false, "2020-01-01").await;
    for code in ["ZR", "ES", "OS", "SR"] {
        let words = refused(
            &s.g,
            "sale.record",
            sold(vec![line("109.00", code)], "109.00", None),
            code,
            "tax.not-registered",
        )
        .await;
        assert!(
            words.contains(code) && words.contains("Leave the tax code out"),
            "{words}"
        );
    }
    let sale = sold(vec![line("109.00", "NR")], "109.00", None);
    assert_eq!(tax(&ok(&s.g, "sale.record", sale, "own").await), 0);
}

/// While nobody has said whether the business is registered, each line names its code and is taxed by it: an upgrade changes
/// nothing for a shop that sells with GST. Who names none is told what to set.
#[tokio::test]
async fn while_nobody_said_it_all_is_as_before() {
    let s = shop().await;
    let sale = ok(
        &s.g,
        "sale.record",
        sold(vec![line("109.00", "SR")], "109.00", None),
        "s",
    )
    .await;
    assert_eq!(tax(&sale), 900);
    let words = refused(
        &s.g,
        "sale.record",
        sold(vec![bare("109.00")], "109.00", None),
        "none",
        "sale.tax-code",
    )
    .await;
    assert!(words.contains("tax.registered"), "{words}");
}

/// A shop registered since 2022 sets the ledger up today and brings last month's orders with their GST.
#[tokio::test]
async fn registered_since_2022() {
    let s = shop().await;
    registered(&s, true, "2022-04-01").await;
    let order = sold(
        vec![line("109.00", "SR")],
        "109.00",
        Some(&day(&s, -30).await),
    );
    assert_eq!(tax(&ok(&s.g, "sale.record", order, "order").await), 900);
}

/// Registered needs a number, in force on the day it begins. What it looks like is not judged; a blank is no value at all.
#[tokio::test]
async fn registration_needs_its_number() {
    let s = shop().await;
    let from = "2024-03-01";
    refused(
        &s.g,
        "setting.set",
        registration(true, from),
        "no",
        "tax.registration-no",
    )
    .await;
    let blank = json!({"code": "tax.registration_no", "value": "  ", "valid_from": from});
    let taken = run(&s.g, "owner", "setting.set", blank, "blank").await;
    assert!(taken.result_value().is_none(), "{taken:?}");
    for (n, (number, since, enough)) in [
        ("M21234567K", "2024-03-02", false),
        ("M2-1234567-K", from, true),
    ]
    .into_iter()
    .enumerate()
    {
        let set = json!({"code": "tax.registration_no", "value": number, "valid_from": since});
        ok(&s.g, "setting.set", set, &format!("n{n}")).await;
        if enough {
            ok(&s.g, "setting.set", registration(true, from), "yes").await;
        } else {
            refused(
                &s.g,
                "setting.set",
                registration(true, from),
                &format!("still-{n}"),
                "tax.registration-no",
            )
            .await;
        }
    }
}

/// Each paper alone keeps the days up to its own as they are, a beginning and an end alike, and the refusal names the first day
/// that is free. An offer, a try and a request that waits keep nothing.
#[tokio::test]
async fn what_counts_as_used() {
    for paper in ["sale", "undone", "invoice", "quote"] {
        let s = shop().await;
        registered(&s, false, "2020-01-01").await;
        let today = day(&s, 0).await;
        let number = json!({"code": "tax.registration_no", "value": "M21234567K", "valid_from": "2020-01-01"});
        ok(&s.g, "setting.set", number, "number").await;
        match paper {
            "sale" | "undone" => {
                ok(
                    &s.g,
                    "sale.record",
                    sold(vec![bare("10.00")], "10.00", None),
                    "p",
                )
                .await;
                if paper == "undone" {
                    ok(&s.g, "event.reverse", json!({"event": "p"}), "u").await;
                }
            }
            "invoice" => {
                let bill =
                    json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [bare("10.00")]});
                ok(&s.g, "invoice.issue", bill, "p").await;
            }
            _ => {
                let quote = json!({"valid_until": day(&s, 30).await, "lines": [bare("10.00")]});
                ok(&s.g, "quote.create", quote, "p").await;
            }
        }
        if paper == "quote" {
            ok(&s.g, "setting.set", registration(true, &today), "free").await;
            continue;
        }
        let words = refused(
            &s.g,
            "setting.set",
            registration(true, &today),
            "used",
            "setting.used",
        )
        .await;
        let tomorrow = day(&s, 1).await;
        assert!(
            words.contains(&format!("from {tomorrow}")),
            "{paper}: {words}"
        );
        ok(&s.g, "setting.set", registration(true, &tomorrow), "next").await;
    }
}

/// Said twice, it is said once: after a sale of today too, and with a day gone by on which it held already.
#[tokio::test]
async fn said_again_it_is_no_change() {
    let s = shop().await;
    registered(&s, false, "2020-01-01").await;
    ok(
        &s.g,
        "sale.record",
        sold(vec![bare("10.00")], "10.00", None),
        "p",
    )
    .await;
    for (n, from) in ["2020-01-01", "2024-06-01"].iter().enumerate() {
        let said = ok(
            &s.g,
            "setting.set",
            registration(false, from),
            &format!("again-{n}"),
        )
        .await;
        assert_eq!(said["changed"], false, "{said}");
        assert_eq!(said["valid_from"], "2020-01-01", "since when: {said}");
    }
    // before it was said there was nothing: that is a change, and the sale stands
    refused(
        &s.g,
        "setting.set",
        registration(false, "2019-12-31"),
        "earlier",
        "setting.used",
    )
    .await;
}

/// The number can't go while the business is registered, on that day or on a later one; once it is out, it can.
#[tokio::test]
async fn a_registered_business_keeps_its_number() {
    let s = shop().await;
    let (today, soon, later) = (day(&s, 0).await, day(&s, 5).await, day(&s, 9).await);
    registered(&s, true, "2024-03-01").await;
    let gone = |from: &str| json!({"code": "tax.registration_no", "valid_from": from});
    for (key, from) in [("now", &today), ("soon", &soon)] {
        let words = refused(
            &s.g,
            "setting.unset",
            gone(from),
            key,
            "tax.registration-no",
        )
        .await;
        assert!(words.contains(from.as_str()), "{words}");
    }
    ok(&s.g, "setting.set", registration(false, &soon), "out").await;
    refused(
        &s.g,
        "setting.unset",
        gone(&today),
        "still",
        "tax.registration-no",
    )
    .await;
    ok(&s.g, "setting.unset", gone(&later), "after").await;
    // registered again for a day that has no number any more
    let words = refused(
        &s.g,
        "setting.set",
        registration(true, &later),
        "again",
        "tax.registration-no",
    )
    .await;
    assert!(words.contains(&later), "{words}");
}

/// A number that ends after the registration begins is none for the days between.
#[tokio::test]
async fn a_number_that_ends_is_none_from_then_on() {
    let s = shop().await;
    let (today, soon) = (day(&s, 0).await, day(&s, 5).await);
    let number = json!({"code": "tax.registration_no", "value": "M21234567K"});
    ok(&s.g, "setting.set", number, "number").await;
    let gone = json!({"code": "tax.registration_no", "valid_from": soon});
    ok(&s.g, "setting.unset", gone, "ends").await;
    let words = refused(
        &s.g,
        "setting.set",
        registration(true, &today),
        "yes",
        "tax.registration-no",
    )
    .await;
    assert!(words.contains(&soon), "{words}");
}

/// The set-up's own words can be run: the day where a setting has one, and what a yes or no is written as.
#[tokio::test]
async fn what_the_set_up_says_next_can_be_run() {
    let s = business().await;
    installed(&s, SG).await;
    let answers = "[setup]\nformat = 1\ncurrency = \"SGD\"\nfirst_day = \"2026-12-14\"\nmoney = [\"CASH\"]\nroles = [\"manager\"]\n\n\
                   [[locations]]\ncode = \"BUGIS\"\nname = \"Bugis shop\"\n";
    let plan =
        s.g.read_as(
            &Principal::built_in("owner"),
            "setup.plan",
            json!({"answers": answers}).as_object().unwrap(),
        )
        .await;
    let next: Vec<String> = plan.result_value().unwrap_or_else(|| panic!("{plan:?}"))["next"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step.as_str().unwrap().to_string())
        .collect();
    let of = |code: &str| {
        next.iter()
            .find(|step| step.contains(&format!("--code {code} ")))
            .unwrap_or_else(|| panic!("{code}: {next:?}"))
            .clone()
    };
    assert!(
        of("tax.registered").ends_with(
            "tql setting set --code tax.registered --value <true or false> --valid-from <day>"
        ),
        "{next:?}"
    );
    assert!(
        of("tax.registration_no")
            .ends_with("tql setting set --code tax.registration_no --value <value>"),
        "it has no day of its own: {next:?}"
    );
}

/// The set-up names the pack of papers while it isn't there, to who is registered and to who hasn't said; and its file is there. Not to
/// who isn't registered, nor once it is installed.
#[tokio::test]
async fn the_set_up_names_the_pack_of_papers() {
    let s = shop().await;
    let answers = "[setup]\nformat = 1\ncurrency = \"SGD\"\nfirst_day = \"2026-12-14\"\nmoney = [\"CASH\"]\nroles = [\"manager\"]\n\n\
                   [[locations]]\ncode = \"BUGIS\"\nname = \"Bugis shop\"\n";
    // the file that the set-up's own words name
    let named = async || -> Option<String> {
        let inputs = json!({"answers": answers});
        let owner = Principal::built_in("owner");
        let plan =
            s.g.read_as(&owner, "setup.plan", inputs.as_object().unwrap())
                .await;
        let next = plan.result_value().unwrap_or_else(|| panic!("{plan:?}"))["next"].to_string();
        let (_, file) = next.split_once("ledgerd pack install packs/country/sg-papers-")?;
        let version: String = (file.chars())
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        Some(format!("country/sg-papers-{version}toml"))
    };
    let file = named().await.expect("nobody said yet");
    let there = pack_text(&file);
    assert!(there.contains("code = \"sg-papers\"\n"), "{file}");
    registered(&s, false, "2020-01-01").await;
    assert_eq!(named().await, None, "not registered");
    registered(&s, true, "2024-03-01").await;
    assert_eq!(named().await, Some(file), "registered");
    installed(&s, "country/sg-papers-1.0.toml").await;
    assert_eq!(named().await, None, "it is there");
}

/// What was sold with no GST comes back with none once the business is registered, and what was sold with it comes back with it
/// after the registration ended. An exchange over the day: the old pair as it was sold, the new one as it is sold now.
#[tokio::test]
async fn sold_before_registered_back_after() {
    let s = shop().await;
    registered(&s, false, "2020-01-01").await;
    registered(&s, true, "2024-03-01").await;
    registered(&s, false, "2024-06-01").await;
    let at = |day: &str| json!(format!("{day}T10:00:00+08:00"));
    for (key, line, sold_on, back_on, given) in [
        ("before", bare("109.00"), "2024-02-29", "2024-03-02", 0),
        (
            "during",
            line("109.00", "SR"),
            "2024-05-31",
            "2024-06-02",
            900,
        ),
    ] {
        let sale = ok(
            &s.g,
            "sale.record",
            sold(vec![line], "109.00", Some(sold_on)),
            key,
        )
        .await;
        let mut back = back(&sale["document"], "1", "109.00");
        back["effective_at"] = at(back_on);
        assert_eq!(
            tax(&ok(&s.g, "refund.record", back, &format!("{key}-back")).await),
            given,
            "{key}"
        );
    }
    let old = ok(
        &s.g,
        "sale.record",
        sold(vec![bare("109.00")], "109.00", Some("2024-02-29")),
        "old",
    )
    .await;
    let swap = json!({"of": old["document"], "returns": [{"sku": "SHOE-38", "quantity": "1"}], "lines": [line("109.00", "SR")],
                      "payments": [{"method": "cash", "amount": "0.00"}], "effective_at": at("2024-03-02")});
    ok(&s.g, "exchange.record", swap, "swap").await;
    let taxes: Vec<i64> = sqlx::query_scalar(
        "select d.tax_minor from kernel.document d join kernel.event e on e.id = d.created_event_id \
          where e.idempotency_key = 'swap' order by d.doc_type",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(taxes, [0, 900]);
}

/// An offer made before the registration doesn't sell without GST after it: it needs a new one.
#[tokio::test]
async fn an_offer_from_before_the_registration() {
    let s = shop().await;
    registered(&s, false, "2020-01-01").await;
    let quote =
        json!({"valid_until": day(&s, 30).await, "party": "P-AMY", "lines": [bare("109.00")]});
    let quote = ok(&s.g, "quote.create", quote, "q").await;
    registered(&s, true, &day(&s, 0).await).await;
    let accept = json!({"quote": quote["document"], "as": "invoice", "location": "LOC-BUGIS"});
    let words = refused(&s.g, "quote.accept", accept, "a", "tax.registered").await;
    assert!(
        words.contains("a quote made before needs a new one"),
        "{words}"
    );
}

/// A platform's fee has GST in it. Who is registered claims it; for who isn't, it is part of the fee.
#[tokio::test]
async fn a_fee_s_gst_is_claimed_by_who_is_registered() {
    for (is, claimed) in [(true, 90), (false, 0)] {
        let s = shop().await;
        registered(&s, is, "2020-01-01").await;
        for (code, value) in [
            ("sales.fee_tax_code", "TX"),
            ("sales.fee_account", "FEES"),
            ("sales.payout_account", "BANK"),
            ("sales.payout_clearing_account", "PLATFORM-CLEARING"),
        ] {
            ok(
                &s.g,
                "setting.set",
                json!({"code": code, "value": value, "valid_from": "2020-01-01"}),
                code,
            )
            .await;
        }
        let paid = json!({"reference": "PO-1", "paid_on": day(&s, 0).await, "net": "89.10",
                          "transactions": [{"kind": "charge", "amount": "100.00", "fee": "10.90"}]});
        ok(&s.g, "payout.record", paid, "p").await;
        let input: i64 = sqlx::query_scalar(
            "select coalesce(sum(l.amount_minor), 0)::bigint from kernel.entry_line l join kernel.account a on a.id = l.account_id \
              where a.code = 'GST-INPUT'",
        )
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
        assert_eq!(input, claimed, "registered {is}");
        // and what the return is made of says the same
        let asked = json!({"measures": ["tax_amount"], "group_by": ["tax_side", "claimable"],
                           "period": day(&s, 0).await[..7]});
        let lines =
            s.g.read_as(
                &Principal::built_in("owner"),
                "report.query",
                asked.as_object().unwrap(),
            )
            .await;
        let rows = lines.result_value().unwrap_or_else(|| panic!("{lines:?}"))["rows"].clone();
        let yes = if is { "yes" } else { "no" };
        assert_eq!(rows.as_array().unwrap().len(), 1, "{rows}");
        assert_eq!(rows[0]["claimable"], yes, "registered {is}: {rows}");
    }
}
