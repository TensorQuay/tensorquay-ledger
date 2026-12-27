//! Purchase history through the gate (milestone M8, task 6b; design `m8-shop-track.md`, section 19.2.6): the stock,
//! sales and customers modules wired, the reference country packs and the stock, sales and customers packs installed.
//! Case CUS-009 at level 2 (with the world, in `sales_service.rs`). Written before the code.
//!
//! The subject `purchase` (the customers pack's, through the core section `subjects`): one row per line of a counted
//! document (a sale, an invoice not voided, a refund, the S- of an exchange as `exchange`; reversed ones left out), its
//! party the survivor of the document's party when read. Measures: `bought_qty` (units taken away), `returned_qty`
//! (units given back), `bought_net` (net of returns, before tax, in minor units), `visits` (sales and invoices, one per
//! document). `customer.get` adds `history` (the last 20 documents, newest first) and `totals` (the four measures).
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;

use ledger_api::{CommandRequest, ErrorBody, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install, remove, upgrade};
use serde_json::{Map, Value, json};
use std::process::Command;
use std::sync::Arc;

const STOCK_COUNTRY: &str = "reference/ref-stock-country-1.0.toml";
const SALES_COUNTRY: &str = "reference/ref-sales-country-1.0.toml";
const STOCK: &str = "domain/stock-1.1.toml";
const SALES: &str = "domain/sales-1.5.toml";
const CUSTOMERS: &str = "domain/customers-1.1.toml";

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
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn error(reply: &Reply) -> ErrorBody {
    reply
        .error_body()
        .cloned()
        .unwrap_or_else(|| panic!("expected an error: {reply:?}"))
}

async fn installed(gate: &Gate, path: &str) {
    let manifest = Manifest::parse(&pack_text(path)).unwrap();
    let outcome = install(gate, &manifest, false, None).await;
    assert!(
        matches!(outcome, Outcome::Installed { .. }),
        "{path}: {outcome:?}"
    );
}

/// The shop: Bugis Shoes, two shops with a location each; SHOE-43, SHOE-44 and BAG-1 (ten each at each location); the
/// party field `shoe_size`; customers P-AMY (size 38), P-BEN (size 42) and P-AMY-2 (a duplicate of P-AMY, size 38);
/// `mia` manager at SHOP-BUGIS, allowed `customer.get` and `report.query` in her unit.
async fn shop() -> Shop {
    shop_packs(true).await
}

