//! The fashion pack's core, through the gate (milestone M8, task 8b-3; design `m8-shop-track.md`, section 25): the
//! stock, sales and customers modules wired, the reference country packs, the stock, sales and customers packs and the
//! reference variants pack installed. Written before the code.
//!
//! As these tests use them:
//!   report.query  `variant.<field>` groups by a variant's field, as `item.<field>` and `party.<field>` do, through
//!                 the subject's variant column (the journal's `variant_id`); `item_code` groups by the code of the
//!                 line's item, so an exchange of sizes is −1 / +1 by size and 0 for the item (RPT-020). A subject
//!                 without a variant column says so. A field of a class the asker does not hold is refused, naming it.
//!   control.record_fields_on('variant', day)   each variant's attributes that are a live variant field's, of a class
//!                 the session holds.
//!   control.pack_object_use   a field's values counted by what holds them: "3 items", "2 parties", "2 variants".
//!
//! Task 8b-4 (the same section): an exchange's two checks, dated settings the sales module reads on the exchange's own
//! day before it calls the kernel, so a refusal writes nothing and takes no number.
//!   sales.exchange_window_days   choice 7 to 30, from a date: an exchange more days after its sale's day is refused,
//!                 `exchange.window` (exit 2: sale, sold_on, exchanged_on, days, window).
//!   sales.exchange_same_item     flag, from a date: true, every new line is the item of a line given back, else
//!                 `exchange.another-item` (exit 2: given_back, taken), "Record a refund and a sale."
//!   Unset, or not defined, is no check. The fashion pack (`packs/trade/fashion-retail-1.0.toml`) defines both (14 and
//!   true), its fields, measures, business measures and starter reports (FSH-001 to 004, 006, 008; FSH-007 is in
//!   `sales_service.rs`).
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;

#[path = "../../ledger-services/src/exports/read_back.rs"]
mod read_back;

use ledger_api::{CommandRequest, ErrorBody, ErrorCode, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install, remove, upgrade};
use serde_json::{Map, Value, json};
use std::process::Command;
use std::sync::Arc;

const PACKS: [&str; 6] = [
    "reference/ref-stock-country-1.0.toml",
    "reference/ref-sales-country-1.0.toml",
    "domain/stock-1.1.toml",
    "domain/sales-1.5.toml",
    "domain/customers-1.1.toml",
    "reference/ref-variants-1.0.toml",
];

/// The fashion pack (task 8b-4).
const FASHION: &str = "trade/fashion-retail-1.0.toml";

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

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g
        .run_as(&who("owner"), command, &request(inputs), Some(key), false)
        .await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn installer(db: &TestDb) -> Gate {
    Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules())
}

/// The shop: Bugis Shoes, SHOP-BUGIS and SHOP-ORCHARD with a location each. The pack ref-variants gives the item's
/// `season` and the variant's `size` and `colour` (public); the business adds the variant's `fit` (internal) and the
/// party's `shoe_size`. Items: SHOE (AW27; SHOE-38 size 38, black, slim; SHOE-39 size 39, black; SHOE-41 with no
/// attribute), BAG (core; BAG-1) and SCARF (core; SCARF-1): three items with a season, two variants with a size.
/// Parties P-AMY and P-BEN with a shoe size. Ten of each at each location. `mia` manages SHOP-BUGIS; `clerk` reads the
/// journal everywhere and holds no class.
async fn shop() -> Shop {
    shop_with(&PACKS).await
}

/// The same shop with the fashion pack in place of the reference variants pack: its item `season` and variant `size`
/// and `colour` are the fashion pack's, with its two exchange settings, measures and reports.
async fn fashion_shop() -> Shop {
    let mut packs = PACKS[..5].to_vec();
    packs.push(FASHION);
    shop_with(&packs).await
}

/// A business, Bugis Shoes in Singapore, with these packs installed in order, and nothing else.
async fn business(packs: &[&str]) -> TestDb {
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
    let inst = installer(&db).await;
    for path in packs {
        let manifest = Manifest::parse(&pack_text(path)).unwrap();
        let outcome = install(&inst, &manifest, false, None).await;
        assert!(
            matches!(outcome, Outcome::Installed { .. }),
            "{path}: {outcome:?}"
        );
    }
    db
}

/// The shop, with these packs installed in order.
async fn shop_with(packs: &[&str]) -> Shop {
    let db = business(packs).await;
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    for (unit, location) in [("SHOP-BUGIS", "LOC-BUGIS"), ("SHOP-ORCHARD", "LOC-ORCHARD")] {
        ok(
            &g,
            "unit.add",
            json!({"code": unit, "name": unit, "under": "ROOT"}),
            &format!("u-{unit}"),
        )
        .await;
        ok(
            &g,
            "location.add",
            json!({"code": location, "name": location, "kind": "shop", "unit": unit}),
            &format!("l-{location}"),
        )
        .await;
    }
    ok(
        &g,
        "field.add",
        json!({"record_type": "variant", "name": "fit", "data_type": "text", "field_class": "internal"}),
        "f-fit",
    )
    .await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "shoe_size", "data_type": "text"}),
        "f-shoe-size",
    )
    .await;
    ok(
        &g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "kind": "good", "season": "AW27",
               "variants": [{"sku": "SHOE-38", "attributes": {"size": "38", "colour": "black", "fit": "slim"}},
                            {"sku": "SHOE-39", "attributes": {"size": "39", "colour": "black"}},
                            {"sku": "SHOE-41"}]}),
        "i-shoe",
    )
    .await;
    for (code, sku) in [("BAG", "BAG-1"), ("SCARF", "SCARF-1")] {
        ok(
            &g,
            "item.add",
            json!({"code": code, "name": code, "kind": "good", "season": "core", "variants": [{"sku": sku}]}),
            &format!("i-{code}"),
        )
        .await;
    }
    ok(
        &g,
        "party.add",
        json!({"code": "P-SUPPLY", "kind": "organisation", "name": "Supply", "roles": ["supplier"]}),
        "p-supply",
    )
    .await;
    for (code, size) in [("P-AMY", "38"), ("P-BEN", "42")] {
        ok(
            &g,
            "party.add",
            json!({"code": code, "kind": "person", "name": code, "roles": ["customer"], "shoe_size": size}),
            &format!("p-{code}"),
        )
        .await;
    }
    ok(
        &g,
        "actor.add",
        json!({"code": "mia", "kind": "person"}),
        "a-mia",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "mia", "role": "manager", "units": ["SHOP-BUGIS"]}),
        "g-mia",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "manager", "resource": "read:report.query", "scope": "unit"}),
        "perm-manager",
    )
    .await;
    ok(
        &g,
        "role.add",
        json!({"code": "clerk", "name": "Clerk", "for_kind": "person"}),
        "r-clerk",
    )
    .await;
    for (n, resource) in ["group:journal-read", "read:report.query"]
        .into_iter()
        .enumerate()
    {
        ok(
            &g,
            "permission.set",
            json!({"role": "clerk", "resource": resource, "scope": "all"}),
            &format!("perm-clerk-{n}"),
        )
        .await;
    }
    ok(
        &g,
        "actor.add",
        json!({"code": "clerk", "kind": "person"}),
        "a-clerk",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "clerk", "role": "clerk"}),
        "g-clerk",
    )
    .await;
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
        ("sales.method.card", "CARD-CLEARING"),
        ("sales.receivable_account", "RECEIVABLE"),
        ("tax.rounding", "line"),
    ] {
        ok(
            &g,
            "setting.set",
            json!({"code": code, "value": value}),
            &format!("set-{code}"),
        )
        .await;
    }
    for location in ["LOC-BUGIS", "LOC-ORCHARD"] {
        let lines: Vec<Value> = ["SHOE-38", "SHOE-39", "SHOE-41", "BAG-1", "SCARF-1"]
            .into_iter()
            .map(|sku| json!({"sku": sku, "quantity": "10", "unit_cost": "20.00"}))
            .collect();
        ok(
            &g,
            "stock.receive",
            json!({"location": location, "supplier": "P-SUPPLY", "lines": lines}),
            &format!("r-{location}"),
        )
        .await;
    }
    Shop { db, g }
}

fn line(sku: &str, quantity: &str, price: &str) -> Value {
    json!({"sku": sku, "quantity": quantity, "unit_price": price, "tax_code": "SR"})
}

/// A sale at a location, paid in cash, on a day (none: now); its number.
async fn sale(
    s: &Shop,
    location: &str,
    lines: Vec<Value>,
    paid: &str,
    on: Option<&str>,
    key: &str,
) -> String {
    let mut inputs = json!({"location": location, "lines": lines,
                            "payments": [{"method": "cash", "amount": paid}]});
    if let Some(day) = on
        && let Some(at) = moment(s, day).await
    {
        inputs["effective_at"] = json!(at);
    }
    let result = ok(&s.g, "sale.record", inputs, key).await;
    result["document"]
        .as_str()
        .unwrap_or_else(|| panic!("{result}"))
        .to_string()
}

/// Today's sales: at SHOP-BUGIS two SHOE-38, one SHOE-41 and one BAG-1; at SHOP-ORCHARD one SHOE-39.
async fn sold(s: &Shop) {
    sale(
        s,
        "LOC-BUGIS",
        vec![
            line("SHOE-38", "2", "60.00"),
            line("SHOE-41", "1", "60.00"),
            line("BAG-1", "1", "20.00"),
        ],
        "200.00",
        None,
        "s-bugis",
    )
    .await;
    sale(
        s,
        "LOC-ORCHARD",
        vec![line("SHOE-39", "1", "65.00")],
        "65.00",
        None,
        "s-orchard",
    )
    .await;
}

