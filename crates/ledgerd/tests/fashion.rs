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
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;

use ledger_api::{CommandRequest, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install, remove};
use serde_json::{Map, Value, json};
use std::process::Command;
use std::sync::Arc;

const PACKS: [&str; 6] = [
    "reference/ref-stock-country-1.0.toml",
    "reference/ref-sales-country-1.0.toml",
    "domain/stock-1.0.toml",
    "domain/sales-1.0.toml",
    "domain/customers-1.0.toml",
    "reference/ref-variants-1.0.toml",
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
    for path in PACKS {
        let manifest = Manifest::parse(&pack_text(path)).unwrap();
        let outcome = install(&inst, &manifest, false, None).await;
        assert!(
            matches!(outcome, Outcome::Installed { .. }),
            "{path}: {outcome:?}"
        );
    }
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
    if let Some(day) = on {
        inputs["effective_at"] = json!(format!("{day}T10:00:00+08:00"));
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