async fn shop_packs(with_customers: bool) -> Shop {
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
    let mut packs = vec![STOCK_COUNTRY, SALES_COUNTRY, STOCK, SALES];
    if with_customers {
        packs.push(CUSTOMERS);
    }
    for path in packs {
        installed(&inst, path).await;
    }
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    for (unit, location) in [("SHOP-BUGIS", "LOC-BUGIS"), ("SHOP-ORCHARD", "LOC-ORCHARD")] {
        ok(
            &g,
            "owner",
            "unit.add",
            json!({"code": unit, "name": unit, "under": "ROOT"}),
            &format!("u-{unit}"),
        )
        .await;
        ok(
            &g,
            "owner",
            "location.add",
            json!({"code": location, "name": location, "kind": "shop", "unit": unit}),
            &format!("l-{location}"),
        )
        .await;
    }
    ok(
        &g,
        "owner",
        "field.add",
        json!({"record_type": "party", "name": "shoe_size", "data_type": "text"}),
        "f-size",
    )
    .await;
    ok(
        &g,
        "owner",
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "kind": "good",
               "variants": [{"sku": "SHOE-43"}, {"sku": "SHOE-44"}]}),
        "i-shoe",
    )
    .await;
    ok(
        &g,
        "owner",
        "item.add",
        json!({"code": "BAG", "name": "Bag", "kind": "good", "variants": [{"sku": "BAG-1"}]}),
        "i-bag",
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
    for (code, name, size) in [
        ("P-AMY", "Amy", "38"),
        ("P-BEN", "Ben", "42"),
        ("P-AMY-2", "Amy T", "38"),
    ] {
        ok(
            &g,
            "owner",
            "party.add",
            json!({"code": code, "kind": "person", "name": name, "roles": ["customer"], "shoe_size": size}),
            &format!("p-{code}"),
        )
        .await;
    }
    ok(
        &g,
        "owner",
        "actor.add",
        json!({"code": "mia", "kind": "person"}),
        "a-mia",
    )
    .await;
    ok(
        &g,
        "owner",
        "role.grant",
        json!({"actor": "mia", "role": "manager", "units": ["SHOP-BUGIS"]}),
        "g-mia",
    )
    .await;
    for read in ["read:customer.get", "read:report.query"] {
        if with_customers || read == "read:report.query" {
            ok(
                &g,
                "owner",
                "permission.set",
                json!({"role": "manager", "resource": read, "scope": "unit"}),
                &format!("perm-{read}"),
            )
            .await;
        }
    }
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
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
    for location in ["LOC-BUGIS", "LOC-ORCHARD"] {
        ok(
            &g,
            "owner",
            "stock.receive",
            json!({"location": location, "supplier": "P-SUPPLY",
                   "lines": [{"sku": "SHOE-43", "quantity": "10", "unit_cost": "20.00"},
                             {"sku": "SHOE-44", "quantity": "10", "unit_cost": "20.00"},
                             {"sku": "BAG-1", "quantity": "10", "unit_cost": "8.00"}]}),
            &format!("r-{location}"),
        )
        .await;
    }
    Shop { db, g }
}

fn line(sku: &str, quantity: &str, price: &str) -> Value {
    json!({"sku": sku, "quantity": quantity, "unit_price": price, "tax_code": "SR"})
}

fn cash(amount: &str) -> Value {
    json!({"method": "cash", "amount": amount})
}

fn back(sku: &str, quantity: &str) -> Value {
    json!({"sku": sku, "quantity": quantity})
}

/// A sale at a location, to a party (none: ""), paid in cash; its number.
async fn sale_at(
    s: &Shop,
    location: &str,
    party: &str,
    lines: Vec<Value>,
    paid: &str,
    key: &str,
) -> String {
    let mut inputs = json!({"location": location, "lines": lines, "payments": [cash(paid)]});
    if !party.is_empty() {
        inputs["party"] = json!(party);
    }
    let result = ok(&s.g, "owner", "sale.record", inputs, key).await;
    result["document"]
        .as_str()
        .unwrap_or_else(|| panic!("{result}"))
        .to_string()
}

async fn sale(s: &Shop, party: &str, lines: Vec<Value>, paid: &str, key: &str) -> String {
    sale_at(s, "LOC-BUGIS", party, lines, paid, key).await
}

/// P-AMY's first sale: SHOE-43 1 × 50.00 (tax 4.13, net 45.87) and BAG-1 2 × 20.00 (tax 3.30, net 36.70).
async fn amy_s_sale(s: &Shop) -> String {
    sale(
        s,
        "P-AMY",
        vec![line("SHOE-43", "1", "50.00"), line("BAG-1", "2", "20.00")],
        "90.00",
        "s1",
    )
    .await
}

async fn refund(s: &Shop, of: &str, lines: Vec<Value>, paid: &str, key: &str) -> Value {
    ok(
        &s.g,
        "owner",
        "refund.record",
        json!({"of": of, "lines": lines, "restock": true, "payments": [cash(paid)]}),
        key,
    )
    .await
}