async fn asked(s: &Shop, actor: &str, inputs: Value) -> Reply {
    let inputs: Map<String, Value> = inputs.as_object().unwrap().clone();
    s.g.read_as(&who(actor), "report.query", &inputs).await
}

async fn answer(s: &Shop, actor: &str, inputs: Value) -> Value {
    let reply = asked(s, actor, inputs.clone()).await;
    assert!(reply.is_ok(), "{actor} asks {inputs}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// Units taken by customers, net of returns, grouped as asked: the sum of quantity on the customers' boundary.
fn units_sold(group_by: &[&str], period: Option<&str>) -> Value {
    let mut inputs = json!({"measures": ["quantity_total"], "group_by": group_by, "where": "account = BND-CUSTOMERS"});
    if let Some(period) = period {
        inputs["period"] = json!(period);
    }
    inputs
}

/// The rows of an answer as (the grouping's value, the quantity), in the answer's order.
fn rows(answer: &Value, code: &str) -> Vec<(Value, Value)> {
    answer["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("rows: {answer}"))
        .iter()
        .map(|row| (row[code].clone(), row["quantity_total"].clone()))
        .collect()
}

fn q(value: Option<&str>, quantity: &str) -> (Value, Value) {
    (
        value.map_or(Value::Null, |value| json!(value)),
        json!(quantity),
    )
}

/// The business's day, `days` before today.
async fn day_before(s: &Shop, days: i32) -> String {
    sqlx::query_scalar("select ((now() at time zone 'Asia/Singapore')::date - $1)::text")
        .bind(days)
        .fetch_one(&s.db.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn grouped_by_a_variant_field() {
    let s = shop().await;
    sold(&s).await;
    let got = answer(&s, "owner", units_sold(&["variant.size"], None)).await;
    assert_eq!(
        rows(&got, "variant.size"),
        vec![
            q(Some("38"), "2.0000"),
            q(Some("39"), "1.0000"),
            q(None, "2.0000")
        ],
        "{got}"
    );
    // and as a filter
    let got = answer(
        &s,
        "owner",
        json!({"measures": ["quantity_total"], "where": "account = BND-CUSTOMERS; variant.size = 38"}),
    )
    .await;
    assert_eq!(got["rows"][0]["quantity_total"], json!("2.0000"), "{got}");
}

#[tokio::test]
async fn rpt_020_an_exchange_by_size_and_item() {
    let s = shop().await;
    let (sold_on, exchanged_on) = (day_before(&s, 3).await, day_before(&s, 1).await);
    let s1 = sale(
        &s,
        "LOC-BUGIS",
        vec![line("SHOE-38", "1", "60.00")],
        "60.00",
        Some(&sold_on),
        "s1",
    )
    .await;
    ok(
        &s.g,
        "exchange.record",
        json!({"of": s1, "returns": [{"sku": "SHOE-38", "quantity": "1"}],
               "lines": [line("SHOE-39", "1", "65.00")],
               "payments": [{"method": "cash", "amount": "5.00"}],
               "effective_at": format!("{exchanged_on}T10:00:00+08:00")}),
        "x1",
    )
    .await;
    // the day of the exchange: per size, one return and one sale
    let by_size = answer(
        &s,
        "owner",
        units_sold(&["variant.size"], Some(&exchanged_on)),
    )
    .await;
    assert_eq!(
        rows(&by_size, "variant.size"),
        vec![q(Some("38"), "-1.0000"), q(Some("39"), "1.0000")],
        "{by_size}"
    );
    // for the item, by its code: net zero
    let by_item = answer(&s, "owner", units_sold(&["item_code"], Some(&exchanged_on))).await;
    assert_eq!(
        rows(&by_item, "item_code"),
        vec![q(Some("SHOE"), "0.0000")],
        "{by_item}"
    );
    // by SKU, as task 8a answered it
    let by_sku = answer(&s, "owner", units_sold(&["item"], Some(&exchanged_on))).await;
    assert_eq!(
        rows(&by_sku, "item"),
        vec![q(Some("SHOE-38"), "-1.0000"), q(Some("SHOE-39"), "1.0000")],
        "{by_sku}"
    );
    // by size and code together, over both days
    let both = answer(
        &s,
        "owner",
        units_sold(
            &["item_code", "variant.size"],
            Some(&format!("{sold_on}..{exchanged_on}")),
        ),
    )
    .await;
    assert_eq!(
        both["rows"],
        json!([{"item_code": "SHOE", "variant.size": "38", "quantity_total": "0.0000"},
               {"item_code": "SHOE", "variant.size": "39", "quantity_total": "1.0000"}]),
        "{both}"
    );
}

#[tokio::test]
async fn a_variant_field_grouping_respects_scope() {
    let s = shop().await;
    sold(&s).await;
    // mia manages SHOP-BUGIS: its sizes only, never SHOP-ORCHARD's 39
    let got = answer(&s, "mia", units_sold(&["variant.size"], None)).await;
    assert_eq!(
        rows(&got, "variant.size"),
        vec![q(Some("38"), "2.0000"), q(None, "2.0000")],
        "{got}"
    );
    // and the journal's view gives her no line of SHOP-ORCHARD, whatever she reads of it
    let mut mia = s.g.session(&who("mia")).await.unwrap();
    let seen: Vec<String> = sqlx::query_scalar(
        "select distinct item from reporting.journal_line where variant_id is not null and account = 'BND-CUSTOMERS' \
          order by item",
    )
    .fetch_all(&mut *mia)
    .await
    .unwrap();
    assert_eq!(seen, vec!["BAG-1", "SHOE-38", "SHOE-41"]);
}

#[tokio::test]
async fn a_variant_without_the_attribute() {
    let s = shop().await;
    sold(&s).await;
    // SHOE-41 and BAG-1 have no size: one row under empty, not dropped; the total is every unit sold
    let got = answer(&s, "owner", units_sold(&["variant.size"], None)).await;
    let all = rows(&got, "variant.size");
    assert!(all.contains(&q(None, "2.0000")), "{got}");
    let total: f64 = all
        .iter()
        .map(|(_, quantity)| quantity.as_str().unwrap().parse::<f64>().unwrap())
        .sum();
    assert_eq!(total, 5.0, "{got}");
}

#[tokio::test]
async fn item_code_is_a_grouping() {
    let s = shop().await;
    sold(&s).await;
    let got = answer(&s, "owner", units_sold(&["item_code"], None)).await;
    assert_eq!(
        rows(&got, "item_code"),
        vec![q(Some("BAG"), "1.0000"), q(Some("SHOE"), "4.0000")],
        "{got}"
    );
    // it is listed among the journal's groupings
    let listed =
        s.g.read_as(&who("owner"), "measure.list", &Map::new())
            .await;
    assert!(
        listed
            .result_value()
            .unwrap()
            .to_string()
            .contains("item_code"),
        "{listed:?}"
    );
}

#[tokio::test]
async fn a_variant_field_of_a_class_not_held() {
    let s = shop().await;
    sold(&s).await;
    // the clerk holds no class: a public variant field is answered
    let public = answer(&s, "clerk", units_sold(&["variant.size"], None)).await;
    assert_eq!(public["rows"].as_array().unwrap().len(), 3, "{public}");
    // an internal one is refused, exit 5, naming it and its class, as a grouping and as a filter; nothing returned
    for inputs in [
        units_sold(&["variant.fit"], None),
        json!({"measures": ["quantity_total"], "where": "variant.fit = slim"}),
    ] {
        let refused = asked(&s, "clerk", inputs.clone()).await;
        assert_eq!(refused.exit_code(), 5, "{inputs}: {refused:?}");
        let message = &refused.error_body().unwrap().message;
        assert!(
            message.contains("variant.fit") && message.contains("internal"),
            "{message}"
        );
        assert!(refused.result_value().is_none(), "{refused:?}");
    }
    // the owner reads it
    let owner = answer(&s, "owner", units_sold(&["variant.fit"], None)).await;
    assert!(
        rows(&owner, "variant.fit").contains(&q(Some("slim"), "2.0000")),
        "{owner}"
    );
    // and the function that reads the variants' fields gives the clerk's session no value of that class
    assert_eq!(
        variant_fields(&s, "owner", "SHOE-38").await,
        vec![json!({"size": "38", "colour": "black", "fit": "slim"})]
    );
    assert_eq!(
        variant_fields(&s, "clerk", "SHOE-38").await,
        vec![json!({"size": "38", "colour": "black"})]
    );
}

/// A variant's fields as `control.record_fields_on('variant', '')` gives them to an actor's session.
async fn variant_fields(s: &Shop, actor: &str, sku: &str) -> Vec<Value> {
    let mut tx = s.g.session(&who(actor)).await.unwrap();
    sqlx::query_scalar(
        "select f.fields from control.record_fields_on('variant', '') f \
           join kernel.item_variant v on v.id = f.record_id where v.sku = $1",
    )
    .bind(sku)
    .fetch_all(&mut *tx)
    .await
    .unwrap()
}

#[tokio::test]
async fn no_variant_column_no_variant_grouping() {
    let s = shop().await;
    sold(&s).await;
    let refused = asked(
        &s,
        "owner",
        json!({"measures": ["bought_qty"], "group_by": ["variant.size"]}),
    )
    .await;
    let message = &refused
        .error_body()
        .unwrap_or_else(|| panic!("{refused:?}"))
        .message;
    assert!(
        message.contains("the subject purchase has no variant to read a field of"),
        "{message}"
    );
}

#[tokio::test]
async fn the_words_count_the_record_type() {
    let s = shop().await;
    let mut tx = s.g.session(&who("owner")).await.unwrap();
    let mut said = Vec::new();
    for field in [
        "item.season",
        "party.shoe_size",
        "variant.size",
        "variant.fit",
    ] {
        let words: Option<String> =
            sqlx::query_scalar("select control.pack_object_use('field', $1)")
                .bind(field)
                .fetch_one(&mut *tx)
                .await
                .unwrap();
        said.push(words.unwrap_or_default());
    }
    drop(tx);
    assert_eq!(
        said,
        vec![
            "it holds values in 3 items",
            "it holds values in 2 parties",
            "it holds values in 2 variants",
            "it holds values in 1 variant"
        ]
    );
    // the pack's removal is refused in those words
    let inst = installer(&s.db).await;
    let outcome = format!("{:?}", remove(&inst, "ref-variants", None).await);
    assert!(
        outcome.contains("item.season") && outcome.contains("it holds values in 3 items"),
        "{outcome}"
    );
}

/// A command of the installer, as a step of the pack `ref-lines@1.0`.
async fn installer_step(inst: &Gate, command: &str, inputs: Value, step: &str) -> Reply {
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: Some(ledger_api::Source {
            kind: "pack".into(),
            reference: "ref-lines@1.0".into(),
        }),
        state_token: None,
    };
    inst.run_as(
        &Principal::built_in("installer"),
        command,
        &request,
        Some(&format!("pack:ref-lines@1.0:{step}")),
        false,
    )
    .await
}

#[tokio::test]
async fn a_subject_s_variant_column_is_checked_and_groups() {
    let s = shop().await;
    sold(&s).await;
    let inst = installer(&s.db).await;
    let begun = installer_step(
        &inst,
        "pack.begin",
        json!({"code": "ref-lines", "kind": "domain", "version": "1.0", "digest": "ab".repeat(64)}),
        "begin",
    )
    .await;
    assert!(begun.is_ok(), "{begun:?}");
    let subject = |variant_column: &str| {
        json!({"code": "lines", "view": "journal_line", "day_column": "day", "unit_column": "units",
               "read_group": "journal-read", "variant_column": variant_column,
               "groupings": [{"code": "account", "kind": "column", "column": "account"}]})
    };
    // a column the view does not have: refused, naming it
    let refused = installer_step(
        &inst,
        "subject.install",
        subject("no_such"),
        "subject:lines",
    )
    .await;
    let message = &refused
        .error_body()
        .unwrap_or_else(|| panic!("{refused:?}"))
        .message;
    assert!(message.contains("has no column no_such"), "{message}");
    // the journal's variant column: kept, and a measure of the subject groups by a variant's field
    let made = installer_step(
        &inst,
        "subject.install",
        subject("variant_id"),
        "subject:lines",
    )
    .await;
    assert!(made.is_ok(), "{made:?}");
    let kept: Option<String> = sqlx::query_scalar(
        "select variant_column from control.report_subject where code = 'lines'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(kept.as_deref(), Some("variant_id"));
    let measured = installer_step(
        &inst,
        "measure.install",
        json!({"code": "lines_qty", "subject": "lines", "aggregate": "sum", "column": "quantity", "sign": "any",
               "value_kind": "quantity", "filter": "account = BND-CUSTOMERS"}),
        "measure:lines_qty",
    )
    .await;
    assert!(measured.is_ok(), "{measured:?}");
    let got = answer(
        &s,
        "owner",
        json!({"measures": ["lines_qty"], "group_by": ["variant.size"]}),
    )
    .await;
    assert_eq!(
        got["rows"],
        json!([{"variant.size": "38", "lines_qty": "2.0000"},
               {"variant.size": "39", "lines_qty": "1.0000"},
               {"variant.size": null, "lines_qty": "2.0000"}]),
        "{got}"
    );
}

#[tokio::test]
async fn a_retired_variant_field_is_not_read() {
    let s = shop().await;
    sold(&s).await;
    ok(
        &s.g,
        "field.retire",
        json!({"record_type": "variant", "name": "fit"}),
        "retire-fit",
    )
    .await;
    // the variant keeps its attribute, but a retired field is no field of it
    assert_eq!(
        variant_fields(&s, "owner", "SHOE-38").await,
        vec![json!({"size": "38", "colour": "black"})]
    );
    let refused = asked(&s, "owner", units_sold(&["variant.fit"], None)).await;
    let message = &refused
        .error_body()
        .unwrap_or_else(|| panic!("{refused:?}"))
        .message;
    assert!(
        message.contains("there is no grouping variant.fit"),
        "{message}"
    );
}

// ---------------------------------------------------------------- task 8b-4: the exchange settings and the pack

/// A command as the owner: its reply.
async fn run(g: &Gate, command: &str, inputs: Value, key: &str) -> Reply {
    g.run_as(&who("owner"), command, &request(inputs), Some(key), false)
        .await
}

/// Refused by this rule, exit 2: the error, for its facts and words.
fn refused(reply: &Reply, rule: &str) -> ErrorBody {
    let e = reply
        .error_body()
        .cloned()
        .unwrap_or_else(|| panic!("expected a refusal: {reply:?}"));
    assert_eq!(e.code, ErrorCode::Refused, "{reply:?}");
    assert_eq!(reply.exit_code(), 2, "{reply:?}");
    assert_eq!(
        e.rule.as_ref().map(|r| r.id.as_str()),
        Some(rule),
        "{reply:?}"
    );
    e
}

/// The window's shape: a closed list, 7 to 30 days.
fn window_shape() -> String {
    let days: Vec<String> = (7..=30).map(|n| n.to_string()).collect();
    format!("choice:{}", days.join("|"))
}

/// The two exchange settings, defined by a pack of the test (no fashion pack), both from a date, with these defaults
/// (none: no default).
async fn exchange_settings(s: &Shop, window: Option<&str>, same_item: Option<&str>) {
    let default =
        |value: Option<&str>| value.map_or(String::new(), |v| format!("default = \"{v}\"\n"));
    let text = format!(
        "[pack]\ncode = \"ref-exchange\"\nkind = \"domain\"\nversion = \"1.0\"\npublisher = \"TensorQuay\"\n\n\
         [[settings]]\ncode = \"sales.exchange_window_days\"\nlabel = \"Days after a sale an exchange is taken\"\n\
         shape = \"{}\"\nfrom_a_date = true\n{}\n\
         [[settings]]\ncode = \"sales.exchange_same_item\"\nlabel = \"An exchange is for the same item\"\n\
         shape = \"flag\"\nfrom_a_date = true\n{}",
        window_shape(),
        default(window),
        default(same_item)
    );
    let inst = installer(&s.db).await;
    let outcome = install(&inst, &Manifest::parse(&text).unwrap(), false, None).await;
    assert!(matches!(outcome, Outcome::Installed { .. }), "{outcome:?}");
}

/// A setting's value from a day.
async fn set_from(s: &Shop, code: &str, value: &str, day: &str, key: &str) -> Reply {
    run(
        &s.g,
        "setting.set",
        json!({"code": code, "value": value, "valid_from": day}),
        key,
    )
    .await
}

/// The moment a sale of a day is recorded at: a past day's 10:00, or for today none (now), as a moment of today at a
/// fixed hour is in the future until that hour.
async fn moment(s: &Shop, day: &str) -> Option<String> {
    (day != day_before(s, 0).await).then(|| format!("{day}T10:00:00+08:00"))
}

/// A sale of one SKU at SHOP-BUGIS, paid by a way, at a moment (a day alone: as `moment` says); its number.
async fn sold_one(s: &Shop, sku: &str, price: &str, method: &str, at: &str, key: &str) -> String {
    let at = if at.contains('T') {
        Some(at.to_string())
    } else {
        moment(s, at).await
    };
    let mut inputs = json!({"location": "LOC-BUGIS", "lines": [line(sku, "1", price)],
                            "payments": [{"method": method, "amount": price}]});
    if let Some(at) = at {
        inputs["effective_at"] = json!(at);
    }
    let result = ok(&s.g, "sale.record", inputs, key).await;
    result["document"].as_str().unwrap().to_string()
}

/// An exchange of one unit of `back` from a sale for these lines, the difference paid by a way, at 10:00 on a past day
/// (none: now; never today at 10:00, which is in the future until then).
fn exchanging(
    of: &str,
    back: &str,
    lines: Vec<Value>,
    paid: (&str, &str),
    on: Option<&str>,
) -> Value {
    let mut inputs = json!({"of": of, "returns": [{"sku": back, "quantity": "1"}], "lines": lines,
                            "payments": [{"method": paid.0, "amount": paid.1}]});
    if let Some(day) = on {
        inputs["effective_at"] = json!(format!("{day}T10:00:00+08:00"));
    }
    inputs
}

async fn count_of(db: &TestDb, doc_type: &str) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.document where doc_type = $1")
        .bind(doc_type)
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// A document's money on one account, summed.
async fn on_account(db: &TestDb, number: &str, account: &str) -> i64 {
    sqlx::query_scalar(
        "select coalesce(sum(l.amount_minor), 0)::bigint from kernel.entry_line l \
           join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id \
           join kernel.document d on d.business_id = e.business_id and d.id = e.document_id \
           join kernel.account a on a.business_id = l.business_id and a.id = l.account_id \
          where d.number = $1 and a.code = $2 and e.kind = 'money'",
    )
    .bind(number)
    .bind(account)
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

#[tokio::test]
async fn no_window_unless_set() {
    let s = shop().await;
    let long_ago = day_before(&s, 60).await;
    // not defined: an exchange 60 days after its sale is taken, as 5c built it
    let s1 = sold_one(&s, "SHOE-38", "60.00", "cash", &long_ago, "s1").await;
    let taken = run(
        &s.g,
        "exchange.record",
        exchanging(
            &s1,
            "SHOE-38",
            vec![line("SHOE-39", "1", "65.00")],
            ("cash", "5.00"),
            None,
        ),
        "e1",
    )
    .await;
    assert!(taken.is_ok(), "{taken:?}");
    // defined with no default and never set: still no check (unset is not 0 days)
    exchange_settings(&s, None, None).await;
    let s2 = sold_one(&s, "SHOE-38", "60.00", "cash", &long_ago, "s2").await;
    let taken = run(
        &s.g,
        "exchange.record",
        exchanging(
            &s2,
            "SHOE-38",
            vec![line("SHOE-39", "1", "65.00")],
            ("cash", "5.00"),
            None,
        ),
        "e2",
    )
    .await;
    assert!(taken.is_ok(), "{taken:?}");
}

#[tokio::test]
async fn the_window_read_on_the_exchange_s_day() {
    let s = shop().await;
    exchange_settings(&s, None, None).await;
    let (today, yesterday, sold_on) = (
        day_before(&s, 0).await,
        day_before(&s, 1).await,
        day_before(&s, 10).await,
    );
    let set = set_from(&s, "sales.exchange_window_days", "7", &today, "w7").await;
    assert!(set.is_ok(), "{set:?}");
    // dated yesterday, before the window was set: no window then, taken (9 days)
    let s1 = sold_one(&s, "SHOE-38", "60.00", "cash", &sold_on, "s1").await;
    let taken = run(
        &s.g,
        "exchange.record",
        exchanging(
            &s1,
            "SHOE-38",
            vec![line("SHOE-39", "1", "65.00")],
            ("cash", "5.00"),
            Some(&yesterday),
        ),
        "e1",
    )
    .await;
    assert!(taken.is_ok(), "{taken:?}");
    // today, 10 days after its sale: the window is 7
    let s2 = sold_one(&s, "SHOE-38", "60.00", "cash", &sold_on, "s2").await;
    let e = refused(
        &run(
            &s.g,
            "exchange.record",
            exchanging(
                &s2,
                "SHOE-38",
                vec![line("SHOE-39", "1", "65.00")],
                ("cash", "5.00"),
                None,
            ),
            "e2",
        )
        .await,
        "exchange.window",
    );
    assert_eq!(
        (e.facts["days"].clone(), e.facts["window"].clone()),
        (json!(10), json!(7)),
        "{e:?}"
    );
}

#[tokio::test]
async fn another_item_unless_set() {
    let s = shop().await;
    let today = day_before(&s, 0).await;
    // not defined: a shoe for a bag is taken
    let s1 = sold_one(&s, "SHOE-38", "60.00", "cash", &today, "s1").await;
    let taken = run(
        &s.g,
        "exchange.record",
        exchanging(
            &s1,
            "SHOE-38",
            vec![line("BAG-1", "1", "20.00")],
            ("cash", "-40.00"),
            None,
        ),
        "e1",
    )
    .await;
    assert!(taken.is_ok(), "{taken:?}");
    // defined, true by default, set false from today: taken
    exchange_settings(&s, None, Some("true")).await;
    let set = set_from(&s, "sales.exchange_same_item", "false", &today, "same-off").await;
    assert!(set.is_ok(), "{set:?}");
    let s2 = sold_one(&s, "SHOE-38", "60.00", "cash", &today, "s2").await;
    let taken = run(
        &s.g,
        "exchange.record",
        exchanging(
            &s2,
            "SHOE-38",
            vec![line("BAG-1", "1", "20.00")],
            ("cash", "-40.00"),
            None,
        ),
        "e2",
    )
    .await;
    assert!(taken.is_ok(), "{taken:?}");
}

#[tokio::test]
async fn a_refusal_takes_no_number() {
    let s = shop().await;
    exchange_settings(&s, Some("7"), None).await;
    let s1 = sold_one(
        &s,
        "SHOE-38",
        "60.00",
        "cash",
        &day_before(&s, 10).await,
        "s1",
    )
    .await;
    // outside the window, its payment wrong too: refused for the window, before the kernel weighs the payment
    refused(
        &run(
            &s.g,
            "exchange.record",
            exchanging(
                &s1,
                "SHOE-38",
                vec![line("SHOE-39", "1", "65.00")],
                ("cash", "1.00"),
                None,
            ),
            "e0",
        )
        .await,
        "exchange.window",
    );
    assert_eq!(
        (
            count_of(&s.db, "refund").await,
            count_of(&s.db, "sale").await
        ),
        (0, 1),
        "no R-, no S-"
    );
    let s2 = sold_one(
        &s,
        "SHOE-38",
        "60.00",
        "cash",
        &day_before(&s, 0).await,
        "s2",
    )
    .await;
    let result = ok(
        &s.g,
        "exchange.record",
        exchanging(
            &s2,
            "SHOE-38",
            vec![line("SHOE-39", "1", "65.00")],
            ("cash", "5.00"),
            None,
        ),
        "e1",
    )
    .await;
    assert_eq!(
        (result["refund"].clone(), result["sale"].clone()),
        (json!("R-000001"), json!("S-000003")),
        "{result}"
    );
}

#[tokio::test]
async fn fsh_001_an_exchange_after_the_window() {
    let s = fashion_shop().await;
    let (today, yesterday, sold_on) = (
        day_before(&s, 0).await,
        day_before(&s, 1).await,
        day_before(&s, 15).await,
    );
    // sold at half past midnight: still the day before in UTC, so the days are the business's
    let s1 = sold_one(
        &s,
        "SHOE-38",
        "60.00",
        "cash",
        &format!("{sold_on}T00:30:00+08:00"),
        "s1",
    )
    .await;
    let taken = run(
        &s.g,
        "exchange.record",
        exchanging(
            &s1,
            "SHOE-38",
            vec![line("SHOE-39", "1", "65.00")],
            ("cash", "5.00"),
            Some(&yesterday),
        ),
        "e1",
    )
    .await;
    assert!(taken.is_ok(), "14 days: {taken:?}");
    let s2 = sold_one(&s, "SHOE-38", "60.00", "cash", &sold_on, "s2").await;
    let refunds = count_of(&s.db, "refund").await;
    let e = refused(
        &run(
            &s.g,
            "exchange.record",
            exchanging(
                &s2,
                "SHOE-38",
                vec![line("SHOE-39", "1", "65.00")],
                ("cash", "5.00"),
                None,
            ),
            "e2",
        )
        .await,
        "exchange.window",
    );
    assert_eq!(
        Value::Object(e.facts.clone()),
        json!({"sale": s2, "sold_on": sold_on, "exchanged_on": today, "days": 15, "window": 14}),
        "{e:?}"
    );
    assert!(
        e.message.contains(&format!(
            "{s2} was sold on {sold_on}, 15 days before this exchange: the window is 14 days"
        )) && e.message.contains("Record a refund instead"),
        "{}",
        e.message
    );
    assert_eq!(count_of(&s.db, "refund").await, refunds, "nothing written");
}

#[tokio::test]
async fn fsh_002_an_exchange_for_another_item() {
    let s = fashion_shop().await;
    let today = day_before(&s, 0).await;
    let s1 = sold_one(&s, "SHOE-38", "60.00", "cash", &today, "s1").await;
    let e = refused(
        &run(
            &s.g,
            "exchange.record",
            exchanging(
                &s1,
                "SHOE-38",
                vec![line("BAG-1", "1", "20.00")],
                ("cash", "-40.00"),
                None,
            ),
            "e1",
        )
        .await,
        "exchange.another-item",
    );
    assert_eq!(
        Value::Object(e.facts.clone()),
        json!({"given_back": ["SHOE"], "taken": "BAG"}),
        "{e:?}"
    );
    assert!(
        e.message
            .contains("an exchange is for the same item: BAG is not what was given back (SHOE)")
            && e.message.contains("Record a refund and a sale"),
        "{}",
        e.message
    );
    // every new line is the item given back, not one of them
    refused(
        &run(
            &s.g,
            "exchange.record",
            exchanging(
                &s1,
                "SHOE-38",
                vec![line("SHOE-39", "1", "65.00"), line("BAG-1", "1", "20.00")],
                ("cash", "25.00"),
                None,
            ),
            "e2",
        )
        .await,
        "exchange.another-item",
    );
    assert_eq!(count_of(&s.db, "refund").await, 0, "nothing written");
    // a refund and a sale instead
    ok(
        &s.g,
        "refund.record",
        json!({"of": s1, "lines": [{"sku": "SHOE-38", "quantity": "1"}], "restock": true,
               "payments": [{"method": "cash", "amount": "60.00"}]}),
        "r1",
    )
    .await;
    sold_one(&s, "BAG-1", "20.00", "cash", &today, "s2").await;
}

#[tokio::test]
async fn fsh_003_an_exchange_to_a_dearer_size() {
    let s = fashion_shop().await;
    let s1 = sold_one(
        &s,
        "SHOE-38",
        "60.00",
        "cash",
        &day_before(&s, 2).await,
        "s1",
    )
    .await;
    let result = ok(
        &s.g,
        "exchange.record",
        exchanging(
            &s1,
            "SHOE-38",
            vec![line("SHOE-39", "1", "65.00")],
            ("cash", "5.00"),
            None,
        ),
        "e1",
    )
    .await;
    let (r, n) = (
        result["refund"].as_str().unwrap().to_string(),
        result["sale"].as_str().unwrap().to_string(),
    );
    let cash = on_account(&s.db, &r, "CASH").await + on_account(&s.db, &n, "CASH").await;
    let gst = (
        on_account(&s.db, &r, "GST-OUTPUT").await,
        on_account(&s.db, &n, "GST-OUTPUT").await,
    );
    assert_eq!(cash, 500, "cash +5.00");
    assert_eq!(gst, (495, -537), "R- +4.95, S- -5.37");
    assert_eq!(gst.0 + gst.1, -42, "GST net -0.42");
}

#[tokio::test]
async fn fsh_004_an_exchange_to_a_cheaper_size() {
    let s = fashion_shop().await;
    let s1 = sold_one(
        &s,
        "SHOE-39",
        "65.00",
        "card",
        &day_before(&s, 2).await,
        "s1",
    )
    .await;
    let result = ok(
        &s.g,
        "exchange.record",
        exchanging(
            &s1,
            "SHOE-39",
            vec![line("SHOE-38", "1", "60.00")],
            ("card", "-5.00"),
            None,
        ),
        "e1",
    )
    .await;
    let (r, n) = (
        result["refund"].as_str().unwrap().to_string(),
        result["sale"].as_str().unwrap().to_string(),
    );
    let card =
        on_account(&s.db, &r, "CARD-CLEARING").await + on_account(&s.db, &n, "CARD-CLEARING").await;
    let gst = on_account(&s.db, &r, "GST-OUTPUT").await + on_account(&s.db, &n, "GST-OUTPUT").await;
    assert_eq!((card, gst), (-500, 42), "card -5.00, GST net +0.42");
}

#[tokio::test]
async fn fsh_006_the_pack_removed_while_items_hold_a_season() {
    // three items with a season: refused, in the words of 8b-3
    let s = fashion_shop().await;
    let inst = installer(&s.db).await;
    let outcome = format!("{:?}", remove(&inst, "fashion-retail", None).await);
    assert!(
        outcome.contains("field [item.season]: it holds values in 3 items"),
        "{outcome}"
    );
    // none: removed, with its settings, measures and reports
    let mut packs = PACKS[..5].to_vec();
    packs.push(FASHION);
    let db = business(&packs).await;
    let inst = installer(&db).await;
    let outcome = remove(&inst, "fashion-retail", None).await;
    assert!(matches!(outcome, Outcome::Removed { .. }), "{outcome:?}");
    let left: (i64, i64, i64) = sqlx::query_as(
        "select (select count(*) from control.setting_def where code like 'sales.exchange%'), \
                (select count(*) from control.pack_object where pack_code = 'fashion-retail' \
                                                             and retired_event_id is null), \
                (select count(*) from control.pack_object where pack_code = 'fashion-retail' \
                                                             and object_kind in ('measure', 'report'))",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!((left.0, left.1), (0, 0), "{left:?}");
    assert!(
        left.2 >= 6,
        "its measures and reports were the pack's: {left:?}"
    );
}

#[tokio::test]
async fn fsh_008_the_window_30_from_1_march() {
    let s = fashion_shop().await;
    let today = day_before(&s, 0).await;
    let set = set_from(&s, "sales.exchange_window_days", "30", &today, "w30").await;
    assert!(set.is_ok(), "{set:?}");
    // from the day it is set: 15 days taken
    let s1 = sold_one(
        &s,
        "SHOE-38",
        "60.00",
        "cash",
        &day_before(&s, 15).await,
        "s1",
    )
    .await;
    let taken = run(
        &s.g,
        "exchange.record",
        exchanging(
            &s1,
            "SHOE-38",
            vec![line("SHOE-39", "1", "65.00")],
            ("cash", "5.00"),
            None,
        ),
        "e1",
    )
    .await;
    assert!(taken.is_ok(), "{taken:?}");
    // dated the day before, recorded after: the window was 14 then
    let s2 = sold_one(
        &s,
        "SHOE-38",
        "60.00",
        "cash",
        &day_before(&s, 26).await,
        "s2",
    )
    .await;
    let e = refused(
        &run(
            &s.g,
            "exchange.record",
            exchanging(
                &s2,
                "SHOE-38",
                vec![line("SHOE-39", "1", "65.00")],
                ("cash", "5.00"),
                Some(&day_before(&s, 1).await),
            ),
            "e2",
        )
        .await,
        "exchange.window",
    );
    assert_eq!(
        (e.facts["days"].clone(), e.facts["window"].clone()),
        (json!(25), json!(14)),
        "{e:?}"
    );
}

#[tokio::test]
async fn the_window_s_bounds() {
    let s = fashion_shop().await;
    let today = day_before(&s, 0).await;
    for (value, key) in [("6", "w6"), ("45", "w45")] {
        let reply = set_from(&s, "sales.exchange_window_days", value, &today, key).await;
        let e = reply
            .error_body()
            .cloned()
            .unwrap_or_else(|| panic!("{value}: {reply:?}"));
        assert_eq!(e.code, ErrorCode::Invalid, "{reply:?}");
        assert!(
            e.message.contains("7, 8, 9")
                && e.message.contains("29, 30")
                && e.message.contains(value),
            "{}",
            e.message
        );
    }
    let taken = set_from(&s, "sales.exchange_window_days", "30", &today, "w30").await;
    assert!(taken.is_ok(), "{taken:?}");
}

#[tokio::test]
async fn the_pack_s_measures_answer() {
    let s = fashion_shop().await;
    sold(&s).await;
    let month: String = day_before(&s, 0).await[..7].to_string();
    let got = answer(
        &s,
        "owner",
        json!({"measures": ["units_sold", "units_received", "sell_through", "weeks_of_cover"],
               "group_by": ["item.season"], "period": month}),
    )
    .await;
    let by_season: Vec<(Value, Value, Value, Value, Value)> = got["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{got}"))
        .iter()
        .map(|row| {
            (
                row["item.season"].clone(),
                row["units_sold"].clone(),
                row["units_received"].clone(),
                row["sell_through"].clone(),
                row["weeks_of_cover"].clone(),
            )
        })
        .collect();
    // received today: 60 shoes (AW27), 40 bags and scarves (core); sold 4 shoes and 1 bag
    assert_eq!(
        by_season,
        vec![
            (
                json!("AW27"),
                json!("4.0000"),
                json!("60.0000"),
                json!("0.0667"),
                json!("56.0")
            ),
            (
                json!("core"),
                json!("1.0000"),
                json!("40.0000"),
                json!("0.0250"),
                json!("156.0")
            ),
        ],
        "{got}"
    );
    // a season with nothing: both empty, each with its note
    let got = answer(
        &s,
        "owner",
        json!({"measures": ["sell_through", "weeks_of_cover"], "where": "item.season = SS27", "period": month}),
    )
    .await;
    assert_eq!(
        got["notes"],
        json!([{"measure": "sell_through", "rows": 1, "why": "No stock in the period"},
               {"measure": "weeks_of_cover", "rows": 1, "why": "No sales in 4 weeks"}]),
        "{got}"
    );
    // the starter reports run
    for code in [
        "sell-through-by-season",
        "sell-through-by-size",
        "units-sold-by-size",
    ] {
        let reply =
            s.g.read_as(
                &who("owner"),
                "report.run",
                json!({"code": code}).as_object().unwrap(),
            )
            .await;
        assert!(reply.is_ok(), "{code}: {reply:?}");
    }
}

#[tokio::test]
async fn the_pack_installs_and_goes() {
    // every object the pack's, by kind
    let mut packs = PACKS[..5].to_vec();
    packs.push(FASHION);
    let db = business(&packs).await;
    let kinds: Vec<(String, i64)> = sqlx::query_as(
        "select object_kind, count(*) from control.pack_object where pack_code = 'fashion-retail' \
          group by object_kind order by object_kind",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    let kinds: Vec<(&str, i64)> = kinds.iter().map(|(k, n)| (k.as_str(), *n)).collect();
    assert_eq!(
        kinds,
        vec![("field", 5), ("measure", 7), ("report", 3), ("setting", 2)],
        "3 measures and 4 business measures, both of the kind measure"
    );
    let defaults: Vec<(String, Option<String>, bool, String)> = sqlx::query_as(
        "select code, default_value, from_a_date, shape from control.setting_def \
          where code like 'sales.exchange%' order by code",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        defaults,
        vec![
            (
                "sales.exchange_same_item".into(),
                Some("true".into()),
                true,
                "flag".into()
            ),
            (
                "sales.exchange_window_days".into(),
                Some("14".into()),
                true,
                window_shape()
            ),
        ]
    );
    // removal refused while the business has set the window
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let today: String =
        sqlx::query_scalar("select ((now() at time zone 'Asia/Singapore')::date)::text")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    ok(
        &g,
        "setting.set",
        json!({"code": "sales.exchange_window_days", "value": "21", "valid_from": today}),
        "w21",
    )
    .await;
    let inst = installer(&db).await;
    let outcome = format!("{:?}", remove(&inst, "fashion-retail", None).await);
    assert!(
        outcome
            .contains("setting [sales.exchange_window_days]: the business has set its own value"),
        "{outcome}"
    );
    // requires the sales pack: refused at the plan without it
    let bare = business(&[
        "reference/ref-stock-country-1.0.toml",
        "reference/ref-sales-country-1.0.toml",
        "domain/stock-1.1.toml",
    ])
    .await;
    let inst = installer(&bare).await;
    let outcome = install(
        &inst,
        &Manifest::parse(&pack_text(FASHION)).unwrap(),
        false,
        None,
    )
    .await;
    assert!(
        matches!(&outcome, Outcome::Refused(lines) if lines.iter().any(|l| l.contains("sales"))),
        "{outcome:?}"
    );
}

/// The newest version of a pack there is, so that this reads what a shop is given today.
fn newest(pack: &str) -> String {
    let (kind, code) = pack.split_once('/').unwrap();
    let folder = format!("{}/../../packs/{kind}", env!("CARGO_MANIFEST_DIR"));
    let version = std::fs::read_dir(folder)
        .unwrap()
        .filter_map(|file| {
            let name = file.unwrap().file_name().into_string().unwrap();
            let version = name
                .strip_prefix(&format!("{code}-"))?
                .strip_suffix(".toml")?
                .to_string();
            let mut parts = version.split('.').map(|part| part.parse::<u32>().ok());
            Some((parts.next()??, parts.next()??))
        })
        .max()
        .unwrap_or_else(|| panic!("there is no pack {pack}"));
    format!("{pack}-{}.{}.toml", version.0, version.1)
}

/// The shop with the newest of our own packs, and a day's work in it: two pairs of 38 sold, and every bag of one shop.
async fn a_shop_of_today() -> Shop {
    let packs: Vec<String> = [
        "domain/stock",
        "domain/sales",
        "domain/customers",
        "trade/fashion-retail",
        "trade/online-seller",
    ]
    .into_iter()
    .map(newest)
    .collect();
    let mut all = PACKS[..2].to_vec();
    all.extend(packs.iter().map(String::as_str));
    let s = shop_with(&all).await;
    sale(
        &s,
        "LOC-BUGIS",
        vec![line("SHOE-38", "2", "59.00")],
        "118.00",
        None,
        "today-shoe",
    )
    .await;
    sale(
        &s,
        "LOC-BUGIS",
        vec![line("BAG-1", "10", "59.00")],
        "590.00",
        None,
        "today-bag",
    )
    .await;
    s
}

async fn read_by(s: &Shop, actor: &str, read: &str, inputs: Value) -> Reply {
    s.g.read_as(&who(actor), read, inputs.as_object().unwrap())
        .await
}

async fn answered(s: &Shop, read: &str, inputs: Value) -> Value {
    let reply = read_by(s, "owner", read, inputs.clone()).await;
    assert!(reply.is_ok(), "{read} {inputs}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// The fonts of the tests' pages.
fn fonts() -> ledger_services::exports::pdf::Fonts {
    ledger_services::exports::pdf::Fonts::new(
        ["LedgerTestSans-Regular.ttf", "LedgerTestCJK-Regular.otf"]
            .into_iter()
            .map(|file| {
                let path = format!(
                    "{}/../ledger-services/tests/fixtures/fonts/{file}",
                    env!("CARGO_MANIFEST_DIR")
                );
                (file.to_string(), std::fs::read(path).unwrap())
            })
            .collect(),
    )
    .unwrap()
}

/// A file of rows has no place for a line about them, so the reply beside it says when its figures may be wrong (RPT-027).
#[tokio::test]
async fn a_file_of_doubtful_figures_comes_with_a_word() {
    let s = a_shop_of_today().await;
    let inputs = json!({"code": "stock-on-hand", "format": "csv", "period": "2083-01"});
    let mut said = Vec::new();
    for outcome in ["{\"count\": 0}", "{\"count\": 2}"] {
        sqlx::query(
            "insert into control.job_run (business_id, kind, worker, finished_at, status, outcome) \
             select id, 'reconcile', 'night', now(), 'done', $1::jsonb from foundation.business",
        )
        .bind(outcome)
        .execute(&s.db.owner)
        .await
        .unwrap();
        let reply =
            ledger_services::exports::report(&s.g, &who("owner"), inputs.as_object().unwrap())
                .await;
        let answer = reply
            .result_value()
            .unwrap_or_else(|| panic!("{reply:?}"))
            .clone();
        assert!(answer["file"].is_object(), "{answer}");
        said.push(answer["doubt"].as_str().unwrap_or_default().to_string());
    }
    assert_eq!(said[0], "");
    assert!(
        said[1].ends_with("found 2 differences in the whole business"),
        "{said:?}"
    );
}

/// Every report of every pack of ours is a page for a person (M8): no program's name over a column or in the lines above, no
/// place that is none, no zeros after a whole number. Red on main for each of them.
#[tokio::test]
async fn every_report_of_every_pack_is_a_page_for_a_person() {
    let s = a_shop_of_today().await;
    let fonts = fonts();
    let status = answered(&s, "status.get", json!({})).await;
    let reports = answered(&s, "report.list", json!({})).await;
    let codes: Vec<String> = reports["reports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|report| report["code"].as_str().unwrap().to_string())
        .collect();
    assert!(codes.len() >= 5, "the packs' reports are there: {codes:?}");
    let mut faults = Vec::new();
    for code in &codes {
        let answer = answered(&s, "report.render", json!({"code": code, "format": "pdf"})).await;
        assert!(
            answer["row_count"].as_u64().unwrap() > 0,
            "{code} has rows: {answer}"
        );
        if code == "stock-on-hand" {
            // what sold out long ago is no line of it
            assert_eq!(answer["period"]["asked"], "last:90d", "{answer}");
        }
        let page = ledger_services::exports::page::page(&fonts, &status, &answer).unwrap();
        let file =
            String::from_utf8(ledger_services::exports::report_csv(&answer).unwrap()).unwrap();
        let mut said = read_back::text_of(&page);
        said.push(file.lines().next().unwrap().to_string());
        for text in said {
            for program in [
                "_",
                ".0000",
                "BND-",
                "variant.",
                "item.",
                "party.",
                "2000-01-01",
                "+08:00",
            ] {
                if text.contains(program) {
                    faults.push(format!("{code}: {program:?} in {text:?}"));
                }
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// What a new shop begins with (`stock open`) is there to sell (M8): 3 on the first day, 2 sold, none received. Counted neither
/// as received nor as there before, it left the whole first season without a sell-through.
#[tokio::test]
async fn the_stock_of_the_first_day_is_there_to_sell() {
    let s = a_shop_of_today().await;
    for (code, inputs) in [
        (
            "BND-OPENING",
            json!({"code": "BND-OPENING", "name": "Before the ledger", "kind": "boundary", "allow_negative": true}),
        ),
        (
            "OPENING",
            json!({"code": "OPENING", "name": "Opening balance", "kind": "money", "currency": "SGD",
                   "allow_negative": true}),
        ),
    ] {
        ok(&s.g, "account.add", inputs, &format!("open-{code}")).await;
    }
    ok(
        &s.g,
        "item.add",
        json!({"code": "BOOT", "name": "Boot", "kind": "good", "season": "SS27",
               "variants": [{"sku": "BOOT-37", "attributes": {"size": "37", "colour": "black"}}]}),
        "open-boot",
    )
    .await;
    ok(
        &s.g,
        "stock.open",
        json!({"lines": [{"location": "LOC-BUGIS", "sku": "BOOT-37", "quantity": "3", "unit_cost": "46.00"}]}),
        "open-stock",
    )
    .await;
    sale(
        &s,
        "LOC-BUGIS",
        vec![line("BOOT-37", "2", "109.00")],
        "218.00",
        None,
        "open-sale",
    )
    .await;
    let number = |value: &Value| value.as_str().and_then(|text| text.parse::<f64>().ok());
    for (code, by, whose) in [
        ("sell-through-by-size", "item_code", "BOOT"),
        ("sell-through-by-season", "item.season", "SS27"),
    ] {
        let answer = answered(&s, "report.run", json!({"code": code})).await;
        let row = answer["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row[by] == whose)
            .unwrap_or_else(|| panic!("{code}: no row of {whose}: {answer}"));
        assert_eq!(
            (
                number(&row["units_sold"]),
                number(&row["units_there"]),
                number(&row["sell_through"])
            ),
            (Some(2.0), Some(3.0), Some(0.6667)),
            "{code}: {answer}"
        );
    }
    // what a supplier brought counts as well: 20 pairs of 38 received, 2 sold
    let answer = answered(&s, "report.run", json!({"code": "sell-through-by-size"})).await;
    let shoe = answer["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["item_code"] == "SHOE" && row["variant.size"] == "38")
        .unwrap_or_else(|| panic!("{answer}"));
    assert_eq!(
        (number(&shoe["units_there"]), number(&shoe["sell_through"])),
        (Some(20.0), Some(0.1)),
        "{answer}"
    );
}

/// A customer's name is personal data: a report has the code, whoever asks and whatever they may see (M8).
#[tokio::test]
async fn a_customers_name_is_never_on_a_report() {
    let s = a_shop_of_today().await;
    ok(
        &s.g,
        "party.add",
        json!({"code": "P-NAMED", "kind": "person", "name": "Amelia Tan", "roles": ["customer"]}),
        "named",
    )
    .await;
    for subject in ["amount_total", "bought_qty"] {
        let answer = answered(
            &s,
            "report.query",
            json!({"measures": [subject], "group_by": ["party"], "where": "party = P-NAMED"}),
        )
        .await;
        assert!(!answer.to_string().contains("Amelia"), "{answer}");
        assert!(answer["names"]["party"].is_null(), "{answer}");
        assert_eq!(
            answer["heads"]["party"]["label"], "Customer (code)",
            "{answer}"
        );
    }
}

/// A report is read with `journal-read`, the lists of accounts, items and units with `master-data-read` (M8): who holds the first
/// alone has the codes, of the rows and of the filters, and the names once they may read the lists. Without the word of a field of a class they don't hold: that the shoe is slim.
#[tokio::test]
async fn names_are_for_who_may_read_the_list() {
    let s = a_shop_of_today().await;
    let question = json!({"measures": ["quantity_total"], "group_by": ["item", "item_code", "unit"],
                          "where": "account = LOC-BUGIS"});
    let clerk = async || {
        let reply = read_by(&s, "clerk", "report.query", question.clone()).await;
        assert!(reply.is_ok(), "{reply:?}");
        reply.result_value().unwrap().clone()
    };
    let list = async || {
        read_by(&s, "clerk", "record.list", json!({"type": "item"}))
            .await
            .is_ok()
    };
    assert!(!list().await, "the clerk may not read the list");
    let without = clerk().await;
    assert!(without["row_count"].as_u64().unwrap() > 0, "{without}");
    assert_eq!(without["names"], json!({}), "{without}");
    ok(
        &s.g,
        "permission.set",
        json!({"role": "clerk", "resource": "read:record.list", "scope": "all"}),
        "clerk-items",
    )
    .await;
    assert!(list().await);
    let items = clerk().await;
    assert_eq!(
        items["names"]["item"]["SHOE-38"], "Shoe, black, 38",
        "{items}"
    );
    assert_eq!(items["names"]["item_code"]["SHOE"], "Shoe", "{items}");
    for other in ["account", "unit"] {
        assert!(items["names"][other].is_null(), "{other}: {items}");
    }
    ok(
        &s.g,
        "permission.set",
        json!({"role": "clerk", "resource": "group:master-data-read", "scope": "all"}),
        "clerk-lists",
    )
    .await;
    let with = clerk().await;
    assert_eq!(with["names"]["unit"]["SHOP-BUGIS"], "SHOP-BUGIS", "{with}");
    assert_eq!(with["names"]["account"]["LOC-BUGIS"], "LOC-BUGIS", "{with}");
}

/// Who sees one shop is not told what a place of another is called, as the list of accounts doesn't tell them (M8).
#[tokio::test]
async fn a_place_out_of_reach_has_no_name() {
    let s = a_shop_of_today().await;
    ok(
        &s.g,
        "role.add",
        json!({"code": "one-shop", "name": "One shop", "for_kind": "person"}),
        "r-one",
    )
    .await;
    for resource in ["group:journal-read", "group:master-data-read"] {
        ok(
            &s.g,
            "permission.set",
            json!({"role": "one-shop", "resource": resource, "scope": "unit"}),
            &format!("one-{resource}"),
        )
        .await;
    }
    ok(
        &s.g,
        "actor.add",
        json!({"code": "bea", "kind": "person"}),
        "a-bea",
    )
    .await;
    ok(
        &s.g,
        "role.grant",
        json!({"actor": "bea", "role": "one-shop", "units": ["SHOP-BUGIS"]}),
        "g-bea",
    )
    .await;
    let reply = read_by(
        &s,
        "bea",
        "report.query",
        json!({"measures": ["quantity_total"], "where": "account in LOC-BUGIS, LOC-ORCHARD"}),
    )
    .await;
    assert!(reply.is_ok(), "{reply:?}");
    let answer = reply.result_value().unwrap();
    assert_eq!(
        answer["names"]["account"],
        json!({"LOC-BUGIS": "LOC-BUGIS"}),
        "{answer}"
    );
}

/// The name is the one the item has now (M8), as the list of items has it.
#[tokio::test]
async fn an_item_named_anew_has_its_new_name() {
    let s = a_shop_of_today().await;
    ok(
        &s.g,
        "item.update",
        json!({"code": "SHOE", "name": "City shoe"}),
        "renamed",
    )
    .await;
    let answer = answered(
        &s,
        "report.query",
        json!({"measures": ["quantity_total"], "group_by": ["item", "item_code"]}),
    )
    .await;
    assert_eq!(
        answer["names"]["item"]["SHOE-38"], "City shoe, black, slim, 38",
        "{answer}"
    );
    assert_eq!(
        answer["names"]["item_code"]["SHOE"], "City shoe",
        "{answer}"
    );
}

/// The core's words are the core's (M8): no command of a business gives one of its measures another.
#[tokio::test]
async fn a_business_does_not_change_the_core_s_words() {
    let s = a_shop_of_today().await;
    let refused =
        s.g.run_as(
            &who("owner"),
            "measure.define",
            &request(json!({"code": "amount_total", "expression": "amount_in", "label": "Mine"})),
            Some("core-word"),
            false,
        )
        .await;
    assert!(!refused.is_ok(), "{refused:?}");
    let answer = answered(&s, "report.query", json!({"measures": ["amount_total"]})).await;
    assert_eq!(
        answer["heads"]["amount_total"]["label"], "Amount",
        "{answer}"
    );
}

/// A share worked out in percent already would stand on the page a hundredfold (M8): it is said when it is defined.
#[tokio::test]
async fn a_percentage_of_a_percentage_is_warned_of() {
    let s = a_shop_of_today().await;
    for (n, (expression, warned)) in [
        ("100 * units_sold / on_hand_start", true),
        ("units_sold / on_hand_start*100", true),
        ("units_sold / on_hand_start", false),
    ]
    .into_iter()
    .enumerate()
    {
        let reply = s
            .g
            .run_as(
                &who("owner"),
                "measure.define",
                &request(json!({"code": format!("share_{n}"), "expression": expression, "unit": "percent"})),
                Some(&format!("share-{n}")),
                false,
            )
            .await;
        assert!(reply.is_ok(), "{reply:?}");
        assert_eq!(
            format!("{reply:?}").contains("measure.percent-of-a-share"),
            warned,
            "{expression}: {reply:?}"
        );
    }
}

/// What a code is of is the subject's: in the journal `item` is an article, in a customer's purchases a style (M8).
#[tokio::test]
async fn an_item_has_its_name_in_the_journal_and_in_the_purchases() {
    let s = a_shop_of_today().await;
    let journal = answered(
        &s,
        "report.query",
        json!({"measures": ["quantity_total"], "group_by": ["item", "item_code"]}),
    )
    .await;
    assert_eq!(
        journal["names"]["item"]["SHOE-38"], "Shoe, black, slim, 38",
        "{journal}"
    );
    assert_eq!(journal["names"]["item_code"]["SHOE"], "Shoe", "{journal}");
    let bought = answered(
        &s,
        "report.query",
        json!({"measures": ["bought_qty"], "group_by": ["item", "sku"]}),
    )
    .await;
    assert_eq!(bought["names"]["item"]["SHOE"], "Shoe", "{bought}");
    assert_eq!(
        bought["names"]["sku"]["SHOE-38"], "Shoe, black, slim, 38",
        "{bought}"
    );
}

/// A measure the business defined itself (M8): a head from its code, its own label once it has one, and no new version for a
/// word alone. A label is one line, and no two measures of a subject have the same.
#[tokio::test]
async fn a_measure_of_the_business_with_and_without_a_label() {
    let s = a_shop_of_today().await;
    let define = async |more: Value, key: &str| {
        let mut inputs =
            json!({"code": "sold_share", "expression": "units_sold / on_hand_start", "places": 4});
        inputs
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        s.g.run_as(
            &who("owner"),
            "measure.define",
            &request(inputs),
            Some(key),
            false,
        )
        .await
    };
    let head = async || {
        let answer = answered(
            &s,
            "report.query",
            json!({"measures": ["sold_share"], "period": "this-month"}),
        )
        .await;
        (
            answer["heads"]["sold_share"].clone(),
            answer["measures"][0]["version"].clone(),
        )
    };
    assert!(define(json!({}), "m1").await.is_ok());
    assert_eq!(
        head().await,
        (json!({"label": "Sold share", "unit": null}), json!(1))
    );
    let named = define(json!({"label": "Share sold", "unit": "percent"}), "m2").await;
    assert!(named.is_ok(), "{named:?}");
    assert_eq!(
        head().await,
        (json!({"label": "Share sold", "unit": "percent"}), json!(1))
    );
    // another definition is another version, and keeps the words it had
    let other = define(json!({"places": 3}), "m3").await;
    assert!(other.is_ok(), "{other:?}");
    assert_eq!(
        head().await,
        (json!({"label": "Share sold", "unit": "percent"}), json!(2))
    );
    for (more, why, key) in [
        (json!({"label": "in STOCK"}), "is called", "m4"),
        (json!({"label": "Two\nlines"}), "one line", "m5"),
        (json!({"label": "x".repeat(41)}), "at most 40", "m6"),
    ] {
        let refused = define(more.clone(), key).await;
        let message = refused
            .error_body()
            .map(|e| e.message.clone())
            .unwrap_or_default();
        assert!(
            !refused.is_ok() && message.contains(why),
            "{more}: {refused:?}"
        );
    }
    assert_eq!(head().await.0["label"], "Share sold");
}

/// "Today" is the business's own day (M8): for a shop on the other side of the date line `last:1d` is another day than the
/// server's. One of these two zones is on another day than UTC at every hour, so the test says the same whenever it runs.
#[tokio::test]
async fn today_is_the_business_s_own_day() {
    let s = a_shop_of_today().await;
    for zone in ["Pacific/Kiritimati", "Pacific/Pago_Pago"] {
        sqlx::query("update foundation.business set time_zone = $1")
            .bind(zone)
            .execute(&s.db.owner)
            .await
            .unwrap();
        let day = async || -> String {
            sqlx::query_scalar("select ((now() at time zone $1)::date)::text")
                .bind(zone)
                .fetch_one(&s.db.owner)
                .await
                .unwrap()
        };
        // asked on both sides, as midnight may fall between them
        let before = day().await;
        let answer = answered(
            &s,
            "report.query",
            json!({"measures": ["quantity_total"], "period": "last:1d"}),
        )
        .await;
        let after = day().await;
        let said = &answer["period"];
        assert_eq!(said["from"], said["to"], "{said}");
        assert!(
            said["to"] == before.as_str() || said["to"] == after.as_str(),
            "{zone}: {before}, {after}: {said}"
        );
    }
}

/// What is booked for a day to come counts up to the last day that is asked (M8): so a page never says that it goes to today. Rent
/// dated three days ahead is in a period that runs a day longer, and not in one that ends before it.
#[tokio::test]
async fn a_page_says_the_last_day_it_counts() {
    let s = a_shop_of_today().await;
    let fonts = fonts();
    let status = answered(&s, "status.get", json!({})).await;
    let day = async |ahead: i32| -> String {
        sqlx::query_scalar("select ((now() at time zone 'Asia/Singapore')::date + $1)::text")
            .bind(ahead)
            .fetch_one(&s.db.owner)
            .await
            .unwrap()
    };
    for (code, kind) in [("RENT", "money"), ("TILL-2", "money")] {
        let account = json!({"code": code, "name": code, "kind": kind, "currency": "SGD", "allow_negative": true});
        ok(&s.g, "account.add", account, code).await;
    }
    let ahead = day(3).await;
    let rent = json!({"kind": "money", "effective_at": format!("{ahead}T10:00:00+08:00"),
                      "lines": [{"account": "TILL-2", "amount_minor": -90000, "currency": "SGD"}, {"account": "RENT", "amount_minor": 90000, "currency": "SGD"}]});
    ok(&s.g, "journal.post", rent, "rent").await;
    let asked = async |from: String, to: String| {
        let question = json!({"measures": ["amount_total"], "group_by": ["account"], "where": "account = RENT",
                              "period": format!("{from}..{to}"), "format": "pdf"});
        let answer = answered(&s, "report.render", question).await;
        // the books begin today, so its first day says nothing: the last one is the day that was asked
        let page = ledger_services::exports::page::page(&fonts, &status, &answer).unwrap();
        let text = read_back::text_of(&page);
        let last: String = sqlx::query_scalar("select to_char($1::date, 'FMDD FMMonth YYYY')")
            .bind(&to)
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
        assert!(text.contains(&format!("All days up to {last}")), "{text:?}");
        answer["row_count"].as_u64().unwrap()
    };
    let until = day(4).await;
    assert_eq!(
        asked(day(-1).await, until).await,
        1,
        "the rent of three days from now is in it"
    );
    let until = day(2).await;
    assert_eq!(
        asked(day(-1).await, until).await,
        0,
        "behind the last day asked it isn't"
    );
}

/// A report the business saved itself under a pack's code is its own (M8): an upgrade that brings a new one keeps it, says so by its
/// name, and says how to take the pack's. What it says is the command that does it. A pack that goes leaves it too.
#[tokio::test]
async fn an_upgrade_keeps_a_report_of_the_business_s_own() {
    let db = business(&[PACKS[0], PACKS[1], "domain/stock-1.3.toml"]).await;
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let mine = json!({"code": "stock-on-hand", "name": "The Bugis shelf", "measures": ["on_hand_end"], "group_by": ["item"],
                      "where": "account = LOC-BUGIS", "period": "last-month"});
    ok(&g, "report.save", mine, "mine").await;
    let live = async || -> (Option<String>, String, Value) {
        sqlx::query_as(
            "select name, origin, question from control.saved_report where code = 'stock-on-hand' and retired_event_id is null",
        )
        .fetch_one(&db.owner)
        .await
        .unwrap()
    };
    let was = live().await;
    let newer = Manifest::parse(&pack_text(&newest("domain/stock"))).unwrap();
    let inst = installer(&db).await;
    let outcome = upgrade(&inst, &newer, false, None).await;
    let Outcome::Upgraded { kept, .. } = &outcome else {
        panic!("{outcome:?}")
    };
    let said = kept
        .iter()
        .find(|line| line.contains("stock-on-hand"))
        .unwrap_or_else(|| panic!("{kept:?}"));
    assert!(
        said.contains("your own \"The Bugis shelf\" is kept")
            && said.contains("the pack's new one is not installed"),
        "{said}"
    );
    assert_eq!(live().await, was);
    // the command it gives is the pack's report, whole
    let command = said.split_once("tql report save ").unwrap().1;
    for part in [
        "--code stock-on-hand",
        "--measures on_hand_end",
        "--group-by account,item",
        "--period last:90d",
        "--heads 'account = Place'",
    ] {
        assert!(command.contains(part), "{part}: {command}");
    }
    let outcome = remove(&inst, "stock", None).await;
    assert!(matches!(outcome, Outcome::Removed { .. }), "{outcome:?}");
    assert_eq!(live().await, was, "it was never the pack's");
}

/// A measure the business defined under a name the pack brings (M8): the pack's others are worked out with it, so the upgrade stops
/// before its first step, and says what to do.
#[tokio::test]
async fn an_upgrade_stops_at_a_measure_of_the_business_s_own_before_it_begins() {
    let mut packs = PACKS[..5].to_vec();
    packs.push("trade/fashion-retail-1.0.toml");
    let db = business(&packs).await;
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let mine = json!({"code": "units_there", "expression": "quantity_total + 1"});
    ok(&g, "measure.define", mine, "mine").await;
    let events = async || -> i64 {
        sqlx::query_scalar("select count(*) from kernel.event")
            .fetch_one(&db.owner)
            .await
            .unwrap()
    };
    let before = events().await;
    let newer = Manifest::parse(&pack_text(&newest("trade/fashion-retail"))).unwrap();
    let inst = installer(&db).await;
    let outcome = upgrade(&inst, &newer, false, None).await;
    let Outcome::Refused(lines) = &outcome else {
        panic!("{outcome:?}")
    };
    assert!(
        lines
            .iter()
            .any(|line| line.contains("units_there") && line.contains("tql measure retire")),
        "{lines:?}"
    );
    assert_eq!(events().await, before, "nothing was begun");
    ok(&g, "measure.retire", json!({"code": "units_there"}), "gone").await;
    let outcome = upgrade(&inst, &newer, false, None).await;
    assert!(matches!(outcome, Outcome::Upgraded { .. }), "{outcome:?}");
}

/// The words of a measure go with what it means (M8): a share has four places unless it is given others, or 99.6 % would be kept as
/// 1.00; and one that means something else has no unit until it is given one, or 5 pieces would read as 500 %.
#[tokio::test]
async fn a_unit_goes_with_the_meaning() {
    let s = a_shop_of_today().await;
    let define = async |inputs: Value, key: &str| {
        ok(&s.g, "measure.define", inputs, key).await;
        let live: (i16, Option<String>) = sqlx::query_as(
            "select places::smallint, unit from control.report_measure where code = 'mine' and retired_event_id is null",
        )
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
        live
    };
    let share = "quantity_in / (quantity_in + quantity_out)";
    let percent = Some("percent".to_string());
    assert_eq!(
        define(
            json!({"code": "mine", "expression": share, "unit": "percent"}),
            "1"
        )
        .await,
        (4, percent.clone())
    );
    assert_eq!(
        define(
            json!({"code": "mine", "expression": share, "label": "In"}),
            "2"
        )
        .await,
        (4, percent.clone()),
        "another label alone changes neither"
    );
    assert_eq!(
        define(
            json!({"code": "mine", "expression": "quantity_in - quantity_out"}),
            "3"
        )
        .await,
        (2, None),
        "another meaning, and no unit was given"
    );
    assert_eq!(
        define(
            json!({"code": "mine", "expression": share, "unit": "percent", "places": 1}),
            "4"
        )
        .await,
        (1, percent)
    );
}

/// Goods by the metre (M8): three shelves with half a metre each are a metre and a half, line by line and together.
#[tokio::test]
async fn half_a_metre_is_not_rounded_away() {
    let s = a_shop_of_today().await;
    let cloth = json!({"code": "CLOTH", "name": "Linen", "kind": "good", "variants": [{"sku": "CLOTH-1"}, {"sku": "CLOTH-2"}, {"sku": "CLOTH-3"}]});
    ok(&s.g, "item.add", cloth, "cloth").await;
    let lines: Vec<Value> = ["CLOTH-1", "CLOTH-2", "CLOTH-3"]
        .iter()
        .map(|sku| json!({"sku": sku, "quantity": "0.5", "unit_cost": "8.00"}))
        .collect();
    let goods = json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY", "lines": lines});
    ok(&s.g, "stock.receive", goods, "metres").await;
    let answer = answered(&s, "report.run", json!({"code": "stock-on-hand"})).await;
    let there: Vec<&str> = answer["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["item"].as_str().unwrap().starts_with("CLOTH"))
        .map(|row| row["on_hand_end"].as_str().unwrap())
        .collect();
    assert_eq!(there, ["0.5000"; 3], "{answer}");
    let sum = answer["sums"][0]["values"]["on_hand_end"].as_str().unwrap();
    assert!(sum.ends_with(".5000"), "{sum}");
}
