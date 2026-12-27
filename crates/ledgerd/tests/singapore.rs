//! The Singapore pack (milestone M8, task 7a, first part; design `m8-shop-track.md`, section 26): its rates by date, its codes,
//! the accounts of a shop and its settings, with the figures of the tax authority's own pages where they give some. Cases
//! SGP-003, SGP-005, SGP-010, MOD-002. Written before the pack.
#![cfg(all(feature = "mod-sales", feature = "mod-stock"))]

mod support;

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install, remove, upgrade};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;

const SG: &str = "country/sg-1.0.toml";
const STOCK: &str = "domain/stock-1.2.toml";
const SALES: &str = "domain/sales-1.3.toml";
const NOT_REVIEWED: &str = "Not reviewed by a qualified accountant. Check it before you file.";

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

/// Invoiced at prices without tax, as the tax authority writes its examples.
fn invoiced(lines: Vec<Value>) -> Value {
    json!({"party": "P-AMY", "location": "LOC-BUGIS", "prices_include_tax": false, "lines": lines})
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

fn total(result: &Value) -> i64 {
    result["total_minor"]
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

async fn rounded(s: &Shop, how: &str, from: &str) {
    ok(
        &s.g,
        "setting.set",
        json!({"code": "tax.rounding", "value": how, "valid_from": from}),
        &format!("round-{how}-{from}"),
    )
    .await;
}

/// The pack and the shop's two, and it trades: a sale with tax and one without, an invoice, goods received; no account made.
#[tokio::test]
async fn the_pack_installs_beside_stock_and_sales() {
    let s = shop().await;
    let taxed = ok(
        &s.g,
        "sale.record",
        sold(vec![line("109.00", "SR")], "109.00", None),
        "s1",
    )
    .await;
    assert_eq!((tax(&taxed), total(&taxed)), (900, 10900));
    let plain = ok(
        &s.g,
        "sale.record",
        sold(vec![line("109.00", "NR")], "109.00", None),
        "s2",
    )
    .await;
    assert_eq!((tax(&plain), total(&plain)), (0, 10900));
    let owed = ok(
        &s.g,
        "invoice.issue",
        invoiced(vec![line("100.00", "SR")]),
        "i1",
    )
    .await;
    assert_eq!((tax(&owed), total(&owed)), (900, 10900));
    for code in ["ZR", "ES", "OS"] {
        let sale = ok(
            &s.g,
            "sale.record",
            sold(vec![line("50.00", code)], "50.00", None),
            code,
        )
        .await;
        assert_eq!(tax(&sale), 0, "{code}");
    }
    // a code of purchases is none of a sale's
    let bought = sold(vec![line("50.00", "TX")], "50.00", None);
    refused(&s.g, "sale.record", bought, "tx", "sale.tax-code-side").await;
}

/// The guided set-up made some of these accounts first: they are used as they are, and stay when the pack goes.
#[tokio::test]
async fn sg_after_the_set_up() {
    let s = business().await;
    for (code, kind) in [
        ("CASH", "money"),
        ("SALES", "money"),
        ("BND-CUSTOMERS", "boundary"),
        ("BND-SUPPLIERS", "boundary"),
    ] {
        let mut account = json!({"code": code, "name": format!("Our {code}"), "kind": kind});
        if kind == "money" {
            account["currency"] = json!("SGD");
        }
        ok(&s.g, "account.add", account, code).await;
    }
    let kept = installed(&s, SG).await;
    for code in ["CASH", "SALES", "BND-CUSTOMERS", "BND-SUPPLIERS"] {
        assert!(
            kept.iter()
                .any(|line| line.starts_with(&format!("account {code}:"))),
            "{code}: {kept:?}"
        );
    }
    let outcome = remove(&s.installer, "sg", None).await;
    assert!(matches!(outcome, Outcome::Removed { .. }), "{outcome:?}");
    let names: Vec<String> = sqlx::query_scalar(
        "select a.name from kernel.account a where a.code in ('CASH', 'SALES') and a.name like 'Our %' order by a.code",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(names, ["Our CASH", "Our SALES"]);
}

/// MOD-002: a business that keeps books and no shop takes the pack too.
#[tokio::test]
async fn it_installs_alone() {
    let s = business().await;
    installed(&s, SG).await;
}

/// A pack for tests can't be handed over: the country's own pack is refused beside it, whole, and the refusal says the way.
#[tokio::test]
async fn sg_beside_the_reference_pack() {
    let s = business().await;
    for path in [
        "reference/ref-stock-country-1.0.toml",
        "reference/ref-sales-country-1.0.toml",
        STOCK,
        SALES,
    ] {
        installed(&s, path).await;
    }
    for dry_run in [true, false] {
        let outcome = install(&s.installer, &manifest(SG), dry_run, None).await;
        let Outcome::Refused(lines) = outcome else {
            panic!("{outcome:?}");
        };
        let last = lines.last().unwrap();
        assert!(
            last.contains("ref-") && last.contains("new business"),
            "{lines:?}"
        );
    }
    let packs = s.g.read("pack.list", &serde_json::Map::new()).await;
    assert!(
        !packs.result_value().unwrap().to_string().contains("\"sg\""),
        "nothing was made: {packs:?}"
    );
}

/// Whoever installs a pack for tests is told so before it makes anything; the country's own pack says nothing of it.
#[tokio::test]
async fn a_pack_for_tests_says_so() {
    let s = business().await;
    for (path, tests) in [("reference/ref-stock-country-1.0.toml", true), (SG, false)] {
        let ran = std::process::Command::new(env!("CARGO_BIN_EXE_ledgerd"))
            .args(["pack", "install", "--dry-run"])
            .arg(format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR")))
            .env_clear()
            .envs(s.db.env(Role::Owner))
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stderr).to_string();
        assert!(ran.status.success(), "{path}: {said}");
        assert_eq!(said.contains("a pack for tests"), tests, "{path}: {said}");
    }
}

/// Every pack of the tests' folder says that it is one, and no other does.
#[test]
fn the_packs_for_tests_are_marked() {
    let packs = format!("{}/../../packs", env!("CARGO_MANIFEST_DIR"));
    let mut seen = 0;
    for folder in ["reference", "country", "domain", "trade"] {
        for file in std::fs::read_dir(format!("{packs}/{folder}")).unwrap() {
            let name = file.unwrap().file_name().into_string().unwrap();
            if name.ends_with(".toml") {
                let header = manifest(&format!("{folder}/{name}")).header;
                assert_eq!(header.for_tests, folder == "reference", "{name}");
                seen += 1;
            }
        }
    }
    assert!(seen > 20, "{seen}");
}

/// Set to what it is already, a setting isn't changed, whatever was sold: without a day, on a day gone by, and twice. Another value,
/// or the same one with a change still to come, is a change.
#[tokio::test]
async fn what_holds_already_is_no_change() {
    let s = shop().await;
    ok(
        &s.g,
        "sale.record",
        sold(vec![line("109.00", "SR")], "109.00", None),
        "sold",
    )
    .await;
    let (yesterday, tomorrow) = (day(&s, -1).await, day(&s, 1).await);
    let set = |value: &str, from: Option<&str>| {
        let mut inputs = json!({"code": "tax.rounding", "value": value});
        if let Some(from) = from {
            inputs["valid_from"] = json!(from);
        }
        inputs
    };
    let values = || async {
        sqlx::query_scalar::<_, i64>(
            "select count(*) from control.setting_value where code = 'tax.rounding'",
        )
        .fetch_one(&s.db.owner)
        .await
        .unwrap()
    };
    for (from, key) in [
        (None, "a"),
        (Some(yesterday.as_str()), "b"),
        (Some(yesterday.as_str()), "c"),
    ] {
        let said = ok(&s.g, "setting.set", set("document", from), key).await;
        assert_eq!(said["changed"], false, "{said}");
    }
    assert_eq!(values().await, 0, "nothing was written");
    refused(
        &s.g,
        "setting.set",
        set("line", Some(&yesterday)),
        "d",
        "setting.used",
    )
    .await;
    ok(&s.g, "setting.set", set("line", Some(&tomorrow)), "e").await;
    let again = ok(&s.g, "setting.set", set("line", Some(&tomorrow)), "f").await;
    assert_eq!(again["changed"], false, "{again}");
    assert_eq!(values().await, 1, "set once");
    // it is per document today, and won't be tomorrow: to say per document from today on is a change
    refused(
        &s.g,
        "setting.set",
        set("document", Some(&yesterday)),
        "g",
        "setting.used",
    )
    .await;
}

/// SGP-005: the rate of the day it was sold, on both sides of both new years. 109.00 with its tax in it.
#[tokio::test]
async fn sgp_005_the_rate_at_new_year() {
    let s = shop().await;
    for (day, expected) in [
        ("2022-12-31", 713),
        ("2023-01-01", 807),
        ("2023-12-31", 807),
        ("2024-01-01", 900),
    ] {
        let sale = ok(
            &s.g,
            "sale.record",
            sold(vec![line("109.00", "SR")], "109.00", Some(day)),
            day,
        )
        .await;
        assert_eq!(tax(&sale), expected, "{day}");
    }
}

/// Three pens at 1.28 before tax, the tax authority's own example ("Invoicing customers"), each on a line of its own: rounded by
/// the line 0.36 and 4.20, on the subtotal 0.35 and 4.19.
#[tokio::test]
async fn the_pens_of_iras() {
    for (how, gst, payable) in [("line", 36, 420), ("document", 35, 419)] {
        let s = shop().await;
        rounded(&s, how, "2022-06-01").await;
        let pens = ok(
            &s.g,
            "invoice.issue",
            invoiced(vec![line("1.28", "SR"); 3]),
            "pens",
        )
        .await;
        assert_eq!((tax(&pens), total(&pens)), (gst, payable), "{how}");
    }
}

/// What the pack does when nobody chose: the subtotal method, as the page works it out, however the pens stand on the paper.
#[tokio::test]
async fn unless_told_otherwise_the_subtotal_is_rounded() {
    let s = shop().await;
    let mut three = line("1.28", "SR");
    three["quantity"] = json!("3");
    for (key, lines) in [("one", vec![three]), ("three", vec![line("1.28", "SR"); 3])] {
        let pens = ok(&s.g, "invoice.issue", invoiced(lines), key).await;
        assert_eq!((tax(&pens), total(&pens)), (35, 419), "{key}");
    }
}

/// `line` rounds each line's sum, not each pen: three pens on one line are 0.35, where the authority's item-by-item method
/// has 0.36.
#[tokio::test]
async fn by_the_line_three_pens_on_one_line_are_rounded_once() {
    let s = shop().await;
    rounded(&s, "line", "2022-06-01").await;
    let mut three = line("1.28", "SR");
    three["quantity"] = json!("3");
    let pens = ok(&s.g, "invoice.issue", invoiced(vec![three]), "pens").await;
    assert_eq!((tax(&pens), total(&pens)), (35, 419));
}

/// SGP-003: three lines at 4.19 with tax: 1.05 by the line, 1.04 on the document; given back one after another, each gives
/// back all of its own document's and no more.
#[tokio::test]
async fn sgp_003_three_lines_of_4_19() {
    for (how, gst) in [("line", 105), ("document", 104)] {
        let s = shop().await;
        rounded(&s, how, "2022-06-01").await;
        let sale = ok(
            &s.g,
            "sale.record",
            sold(vec![line("4.19", "SR"); 3], "12.57", None),
            "s",
        )
        .await;
        assert_eq!(tax(&sale), gst, "{how}");
        let mut given = 0;
        for n in 1..=3 {
            let mut one = back(&sale["document"], "1", "4.19");
            one["lines"][0]["line"] = json!(n);
            given += tax(&ok(&s.g, "refund.record", one, &format!("r{n}")).await);
        }
        assert_eq!(given, gst, "{how}: given back");
    }
}

/// Half a cent goes up, as the page rounds 1.145 to 1.15: 0.50 before tax is 0.045 of tax, 12.50 is 1.125. The page's own two
/// figures can't be a case: 18 times a price is 109 times an odd number for no price in whole cents, so a price with tax in it
/// never comes to exactly half a cent.
#[tokio::test]
async fn the_half_cent_goes_up() {
    let s = shop().await;
    for (price, gst, payable, back_minor) in
        [("0.50", 5, 55, "0.55"), ("12.50", 113, 1363, "13.63")]
    {
        let invoice = ok(
            &s.g,
            "invoice.issue",
            invoiced(vec![line(price, "SR")]),
            price,
        )
        .await;
        assert_eq!((tax(&invoice), total(&invoice)), (gst, payable), "{price}");
        let paid = json!({"invoice": invoice["document"], "method": "cash", "amount": back_minor});
        ok(&s.g, "payment.record", paid, &format!("p-{price}")).await;
        let given = ok(
            &s.g,
            "refund.record",
            back(&invoice["document"], "1", back_minor),
            &format!("r-{price}"),
        )
        .await;
        assert_eq!(
            (tax(&given), total(&given)),
            (gst, payable),
            "{price}, given back"
        );
    }
}

/// "Guide For Retailers": tax is on what was agreed. 80.00 bargained is 6.61; 60.00 less 10.00 of the shop's own discount is 4.13.
#[tokio::test]
async fn tax_is_on_the_price_agreed() {
    let s = shop().await;
    let agreed = ok(
        &s.g,
        "sale.record",
        sold(vec![line("80.00", "SR")], "80.00", None),
        "b",
    )
    .await;
    assert_eq!(tax(&agreed), 661);
    let mut less = line("60.00", "SR");
    less["discount"] = json!("10.00");
    let sale = ok(&s.g, "sale.record", sold(vec![less], "50.00", None), "d").await;
    assert_eq!(tax(&sale), 413);
}

/// Sold on the last day of 8 %, back on the second day of 9 %: 8.07 goes back, not 9.00. In an exchange the old pair gives back
/// 8.07 and the new one takes 9.00.
#[tokio::test]
async fn back_at_the_rate_it_was_sold_at() {
    let s = shop().await;
    for (key, exchanged) in [("a", false), ("b", true)] {
        let sale = ok(
            &s.g,
            "sale.record",
            sold(vec![line("109.00", "SR")], "109.00", Some("2023-12-31")),
            key,
        )
        .await;
        assert_eq!(tax(&sale), 807);
        if !exchanged {
            let mut given = back(&sale["document"], "1", "109.00");
            given["effective_at"] = json!("2024-01-02T10:00:00+08:00");
            assert_eq!(tax(&ok(&s.g, "refund.record", given, "back").await), 807);
            continue;
        }
        let swap = json!({"of": sale["document"], "returns": [{"sku": "SHOE-38", "quantity": "1"}], "lines": [line("109.00", "SR")],
                          "payments": [{"method": "cash", "amount": "0.00"}], "effective_at": "2024-01-02T10:00:00+08:00"});
        ok(&s.g, "exchange.record", swap, "swap").await;
        let taxes: Vec<i64> = sqlx::query_scalar(
            "select d.tax_minor from kernel.document d join kernel.event e on e.id = d.created_event_id \
              where e.idempotency_key = 'swap' order by d.doc_type",
        )
        .fetch_all(&s.db.owner)
        .await
        .unwrap();
        // the refund, then the sale
        assert_eq!(taxes, [807, 900]);
    }
}

/// A sale of the last day of 8 % that waits for a manager, who says yes long after: that day's rate, on that day.
#[tokio::test]
async fn asked_before_the_rate_changed() {
    let s = shop().await;
    ok(
        &s.g,
        "actor.add",
        json!({"code": "sam", "kind": "person"}),
        "sam",
    )
    .await;
    ok(
        &s.g,
        "role.grant",
        json!({"actor": "sam", "role": "staff", "units": ["ROOT"]}),
        "g",
    )
    .await;
    let late = sold(vec![line("109.00", "SR")], "109.00", Some("2023-12-31"));
    let reply = run(&s.g, "sam", "sale.record", late, "late").await;
    let e = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(e.code, ErrorCode::NeedsApproval, "{e:?}");
    ok(
        &s.g,
        "approval.approve",
        json!({"request": e.facts["request"]}),
        "yes",
    )
    .await;
    let (gst, on): (i64, String) = sqlx::query_as(
        "select d.tax_minor, (d.effective_at at time zone 'Asia/Singapore')::date::text from kernel.document d \
          where d.doc_type = 'sale'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!((gst, on.as_str()), (807, "2023-12-31"));
}

/// The way of rounding begins on a day, a past one too, until a paper with tax stands on it or after it: that one keeps the
/// figures it has. An offer is no such paper. A refund of an older sale gives back what that sale took.
#[tokio::test]
async fn a_change_of_rounding_from_a_date() {
    let s = shop().await;
    let quote = json!({"valid_until": day(&s, 30).await, "lines": [line("4.19", "SR")]});
    ok(&s.g, "quote.create", quote, "q").await;
    let changed =
        |how: &str, from: &str| json!({"code": "tax.rounding", "value": how, "valid_from": from});
    // nothing sold yet: any day
    ok(
        &s.g,
        "setting.set",
        changed("document", "2022-07-01"),
        "past",
    )
    .await;
    ok(&s.g, "setting.set", changed("line", "2022-08-01"), "past-2").await;
    let sale = ok(
        &s.g,
        "sale.record",
        sold(vec![line("4.19", "SR"); 3], "12.57", None),
        "s",
    )
    .await;
    assert_eq!(tax(&sale), 105);
    let (yesterday, today, tomorrow) = (day(&s, -1).await, day(&s, 0).await, day(&s, 1).await);
    for from in [&yesterday, &today] {
        let words = refused(
            &s.g,
            "setting.set",
            changed("document", from),
            from,
            "setting.used",
        )
        .await;
        let number = sale["document"].as_str().unwrap();
        assert!(
            words.contains(number) && words.contains(today.as_str()),
            "{words}"
        );
    }
    // taking a value back is a change as well
    let unset = json!({"code": "tax.rounding", "valid_from": today});
    refused(&s.g, "setting.unset", unset, "unset", "setting.used").await;
    ok(&s.g, "setting.set", changed("document", &tomorrow), "later").await;
    let mut all = back(&sale["document"], "1", "12.57");
    all["lines"] = (1..=3)
        .map(|n| json!({"sku": "SHOE-38", "quantity": "1", "line": n}))
        .collect();
    assert_eq!(tax(&ok(&s.g, "refund.record", all, "r").await), 105);
}

/// A sale that was undone has its lines in the books still: the day is taken all the same.
#[tokio::test]
async fn a_sale_undone_was_a_sale() {
    let s = shop().await;
    ok(
        &s.g,
        "sale.record",
        sold(vec![line("4.19", "SR")], "4.19", None),
        "s",
    )
    .await;
    ok(&s.g, "event.reverse", json!({"event": "s"}), "undone").await;
    let changed = json!({"code": "tax.rounding", "value": "line", "valid_from": day(&s, 0).await});
    refused(&s.g, "setting.set", changed, "still", "setting.used").await;
}

/// SGP-010: a new rate is a new row in a new version of the pack. It holds from its day; what was sold keeps its tax. The row
/// is this test's own: no such rate is known.
#[tokio::test]
async fn sgp_010_an_upgrade_with_a_new_rate() {
    let s = shop().await;
    let (yesterday, today) = (day(&s, -1).await, day(&s, 0).await);
    let before = ok(
        &s.g,
        "sale.record",
        sold(vec![line("110.00", "SR")], "110.00", None),
        "before",
    )
    .await;
    assert_eq!(tax(&before), 908);
    let next = pack_text(SG)
        .replace("version = \"1.0\"", "version = \"1.1\"")
        .replace(
            "values = { rate = \"9\" }\nvalid_from = \"2024-01-01\"\n",
            &format!(
                "values = {{ rate = \"9\" }}\nvalid_from = \"2024-01-01\"\n\n\
                 [[rate_rows]]\ntable = \"gst\"\nkeys = {{ band = \"standard\" }}\nvalues = {{ rate = \"10\" }}\nvalid_from = \"{today}\"\n"
            ),
        );
    let outcome = upgrade(&s.installer, &Manifest::parse(&next).unwrap(), false, None).await;
    assert!(matches!(outcome, Outcome::Upgraded { .. }), "{outcome:?}");
    let after = ok(
        &s.g,
        "sale.record",
        sold(vec![line("110.00", "SR")], "110.00", None),
        "after",
    )
    .await;
    assert_eq!(tax(&after), 1000);
    let late = sold(vec![line("110.00", "SR")], "110.00", Some(&yesterday));
    assert_eq!(tax(&ok(&s.g, "sale.record", late, "late").await), 908);
    let given = ok(
        &s.g,
        "refund.record",
        back(&before["document"], "1", "110.00"),
        "r",
    )
    .await;
    assert_eq!(tax(&given), 908);
}

async fn review(s: &Shop, code: &str) -> Value {
    let read = s.g.read("pack.list", &serde_json::Map::new()).await;
    read.result_value().unwrap()["packs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|pack| pack["code"] == code)
        .unwrap()["review"]
        .clone()
}

/// Decision 0021: a country's pack says that nobody reviewed it until its own file says who did. A later version that nobody
/// reviewed says it again.
#[tokio::test]
async fn the_pack_says_it_is_not_reviewed() {
    let s = business().await;
    for path in [SG, STOCK] {
        installed(&s, path).await;
    }
    assert_eq!(review(&s, "sg").await, json!(NOT_REVIEWED));
    assert_eq!(review(&s, "stock").await, Value::Null);
    let version = |version: &str, review: &str| {
        let text = pack_text(SG).replace("version = \"1.0\"", &format!("version = \"{version}\""));
        Manifest::parse(&format!("{text}\n{review}"))
    };
    let signed = "[review]\nby = \"A. Reviewer, chartered accountant\"\non = \"2026-01-31\"\nscope = \"rates and codes\"\n";
    let to = async |manifest: Manifest| upgrade(&s.installer, &manifest, false, None).await;
    // a day still to come is no review
    let early = signed.replace("2026-01-31", &day(&s, 1).await);
    let outcome = to(version("1.1", &early).unwrap()).await;
    assert!(matches!(outcome, Outcome::Refused(_)), "{outcome:?}");
    let outcome = to(version("1.1", signed).unwrap()).await;
    assert!(matches!(outcome, Outcome::Upgraded { .. }), "{outcome:?}");
    assert_eq!(
        review(&s, "sg").await,
        json!({"by": "A. Reviewer, chartered accountant", "on": "2026-01-31", "scope": "rates and codes"})
    );
    let outcome = to(version("1.2", "").unwrap()).await;
    assert!(matches!(outcome, Outcome::Upgraded { .. }), "{outcome:?}");
    assert_eq!(review(&s, "sg").await, json!(NOT_REVIEWED));
    // half a review is a fault of the file, each key named
    for (gone, key) in [
        ("by = \"A. Reviewer, chartered accountant\"\n", "by"),
        ("scope = \"rates and codes\"\n", "scope"),
    ] {
        let faults = version("1.3", &signed.replace(gone, "")).unwrap_err();
        assert!(
            faults
                .iter()
                .any(|fault| fault.to_string().contains(&format!("{key}:"))),
            "{faults:?}"
        );
    }
    assert!(version("1.3", &signed.replace("2026-01-31", "last week")).is_err());
}

/// A review is a person's name to give, not ours to write.
#[test]
fn our_country_packs_are_not_signed() {
    let folder = format!("{}/../../packs/country", env!("CARGO_MANIFEST_DIR"));
    for file in std::fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        let manifest = Manifest::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(manifest.review.is_none(), "{}", path.display());
    }
}

/// Every rate, tax code and setting of tax stands under the tax authority's own words: the page, the day it was last changed
/// and the day it was read. Rows of one table, and codes of one kind, share the comment above the first.
#[test]
fn every_source_is_named() {
    let text = pack_text(SG);
    let (mut source, mut seen) = (false, 0);
    let mut block = String::new();
    for line in text.lines().chain([""]) {
        if line.starts_with("# ----") {
            source = false;
        }
        if !line.is_empty() {
            block.push_str(line);
            block.push('\n');
            continue;
        }
        let here = std::mem::take(&mut block);
        source |=
            here.contains("# IRAS, \"") && here.contains("last updated ") && here.contains("read ");
        let of_tax = ["[[rate_rows]]", "[[tax_codes]]", "code = \"tax."]
            .iter()
            .any(|what| here.contains(what));
        if of_tax {
            seen += 1;
            assert!(source, "no source above:\n{here}");
        }
    }
    assert!(seen >= 14, "{seen}");
}

/// Until its tax invoice comes with a later pack, a sale prints the plain receipt, and never says it is a tax invoice.
#[tokio::test]
async fn the_plain_receipt_stays_plain() {
    let s = shop().await;
    let sale = ok(
        &s.g,
        "sale.record",
        sold(vec![line("109.00", "SR")], "109.00", None),
        "s",
    )
    .await;
    let inputs = json!({"number": sale["document"], "format": "text"});
    let owner = Principal {
        actor: "owner".into(),
        kind: "person".into(),
        on_behalf_of: None,
    };
    let paper =
        ledger_services::read_as(&s.g, &owner, "document.render", inputs.as_object().unwrap())
            .await;
    let text = paper
        .result_value()
        .and_then(|paper| paper["text"].as_str())
        .unwrap_or_else(|| panic!("{paper:?}"))
        .to_string();
    assert!(text.contains("109.00"), "{text}");
    assert!(!text.to_lowercase().contains("tax invoice"), "{text}");
}