/// The question `report.query` asks of `purchase`: the four measures, grouped as given, with a filter if any.
async fn asked(s: &Shop, actor: &str, group_by: &[&str], filter: &str) -> Value {
    let mut inputs = json!({"measures": ["bought_qty", "returned_qty", "bought_net", "visits"], "group_by": group_by});
    if !filter.is_empty() {
        inputs["where"] = json!(filter);
    }
    let inputs: Map<String, Value> = inputs.as_object().unwrap().clone();
    let reply = s.g.read_as(&who(actor), "report.query", &inputs).await;
    assert!(reply.is_ok(), "{actor} {group_by:?}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// The four measures of a row: bought, returned (units), net (minor units), visits.
fn figures(row: &Value) -> (String, String, String, String) {
    // a quantity is answered as text, money and a number as numbers
    let text = |name: &str| match &row[name] {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => panic!("{name}: {row}"),
    };
    (
        text("bought_qty"),
        text("returned_qty"),
        text("bought_net"),
        text("visits"),
    )
}

/// The rows of an answer by the value of one grouping (a null as "-").
fn by(
    answer: &Value,
    grouping: &str,
) -> std::collections::BTreeMap<String, (String, String, String, String)> {
    answer["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .map(|row| {
            (
                row[grouping].as_str().unwrap_or("-").to_string(),
                figures(row),
            )
        })
        .collect()
}

fn f(bought: &str, returned: &str, net: i64, visits: i64) -> (String, String, String, String) {
    (
        bought.into(),
        returned.into(),
        net.to_string(),
        visits.to_string(),
    )
}

async fn customer(s: &Shop, actor: &str, party: &str) -> Value {
    let inputs: Map<String, Value> = json!({"party": party}).as_object().unwrap().clone();
    let reply = s.g.read_as(&who(actor), "customer.get", &inputs).await;
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap().clone()
}

fn totals_of(answer: &Value) -> (String, String, String, String) {
    figures(&answer["totals"])
}

/// The subject is the customers pack's: listed with its measures and groupings.
#[tokio::test]
async fn the_subject_is_listed() {
    let s = shop().await;
    let reply =
        s.g.read_as(&who("owner"), "measure.list", &Map::new())
            .await;
    assert!(reply.is_ok(), "{reply:?}");
    let answer = reply.result_value().unwrap();
    let subject = answer["subjects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["code"] == "purchase")
        .unwrap_or_else(|| panic!("no purchase: {answer}"));
    let codes = |list: &str| -> Vec<String> {
        subject[list]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["code"].as_str().unwrap().to_string())
            .collect()
    };
    for measure in ["bought_qty", "returned_qty", "bought_net", "visits"] {
        assert!(
            codes("measures").contains(&measure.to_string()),
            "{measure}: {subject}"
        );
    }
    for grouping in [
        "party", "month", "item", "sku", "doc_type", "document", "unit", "currency",
    ] {
        assert!(
            codes("groupings").contains(&grouping.to_string()),
            "{grouping}: {subject}"
        );
    }
    let kept: (String, String) = sqlx::query_as(
        "select origin, view_name from control.report_subject where code = 'purchase'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(kept, ("pack".to_string(), "purchase".to_string()));
}

/// One sale of two lines: two rows; 3 units, the lines' net before tax, one visit.
#[tokio::test]
async fn a_sale_s_lines() {
    let s = shop().await;
    amy_s_sale(&s).await;
    let rows = by(&asked(&s, "owner", &["party"], "").await, "party");
    assert_eq!(rows["P-AMY"], f("3.0000", "0.0000", 4587 + 3670, 1));
    let lines = asked(&s, "owner", &["party", "sku"], "").await;
    assert_eq!(lines["rows"].as_array().unwrap().len(), 2, "{lines}");
}

/// A sale with no party: its rows under no party.
#[tokio::test]
async fn a_sale_without_a_party() {
    let s = shop().await;
    sale(&s, "", vec![line("BAG-1", "1", "20.00")], "20.00", "s0").await;
    amy_s_sale(&s).await;
    let rows = by(&asked(&s, "owner", &["party"], "").await, "party");
    assert_eq!(rows["-"], f("1.0000", "0.0000", 1835, 1));
    assert_eq!(rows["P-AMY"], f("3.0000", "0.0000", 8257, 1));
}

/// One BAG-1 of the sale refunded: 1 returned, the net less its share before tax (18.35), still one visit.
#[tokio::test]
async fn a_refund_counts_returned() {
    let s = shop().await;
    let s1 = amy_s_sale(&s).await;
    refund(&s, &s1, vec![back("BAG-1", "1")], "20.00", "r1").await;
    let rows = by(&asked(&s, "owner", &["party"], "").await, "party");
    assert_eq!(rows["P-AMY"], f("3.0000", "1.0000", 8257 - 1835, 1));
    let types = by(&asked(&s, "owner", &["doc_type"], "").await, "doc_type");
    assert_eq!(types["refund"], f("0.0000", "1.0000", -1835, 0));
}

/// An exchange of SHOE-43 for SHOE-44 at 60.00: one `refund` row, one `exchange` row, no visit.
#[tokio::test]
async fn an_exchange_counts_one_refund_and_one_exchange_row() {
    let s = shop().await;
    let s1 = sale(
        &s,
        "P-AMY",
        vec![line("SHOE-43", "1", "50.00")],
        "50.00",
        "s1",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "exchange.record",
        json!({"of": s1, "returns": [back("SHOE-43", "1")], "lines": [line("SHOE-44", "1", "60.00")],
               "payments": [cash("10.00")]}),
        "x1",
    )
    .await;
    let types = asked(&s, "owner", &["doc_type"], "").await;
    let rows = by(&types, "doc_type");
    assert_eq!(types["rows"].as_array().unwrap().len(), 3, "{types}");
    assert_eq!(rows["sale"], f("1.0000", "0.0000", 4587, 1));
    assert_eq!(rows["refund"], f("0.0000", "1.0000", -4587, 0));
    // 60.00 with 9 % in it: tax 4.95, net 55.05
    assert_eq!(rows["exchange"], f("1.0000", "0.0000", 5505, 0));
    let party = by(&asked(&s, "owner", &["party"], "").await, "party");
    assert_eq!(party["P-AMY"], f("2.0000", "1.0000", 5505, 1));
}

/// A sale with an order discount refunded whole in two steps nets to nothing: the lines' figures are those written,
/// after their share of the discount.
#[tokio::test]
async fn a_discounted_sale_refunded_in_two_steps_nets_to_zero() {
    let s = shop().await;
    let result = ok(
        &s.g,
        "owner",
        "sale.record",
        json!({"location": "LOC-BUGIS", "party": "P-AMY",
               "lines": [line("SHOE-43", "1", "50.00"), line("BAG-1", "3", "20.00")],
               "order_discount": "7.00", "payments": [cash("103.00")]}),
        "s1",
    )
    .await;
    let s1 = result["document"].as_str().unwrap().to_string();
    // the lines' totals as written, after their shares of the discount: what each refund pays back
    let totals: Vec<i64> = sqlx::query_scalar(
        "select l.total_minor from kernel.document d join kernel.document_line l \
           on l.business_id = d.business_id and l.document_id = d.id where d.number = $1 order by l.line_no",
    )
    .bind(&s1)
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    let (shoe, bag) = (totals[0], totals[1]);
    let two_bags = (2 * bag * 2 + 3) / 6;
    let text = |minor: i64| format!("{}.{:02}", minor / 100, minor % 100);
    refund(&s, &s1, vec![back("BAG-1", "2")], &text(two_bags), "r1").await;
    refund(
        &s,
        &s1,
        vec![back("SHOE-43", "1"), back("BAG-1", "1")],
        &text(shoe + bag - two_bags),
        "r2",
    )
    .await;
    let rows = by(&asked(&s, "owner", &["party"], "").await, "party");
    let (bought, returned, net, visits) = &rows["P-AMY"];
    assert_eq!((bought.as_str(), returned.as_str()), ("4.0000", "4.0000"));
    assert_eq!(net, "0");
    assert_eq!(visits, "1");
}

/// An invoice is a purchase and its credit note a return; a voided invoice is nothing.
#[tokio::test]
async fn an_invoice_counts() {
    let s = shop().await;
    let issued = ok(
        &s.g,
        "owner",
        "invoice.issue",
        json!({"party": "P-BEN", "location": "LOC-BUGIS", "lines": [line("SHOE-43", "2", "50.00")]}),
        "i1",
    )
    .await;
    let i1 = issued["document"].as_str().unwrap().to_string();
    ok(
        &s.g,
        "owner",
        "refund.record",
        json!({"of": i1, "lines": [back("SHOE-43", "1")], "restock": true}),
        "cn1",
    )
    .await;
    let voided = ok(
        &s.g,
        "owner",
        "invoice.issue",
        json!({"party": "P-BEN", "location": "LOC-BUGIS", "lines": [line("BAG-1", "1", "20.00")]}),
        "i2",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "invoice.void",
        json!({"invoice": voided["document"]}),
        "v2",
    )
    .await;
    let rows = by(&asked(&s, "owner", &["party"], "").await, "party");
    // 2 × 50.00: total 100.00, tax 8.26, net 91.74; one back: 45.87
    assert_eq!(rows["P-BEN"], f("2.0000", "1.0000", 9174 - 4587, 1));
    let types = by(&asked(&s, "owner", &["doc_type"], "").await, "doc_type");
    assert!(types.contains_key("invoice"), "{types:?}");
}

/// A sale reversed by event.reverse, and a refund reversed: neither counts.
#[tokio::test]
async fn reversed_documents_left_out() {
    let s = shop().await;
    let s1 = amy_s_sale(&s).await;
    let r1 = refund(&s, &s1, vec![back("BAG-1", "1")], "20.00", "r1").await;
    ok(
        &s.g,
        "owner",
        "refund.reverse",
        json!({"refund": r1["document"]}),
        "unr1",
    )
    .await;
    sale(
        &s,
        "P-AMY",
        vec![line("SHOE-44", "1", "50.00")],
        "50.00",
        "s2",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "event.reverse",
        json!({"event": "s2"}),
        "uns2",
    )
    .await;
    let rows = by(&asked(&s, "owner", &["party"], "").await, "party");
    assert_eq!(rows["P-AMY"], f("3.0000", "0.0000", 8257, 1));
}

/// Sales on 31 January and 1 February (dated by `effective_at`; the second at 07:00, still 31 January in UTC): each in
/// its own month, the business's.
#[tokio::test]
async fn grouped_by_month() {
    let s = shop().await;
    for (key, at) in [
        ("s1", "2026-01-31T20:00:00+08:00"),
        ("s2", "2026-02-01T07:00:00+08:00"),
    ] {
        ok(
            &s.g,
            "owner",
            "sale.record",
            json!({"location": "LOC-BUGIS", "party": "P-AMY", "lines": [line("BAG-1", "1", "20.00")],
                   "payments": [cash("20.00")], "effective_at": at}),
            key,
        )
        .await;
    }
    let rows = by(&asked(&s, "owner", &["month"], "").await, "month");
    assert_eq!(rows["2026-01"], f("1.0000", "0.0000", 1835, 1));
    assert_eq!(rows["2026-02"], f("1.0000", "0.0000", 1835, 1));
}

/// Grouped by the party's field and by item.
#[tokio::test]
async fn grouped_by_item_and_field() {
    let s = shop().await;
    amy_s_sale(&s).await;
    sale(
        &s,
        "P-BEN",
        vec![line("SHOE-44", "1", "50.00")],
        "50.00",
        "s2",
    )
    .await;
    let sizes = by(
        &asked(&s, "owner", &["party.shoe_size"], "").await,
        "party.shoe_size",
    );
    assert_eq!(sizes["38"], f("3.0000", "0.0000", 8257, 1));
    assert_eq!(sizes["42"], f("1.0000", "0.0000", 4587, 1));
    let items = by(&asked(&s, "owner", &["item"], "").await, "item");
    assert_eq!(items["SHOE"].0, "2.0000");
    assert_eq!(items["BAG"].0, "2.0000");
}

/// P-AMY-2 buys, then is merged into P-AMY: one row for P-AMY with both; P-AMY-2 nowhere.
#[tokio::test]
async fn a_merged_duplicate_s_documents() {
    let s = shop().await;
    amy_s_sale(&s).await;
    sale(
        &s,
        "P-AMY-2",
        vec![line("SHOE-44", "1", "50.00")],
        "50.00",
        "s2",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "party.merge",
        json!({"survivor": "P-AMY", "duplicate": "P-AMY-2"}),
        "merge",
    )
    .await;
    let rows = by(&asked(&s, "owner", &["party"], "").await, "party");
    assert_eq!(rows["P-AMY"], f("4.0000", "0.0000", 8257 + 4587, 2));
    assert!(!rows.contains_key("P-AMY-2"), "{rows:?}");
}

/// A merged into B, then B into C: A's documents under C.
#[tokio::test]
async fn a_merge_chain() {
    let s = shop().await;
    sale(
        &s,
        "P-AMY-2",
        vec![line("SHOE-44", "1", "50.00")],
        "50.00",
        "s1",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "party.merge",
        json!({"survivor": "P-AMY", "duplicate": "P-AMY-2"}),
        "m1",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "party.merge",
        json!({"survivor": "P-BEN", "duplicate": "P-AMY"}),
        "m2",
    )
    .await;
    let rows = by(&asked(&s, "owner", &["party"], "").await, "party");
    assert_eq!(rows["P-BEN"], f("1.0000", "0.0000", 4587, 1));
    assert_eq!(rows.len(), 1, "{rows:?}");
}

/// After a redaction the history and totals are the same, and the name is blank.
#[tokio::test]
async fn a_redacted_customer_s_history() {
    let s = shop().await;
    amy_s_sale(&s).await;
    let before = customer(&s, "owner", "P-AMY").await;
    assert_eq!(
        before["history"].as_array().map(Vec::len),
        Some(1),
        "{before}"
    );
    assert_eq!(totals_of(&before), f("3.0000", "0.0000", 8257, 1));
    let mut request = request(json!({"code": "P-AMY"}));
    request.reason = Some("erasure requested by the customer".into());
    let reply =
        s.g.run_as(
            &who("owner"),
            "party.redact",
            &request,
            Some("redact"),
            false,
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");
    let after = customer(&s, "owner", "P-AMY").await;
    assert_eq!(after["history"], before["history"]);
    assert_eq!(after["totals"], before["totals"]);
    assert!(!after.to_string().contains("Amy"), "{after}");
}

/// A shop's manager sees the shop's rows only.
#[tokio::test]
async fn scope_is_the_unit_s() {
    let s = shop().await;
    amy_s_sale(&s).await;
    sale_at(
        &s,
        "LOC-ORCHARD",
        "P-AMY",
        vec![line("SHOE-44", "1", "50.00")],
        "50.00",
        "s2",
    )
    .await;
    let all = by(&asked(&s, "owner", &["party"], "").await, "party");
    assert_eq!(all["P-AMY"].3, "2");
    let shop_s = by(&asked(&s, "mia", &["party"], "").await, "party");
    assert_eq!(shop_s["P-AMY"], f("3.0000", "0.0000", 8257, 1));
}

/// 23 sales to P-AMY: `history` holds the newest 20, newest first; `totals` all 23.
#[tokio::test]
async fn customer_get_history() {
    let s = shop().await;
    for n in 1..=23 {
        sale(
            &s,
            "P-AMY",
            vec![line("BAG-1", "1", "1.00")],
            "1.00",
            &format!("s{n}"),
        )
        .await;
        if n == 10 {
            ok(
                &s.g,
                "owner",
                "stock.receive",
                json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
                      "lines": [{"sku": "BAG-1", "quantity": "20", "unit_cost": "0.50"}]}),
                "r-more",
            )
            .await;
        }
    }
    let got = customer(&s, "owner", "P-AMY").await;
    let history = got["history"].as_array().unwrap_or_else(|| panic!("{got}"));
    assert_eq!(history.len(), 20, "{got}");
    assert_eq!(history[0]["number"], "S-000023", "{got}");
    assert_eq!(history[19]["number"], "S-000004", "{got}");
    for entry in history {
        for key in [
            "number",
            "day",
            "doc_type",
            "total_minor",
            "tax_minor",
            "lines",
        ] {
            assert!(entry.get(key).is_some(), "{key}: {entry}");
        }
    }
    let (bought, _, _, visits) = totals_of(&got);
    assert_eq!((bought.as_str(), visits.as_str()), ("23.0000", "23"));
}

/// `customer.get` of a merged duplicate: the survivor's history, both parties' documents.
#[tokio::test]
async fn customer_get_on_a_duplicate() {
    let s = shop().await;
    amy_s_sale(&s).await;
    sale(
        &s,
        "P-AMY-2",
        vec![line("SHOE-44", "1", "50.00")],
        "50.00",
        "s2",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "party.merge",
        json!({"survivor": "P-AMY", "duplicate": "P-AMY-2"}),
        "merge",
    )
    .await;
    let got = customer(&s, "owner", "P-AMY-2").await;
    assert_eq!(got["history"].as_array().unwrap().len(), 2, "{got}");
    assert_eq!(totals_of(&got), f("4.0000", "0.0000", 8257 + 4587, 2));
}

/// A shop's manager's `customer.get`: only the shop's documents, in both history and totals.
#[tokio::test]
async fn customer_get_scoped() {
    let s = shop().await;
    amy_s_sale(&s).await;
    sale_at(
        &s,
        "LOC-ORCHARD",
        "P-AMY",
        vec![line("SHOE-44", "1", "50.00")],
        "50.00",
        "s2",
    )
    .await;
    let mine = customer(&s, "mia", "P-AMY").await;
    let history = mine["history"]
        .as_array()
        .unwrap_or_else(|| panic!("{mine}"));
    assert_eq!(history.len(), 1, "{mine}");
    assert_eq!(totals_of(&mine), f("3.0000", "0.0000", 8257, 1));
}

/// Without the customers pack the subject is not there, and a question of its measures is refused.
#[tokio::test]
async fn without_the_customers_pack() {
    let s = shop_packs(false).await;
    let count: i64 =
        sqlx::query_scalar("select count(*) from control.report_subject where code = 'purchase'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(count, 0);
    let inputs: Map<String, Value> = json!({"measures": ["bought_qty"]})
        .as_object()
        .unwrap()
        .clone();
    let reply = s.g.read_as(&who("owner"), "report.query", &inputs).await;
    assert!(!reply.is_ok(), "{reply:?}");
}

/// The subject comes with its pack, and goes with it: subject, measures and groupings.
#[tokio::test]
async fn a_subject_gone_with_its_pack() {
    let s = shop().await;
    let there: i64 =
        sqlx::query_scalar("select count(*) from control.report_subject where code = 'purchase'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(there, 1, "the subject is installed with the pack");
    let inst = Gate::open_as_installer(s.db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let outcome = remove(&inst, "customers", None).await;
    assert!(matches!(outcome, Outcome::Removed { .. }), "{outcome:?}");
    let left: (i64, i64, i64) = sqlx::query_as(
        "select (select count(*) from control.report_subject where code = 'purchase'), \
                (select count(*) from control.report_measure where subject_code = 'purchase'), \
                (select count(*) from control.report_grouping where subject_code = 'purchase')",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(left, (0, 0, 0));
}

/// A subject a saved report of the business's own reads stays: the pack's removal is refused, naming the report.
#[tokio::test]
async fn a_subject_read_by_a_saved_report_stays() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "report.save",
        json!({"code": "best-customers", "measures": ["bought_net"], "group_by": ["party"]}),
        "save",
    )
    .await;
    let inst = Gate::open_as_installer(s.db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let outcome = remove(&inst, "customers", None).await;
    let Outcome::Refused(why) = &outcome else {
        panic!("{outcome:?}")
    };
    assert!(
        why.iter().any(|line| line.contains("subject [purchase]")
            && line.contains("saved report best-customers reads it")),
        "{why:?}"
    );
    let there: i64 =
        sqlx::query_scalar("select count(*) from control.report_subject where code = 'purchase'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(there, 1);
}

/// `subject.install` is the installer's alone: the owner is refused.
#[tokio::test]
async fn subject_install_installer_only() {
    let s = shop().await;
    let reply = run(
        &s.g,
        "owner",
        "subject.install",
        json!({"code": "sneaky", "view": "purchase", "day_column": "day", "unit_column": "units",
               "read_group": "customers", "groupings": [{"code": "party", "kind": "column", "column": "party"}]}),
        "x",
    )
    .await;
    assert_eq!(reply.exit_code(), 5, "{reply:?}");
    assert_eq!(
        error(&reply).rule.as_ref().map(|r| r.id.as_str()),
        Some("installer.only"),
        "{reply:?}"
    );
}

/// A pack upgrade that changes the subject (a grouping added) and adds a measure of it: both there after it.
#[tokio::test]
async fn a_pack_upgrade_changes_a_subject() {
    let s = shop().await;
    let text = pack_text(CUSTOMERS);
    let newer = text
        .replacen("version = \"1.1\"", "version = \"1.2\"", 1)
        .replacen(
            "  { code = \"month\", kind = \"month\", column = \"day\" },",
            "  { code = \"month\", kind = \"month\", column = \"day\" },\n  { code = \"day\", kind = \"day\", column = \"day\" },",
            1,
        )
        + "\n[[measures]]\ncode = \"bought_gross\"\nsubject = \"purchase\"\naggregate = \"sum\"\ncolumn = \"bought_gross\"\nvalue_kind = \"money\"\n";
    assert!(
        newer.contains("code = \"day\", kind = \"day\""),
        "the pack groups by month as the test expects"
    );
    let inst = Gate::open_as_installer(s.db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let outcome = upgrade(&inst, &Manifest::parse(&newer).unwrap(), false, None).await;
    assert!(matches!(outcome, Outcome::Upgraded { .. }), "{outcome:?}");
    let there: (i64, i64) = sqlx::query_as(
        "select (select count(*) from control.report_measure where subject_code = 'purchase' and code = 'bought_gross' \
                   and retired_event_id is null), \
                (select count(*) from control.report_grouping where subject_code = 'purchase' and code = 'day')",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(there, (1, 1));
}

/// RPT-023: every subject a report can ask, the modules' too, gives a row's moment beside its day. One that gives none is asked
/// from the beginning, slowly and without a word: a view put in place of another must not lose it.
#[tokio::test]
async fn rpt_023_every_subject_gives_a_row_s_moment() {
    let s = shop_packs(true).await;
    let views: Vec<(String, bool)> = sqlx::query_as(
        "select s.view_name, exists (select 1 from pg_attribute a \
                                      where a.attrelid = to_regclass(format('reporting.%I', s.view_name)) and a.attname = 'at' \
                                        and not a.attisdropped and a.atttypid = 'timestamptz'::regtype) \
           from control.report_subject s order by 1",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert!(views.len() >= 3, "{views:?}");
    assert!(views.iter().all(|(_, has)| *has), "{views:?}");
}
