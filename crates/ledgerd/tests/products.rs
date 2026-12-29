//! A platform's products by file (milestone M8; design `m8-shop-track.md`, section 32), and what stands on them: the orders and the first
//! day's shelf of a shop that never gave its goods a SKU. `the_page_s_shop_to_the_cent` runs the files of `examples/online-shop`; its sums
//! were worked out by hand.
#![cfg(all(feature = "mod-sales", feature = "mod-stock"))]

mod support;

use ledger_api::{CommandRequest, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;

fn pack_text(path: &str) -> String {
    std::fs::read_to_string(format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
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

async fn installed(gate: &Gate, path: &str) {
    let manifest = Manifest::parse(&pack_text(path)).unwrap();
    let outcome = install(gate, &manifest, false, None).await;
    assert!(
        matches!(outcome, Outcome::Installed { .. }),
        "{path}: {outcome:?}"
    );
}

/// A shop with one place, LOC-HOME, on the reference packs, with the fields size and colour of a variant. Nothing is in it yet.
async fn shop() -> Shop {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(["init", "--business", "Linen Shop"])
        .args(["--time-zone", "Asia/Singapore"])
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
    for path in [
        "reference/ref-stock-country-1.0.toml",
        "reference/ref-sales-country-1.0.toml",
        "domain/stock-1.2.toml",
        "domain/sales-1.5.toml",
    ] {
        installed(&inst, path).await;
    }
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let own = async |command: &str, inputs: Value, key: &str| {
        ok(&g, "owner", command, inputs, key).await;
    };
    for (code, kind) in [("BND-OPENING", "boundary"), ("OPENING", "money")] {
        let mut account = json!({"code": code, "name": code, "kind": kind, "allow_negative": true});
        if kind == "money" {
            account["currency"] = json!("SGD");
        }
        own("account.add", account, code).await;
    }
    let home = json!({"code": "LOC-HOME", "name": "Stockroom", "kind": "shop"});
    own("location.add", home, "home").await;
    for name in ["size", "colour"] {
        let field = json!({"record_type": "variant", "name": name, "data_type": "text"});
        own("field.add", field, name).await;
    }
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.card", "PLATFORM-CLEARING"),
        ("sales.shipping_account", "SALES"),
        ("tax.rounding", "line"),
        ("sales.payout_clearing_account", "PLATFORM-CLEARING"),
        ("sales.payout_account", "BANK"),
        ("sales.fee_account", "FEES"),
    ] {
        own("setting.set", json!({"code": code, "value": value}), code).await;
    }
    Shop { db, g }
}

async fn step(s: &Shop, actor: &str, command: &str, inputs: Value, key: &str) -> Reply {
    ledger_services::run_as(
        &s.g,
        &who(actor),
        command,
        &request(inputs),
        Some(key),
        false,
    )
    .await
}

fn answer(reply: &Reply) -> Value {
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap().clone()
}

/// A file uploaded as a kind; its digest is its rows'.
async fn uploaded(s: &Shop, kind: &str, heads: &[&str], rows: &[Vec<String>], key: &str) -> String {
    use sha2::{Digest, Sha512};
    let digest: String = Sha512::digest(serde_json::to_vec(rows).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let numbered: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(n, cells)| json!({"n": n + 1, "cells": cells}))
        .collect();
    let up = json!({"kind": kind, "file_name": "orders.csv", "file_digest": digest, "headers": heads,
                    "total_rows": rows.len(), "rows": numbered});
    answer(&step(s, "owner", "import.upload", up, &format!("{key}-up")).await)["batch"]
        .as_str()
        .unwrap()
        .into()
}

async fn count(s: &Shop, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql)
        .fetch_one(&s.db.owner)
        .await
        .unwrap()
}

async fn minor(s: &Shop, account: &str) -> i64 {
    sqlx::query_scalar("select coalesce(sum(b.amount_posted_minor), 0)::bigint from kernel.balance b join kernel.account a \
                        on a.business_id = b.business_id and a.id = b.account_id where a.code = $1")
        .bind(account).fetch_one(&s.db.owner).await.unwrap()
}

/// Rows of a file from the cells that say something, by header.
fn rows(heads: &[&str], cells: &[&[(&str, &str)]]) -> Vec<Vec<String>> {
    cells
        .iter()
        .map(|row| {
            heads
                .iter()
                .map(|head| {
                    row.iter()
                        .find(|(name, _)| name == head)
                        .map_or(String::new(), |(_, value)| (*value).into())
                })
                .collect()
        })
        .collect()
}

fn file(heads: &[&str], cells: &[Vec<(&str, &str)>]) -> Vec<Vec<String>> {
    rows(heads, &cells.iter().map(Vec::as_slice).collect::<Vec<_>>())
}

const PRODUCTS: [&str; 16] = [
    "Title",
    "URL handle",
    "Option1 name",
    "Option1 value",
    "Option2 name",
    "Option2 value",
    "SKU",
    "Barcodes",
    "Cost per item",
    "Inventory quantity",
    "Product image URL",
    "Gift card",
    "Status",
    "Requires shipping",
    "Location",
    "On hand (current)",
];

/// The platform's inventory: a row an article and a place.
const INVENTORY: [&str; 7] = [
    "Title",
    "URL handle",
    "Option1 name",
    "Option1 value",
    "SKU",
    "Location",
    "On hand (current)",
];

/// A row of a product file: its title (on a product's first row only), handle, size and SKU, and what else it says.
fn one<'a>(
    title: &'a str,
    handle: &'a str,
    size: &'a str,
    sku: &'a str,
    more: &[(&'a str, &'a str)],
) -> Vec<(&'a str, &'a str)> {
    let mut row = vec![
        ("Title", title),
        ("URL handle", handle),
        ("Option1 value", size),
        ("SKU", sku),
    ];
    if !title.is_empty() {
        let name = if size == "Default Title" {
            "Title"
        } else {
            "Size"
        };
        row.push(("Option1 name", name));
    }
    row.extend(more);
    row
}

/// A file brought in: its last preview and what applying it said.
async fn brought(
    s: &Shop,
    kind: &str,
    heads: &[&str],
    rows: &[Vec<String>],
    fixed: Value,
    key: &str,
) -> (Value, Value) {
    let batch = uploaded(s, kind, heads, rows, key).await;
    let map = json!({"batch": batch, "proposed": true, "fixed": fixed});
    answer(&step(s, "owner", "import.map", map, &format!("{key}-map")).await);
    let page = json!({"batch": batch});
    let seen = answer(
        &step(
            s,
            "owner",
            "import.preview",
            page.clone(),
            &format!("{key}-pv"),
        )
        .await,
    );
    let done = answer(&step(s, "owner", "import.apply", page, &format!("{key}-ap")).await);
    (seen, done)
}

async fn products(s: &Shop, cells: &[Vec<(&str, &str)>], key: &str) -> (Value, Value) {
    let rows = file(&PRODUCTS, cells);
    brought(
        s,
        "products",
        &PRODUCTS,
        &rows,
        json!({"source": "web"}),
        key,
    )
    .await
}

/// The same by an owner who says that nothing in the file is an old thing renamed.
async fn others(s: &Shop, cells: &[Vec<(&str, &str)>], key: &str) -> (Value, Value) {
    let rows = file(&PRODUCTS, cells);
    let fixed = json!({"source": "web", "renamed": "no"});
    brought(s, "products", &PRODUCTS, &rows, fixed, key).await
}

/// A person says which article of ours a name of the platform's is.
async fn is(s: &Shop, source: &str, theirs: &str, ours: &str, key: &str) {
    let map = json!({"source": source, "external_id": theirs, "type": "variant", "code": ours});
    ok(&s.g, "owner", "externalid.map", map, key).await;
}

/// Every variant: its item, its SKU, its attributes.
async fn variants(s: &Shop) -> Vec<(String, String, Value)> {
    sqlx::query_as(
        "select i.code, v.sku, v.attributes from kernel.item_variant v join kernel.item i on i.business_id = v.business_id \
           and i.id = v.item_id order by v.sku",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap()
}

async fn skus(s: &Shop) -> Vec<String> {
    variants(s)
        .await
        .into_iter()
        .map(|(_, sku, _)| sku)
        .collect()
}

/// The names articles have outside, of one kind: the name and the SKU.
async fn named(s: &Shop, source: &str) -> Vec<(String, String)> {
    sqlx::query_as("select external_id, record_code from kernel.external_id where source = $1 order by external_id")
        .bind(source)
        .fetch_all(&s.db.owner)
        .await
        .unwrap()
}

async fn events(s: &Shop, command: &str) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event where command = $1")
        .bind(command)
        .fetch_one(&s.db.owner)
        .await
        .unwrap()
}

/// What stands at LOC-HOME, by SKU, what stands at zero left out.
async fn shelf(s: &Shop) -> Vec<(String, i64)> {
    sqlx::query_as(
        "select v.sku, b.quantity_posted::bigint from kernel.balance b join kernel.account a on a.business_id = b.business_id and a.id = b.account_id \
           join kernel.item_variant v on v.business_id = b.business_id and v.id = b.variant_id \
          where a.code = 'LOC-HOME' and b.quantity_posted <> 0 order by v.sku",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap()
}

fn on<const N: usize>(shelf: [(&str, i64); N]) -> Vec<(String, i64)> {
    shelf.map(|(sku, n)| (sku.to_string(), n)).to_vec()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

const ORDERS: [&str; 17] = [
    "Name",
    "Financial Status",
    "Paid at",
    "Fulfillment Status",
    "Currency",
    "Subtotal",
    "Shipping",
    "Taxes",
    "Total",
    "Created at",
    "Lineitem quantity",
    "Lineitem name",
    "Lineitem price",
    "Lineitem sku",
    "Payment Method",
    "Refunded Amount",
    "Id",
];

/// A paid order of one piece at 10.00.
fn order<'a>(name: &'a str, words: &'a str, sku: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![
        ("Name", name),
        ("Financial Status", "paid"),
        ("Paid at", "2026-12-14 10:16:00 +0800"),
        ("Currency", "SGD"),
        ("Subtotal", "10.00"),
        ("Shipping", "0.00"),
        ("Taxes", "0.00"),
        ("Total", "10.00"),
        ("Created at", "2026-12-14 10:15:00 +0800"),
        ("Lineitem quantity", "1"),
        ("Lineitem name", words),
        ("Lineitem price", "10.00"),
        ("Lineitem sku", sku),
        ("Payment Method", "Shop Payments"),
        ("Refunded Amount", "0.00"),
        ("Id", name.trim_start_matches('#')),
    ]
}

async fn orders(s: &Shop, cells: &[Vec<(&str, &str)>], key: &str) -> (Value, Value) {
    orders_of(s, "web", cells, key).await
}

async fn orders_of(
    s: &Shop,
    source: &str,
    cells: &[Vec<(&str, &str)>],
    key: &str,
) -> (Value, Value) {
    let rows = file(&ORDERS, cells);
    let fixed = json!({"source": source, "location": "LOC-HOME", "tax_code": "ZR", "method.shop-payments": "card"});
    brought(s, "orders", &ORDERS, &rows, fixed, key).await
}

/// The shelf from the product file itself, as a shop with one place has it.
async fn opened(s: &Shop, cells: &[Vec<(&str, &str)>], key: &str) -> (Value, Value) {
    let rows = file(&PRODUCTS, cells);
    let fixed = json!({"source": "web", "location": "LOC-HOME", "effective_at": "2026-12-14T00:00:00+08:00"});
    // the file has a location's column of its own for the tests of a shop with more places: here it is empty
    let batch = uploaded(s, "stock_levels", &PRODUCTS, &rows, key).await;
    let map = json!({"batch": batch, "proposed": true, "fixed": fixed, "columns": {"15": "-", "16": "-", "10": "on_hand"}});
    answer(&step(s, "owner", "import.map", map, &format!("{key}-map")).await);
    let page = json!({"batch": batch});
    let seen = answer(
        &step(
            s,
            "owner",
            "import.preview",
            page.clone(),
            &format!("{key}-pv"),
        )
        .await,
    );
    let done = answer(&step(s, "owner", "import.apply", page, &format!("{key}-ap")).await);
    (seen, done)
}

const COST: (&str, &str) = ("Cost per item", "4.00");
const FIVE: (&str, &str) = ("Inventory quantity", "5");

#[tokio::test]
async fn a_product_with_sizes_is_one_item() {
    let s = shop().await;
    let picture = |n: &'static str| vec![("URL handle", "linen-shirt"), ("Product image URL", n)];
    let blue = ("Option2 value", "Blue");
    let (seen, done) = products(
        &s,
        &[
            one(
                "Linen shirt",
                "linen-shirt",
                "S",
                "",
                &[("Option2 name", "Color"), blue],
            ),
            one("", "linen-shirt", "M", "", &[blue]),
            picture("2.jpg"),
            one("", "linen-shirt", "L", "", &[blue]),
            picture("3.jpg"),
        ],
        "a",
    )
    .await;
    assert_eq!(done["counts"], json!({"applied": 5}), "{seen} {done}");
    let expected = ["L", "M", "S"].map(|size| {
        (
            "LINEN-SHIRT".to_string(),
            format!("LINEN-SHIRT-{size}-BLUE"),
            json!({"size": size, "colour": "Blue"}),
        )
    });
    assert_eq!(variants(&s).await, expected);
    assert_eq!(events(&s, "item.add").await, 1);
    // their names are written with them, in their own event: an article that waits for a yes has them when it is there, and the page
    // that asked for it was recorded long before
    let names = "select count(*) from kernel.external_id x join kernel.item_variant v on v.business_id = x.business_id and v.id = x.record_id \
                  where x.created_event_id = v.created_event_id and x.source in ('web.variant', 'web.words', 'web.made')";
    assert_eq!(count(&s, names).await, 9);
    let note = text(&seen["rows"][0]["note"]);
    assert!(
        note.contains("Ledger makes 3 (LINEN-SHIRT-S-BLUE"),
        "{seen}"
    );
    // the same file again, and as another file: nothing
    let (seen, _) = products(
        &s,
        &[
            one(
                "Linen shirt",
                "linen-shirt",
                "S",
                "",
                &[("Option2 name", "Color"), blue],
            ),
            one("", "linen-shirt", "M", "", &[blue]),
        ],
        "b",
    )
    .await;
    assert_eq!(seen["rows"][0]["outcome"], "skipped", "{seen}");
    assert_eq!(events(&s, "variant.add").await, 0);
}

#[tokio::test]
async fn a_product_without_options() {
    let s = shop().await;
    products(
        &s,
        &[
            one("Tote bag", "tote-bag", "Default Title", "", &[]),
            vec![("URL handle", "tote-bag"), ("Product image URL", "2.jpg")],
        ],
        "a",
    )
    .await;
    assert_eq!(
        variants(&s).await,
        [("TOTE-BAG".to_string(), "TOTE-BAG".to_string(), json!({}))]
    );
    assert_eq!(
        named(&s, "web.words").await,
        [("Tote bag".to_string(), "TOTE-BAG".to_string())]
    );
    // later it comes in two sizes: is one of them the bag that is here? Its owner says no, and they are sizes of it beside the old one
    let sizes = [
        one("Tote bag", "tote-bag", "S", "", &[]),
        one("", "tote-bag", "M", "", &[]),
    ];
    let (seen, _) = products(&s, &sizes, "b").await;
    assert!(
        text(&seen["rows"][0]["reason"]).contains("TOTE-BAG are here and not in the file"),
        "{seen}"
    );
    others(&s, &sizes, "c").await;
    let all = variants(&s).await;
    assert!(all.iter().all(|(item, _, _)| item == "TOTE-BAG"), "{all:?}");
    assert_eq!(skus(&s).await, ["TOTE-BAG", "TOTE-BAG-M", "TOTE-BAG-S"]);
}

/// The file's SKUs where they are one article's and a code; else codes of ours: one for all sizes, one that is no code.
#[tokio::test]
async fn whose_sku_it_is() {
    let s = shop().await;
    products(
        &s,
        &[
            one("Cap", "cap", "Default Title", "cap-1", &[]),
            one("Shirt", "shirt", "S", "SHIRT", &[]),
            one("", "shirt", "M", "SHIRT", &[]),
            one("Mug", "mug", "Default Title", "AB 12/3", &[]),
        ],
        "a",
    )
    .await;
    assert_eq!(skus(&s).await, ["CAP-1", "MUG", "SHIRT-M", "SHIRT-S"]);
    let made: Vec<String> = named(&s, "web.made")
        .await
        .into_iter()
        .map(|(_, sku)| sku)
        .collect();
    assert_eq!(made, ["MUG", "SHIRT-M", "SHIRT-S"]);
    // a later file has one of the sizes alone: the SKU was seen on several, and is remembered
    others(&s, &[one("Shirt", "shirt", "L", "SHIRT", &[])], "b").await;
    assert_eq!(
        skus(&s).await,
        ["CAP-1", "MUG", "SHIRT-L", "SHIRT-M", "SHIRT-S"]
    );
}

/// Names that read alike as codes stop nobody: a digest tells them apart, and they are found again.
#[tokio::test]
async fn names_that_are_no_codes() {
    let s = shop().await;
    let goods = [
        one("Shoe", "shoe", "42", "", &[]),
        one("", "shoe", "42½", "", &[]),
        one("红茶", "红茶", "Default Title", "", &[]),
        one("Box", "box", "S 1", "", &[]),
        one("", "box", "S-1", "", &[]),
    ];
    let (_, done) = products(&s, &goods, "a").await;
    assert_eq!(done["counts"], json!({"applied": 5}), "{done}");
    let made = skus(&s).await;
    assert_eq!(made.len(), 5, "{made:?}");
    for plain in ["SHOE-42", "BOX-S-1"] {
        assert!(made.contains(&plain.to_string()), "{made:?}");
        assert!(
            made.iter()
                .any(|sku| sku.starts_with(&format!("{plain}-")) && sku.len() == plain.len() + 9),
            "{made:?}"
        );
    }
    let mut again = goods.to_vec();
    again.push(one("Pen", "pen", "Default Title", "", &[]));
    let (seen, _) = products(&s, &again, "b").await;
    assert_eq!(seen["counts"]["skipped"], 5, "{seen}");
    assert_eq!(skus(&s).await.len(), 6);
}

/// Two products of one title: an order by the words would sell one for the other.
#[tokio::test]
async fn two_products_of_one_title_are_neither() {
    let s = shop().await;
    let bag = |handle: &'static str| one("Tote bag", handle, "Default Title", "", &[COST, FIVE]);
    let (seen, _) = products(&s, &[bag("tote-bag"), bag("tote-bag-2")], "a").await;
    assert_eq!(
        seen["products"]["same_words"][0]["handles"],
        json!(["tote-bag", "tote-bag-2"]),
        "{seen}"
    );
    assert_eq!(named(&s, "web.words").await, []);
    opened(&s, &[bag("tote-bag"), bag("tote-bag-2")], "shelf").await;
    let (seen, done) = orders(&s, &[order("#1", "Tote bag", "")], "o").await;
    assert_eq!(seen["unknown_items"]["count"], 1, "{seen}");
    assert_eq!(done["counts"], json!({"failed": 1}), "{done}");
}

/// The second comes a month later: what the first was called by is no answer from then on, unless a person says so.
#[tokio::test]
async fn a_second_product_of_a_title_later() {
    let s = shop().await;
    let bag = |handle: &'static str| one("Tote bag", handle, "Default Title", "", &[COST, FIVE]);
    products(&s, &[bag("tote-bag")], "a").await;
    opened(&s, &[bag("tote-bag")], "shelf").await;
    let (_, done) = orders(&s, &[order("#1", "Tote bag", "")], "o").await;
    assert_eq!(done["counts"], json!({"applied": 1}), "{done}");
    products(&s, &[bag("tote-bag"), bag("tote-bag-2")], "b").await;
    let (_, done) = orders(&s, &[order("#2", "Tote bag", "")], "p").await;
    assert_eq!(done["counts"], json!({"failed": 1}), "{done}");
    // their agent's word is no person's: it is asked on, until a person says the same
    let helper = json!({"code": "helper", "kind": "agent", "for": "owner"});
    ok(&s.g, "owner", "actor.add", helper, "helper").await;
    let role = json!({"actor": "helper", "role": "back-office-agent", "units": ["ROOT"]});
    ok(&s.g, "owner", "role.grant", role, "role").await;
    let agent = Principal {
        actor: "helper".into(),
        kind: "agent".into(),
        on_behalf_of: Some("owner".into()),
    };
    let says = json!({"source": "web.words", "external_id": "Tote bag", "type": "variant", "code": "TOTE-BAG"});
    let said =
        s.g.run_as(
            &agent,
            "externalid.map",
            &request(says),
            Some("agent"),
            false,
        )
        .await;
    assert!(said.is_ok(), "{said:?}");
    let (_, done) = orders(&s, &[order("#3", "Tote bag", "")], "q").await;
    assert_eq!(done["counts"], json!({"failed": 1}), "{done}");
    is(&s, "web.words", "Tote bag", "TOTE-BAG", "says").await;
    let (_, done) = orders(&s, &[order("#4", "Tote bag", "")], "r").await;
    assert_eq!(done["counts"], json!({"applied": 1}), "{done}");
}

/// A new product has an old one's title and a SKU of its own, and the orders come before the product file: the old bag is not sold for it.
#[tokio::test]
async fn a_new_sku_of_an_old_title_is_asked_about() {
    let s = shop().await;
    let goods = [one(
        "Tote bag",
        "tote-bag",
        "Default Title",
        "",
        &[COST, FIVE],
    )];
    products(&s, &goods, "a").await;
    opened(&s, &goods, "shelf").await;
    let (seen, done) = orders(&s, &[order("#1", "Tote bag", "TB-2")], "o").await;
    assert_eq!(seen["unknown_items"]["count"], 1, "{seen}");
    assert_eq!(done["counts"], json!({"failed": 1}), "{done}");
    // our own code, copied onto the platform, is this bag's
    let (_, done) = orders(&s, &[order("#2", "Tote bag", "TOTE-BAG")], "p").await;
    assert_eq!(done["counts"], json!({"applied": 1}), "{done}");
    assert_eq!(shelf(&s).await, on([("TOTE-BAG", 4)]));
}

/// Another platform's SKU that reads like a code of ours is not it; and a source typed differently is said.
#[tokio::test]
async fn another_source() {
    let s = shop().await;
    let goods = [one(
        "Tote bag",
        "tote-bag",
        "Default Title",
        "",
        &[COST, FIVE],
    )];
    products(&s, &goods, "a").await;
    opened(&s, &goods, "shelf").await;
    let two = [
        order("#1", "Something else", "TOTE-BAG"),
        order("#2", "Tote bag", ""),
    ];
    let (seen, _) = orders_of(&s, "market", &two, "o").await;
    assert_eq!(seen["unknown_items"]["count"], 2, "{seen}");
    assert_eq!(
        seen["unknown_items"]["note"],
        "no article is known under the source market yet; 1 of these are known under web: was the source typed differently?"
    );
    // once a name of theirs is known, the source is right, whatever another one knows
    is(&s, "market.words", "Something else", "TOTE-BAG", "is").await;
    let (seen, _) = orders_of(&s, "market", &[order("#3", "Tote bag", "")], "p").await;
    assert_eq!(seen["unknown_items"]["count"], 1, "{seen}");
    assert_eq!(seen["unknown_items"]["note"], Value::Null, "{seen}");
}

/// Sizes renamed on the platform are the same goods: asked, not made anew, or their stock would stand twice.
#[tokio::test]
async fn sizes_renamed_are_no_new_goods() {
    let s = shop().await;
    let of = |one_size: &'static str, other: &'static str| {
        [
            one("Shirt", "shirt", one_size, "", &[COST, FIVE]),
            one("", "shirt", other, "", &[COST, FIVE]),
        ]
    };
    products(&s, &of("S", "M"), "a").await;
    opened(&s, &of("S", "M"), "a-shelf").await;
    // small letters are the same size, on the shelf too, which comes first: the product file teaches the new spelling
    let (seen, _) = opened(&s, &of("s", "m"), "b-shelf").await;
    for row in 0..2 {
        assert_ne!(seen["rows"][row]["outcome"], "invalid", "{seen}");
    }
    let (seen, _) = products(&s, &of("s", "m"), "b").await;
    assert_eq!(seen["rows"][0]["outcome"], "skipped", "{seen}");
    for (n, (first, second)) in [("Small", "Medium"), ("S / White", "M / White")]
        .into_iter()
        .enumerate()
    {
        let (seen, _) = products(&s, &of(first, second), &format!("c{n}")).await;
        assert!(
            text(&seen["rows"][0]["reason"])
                .contains("SHIRT-M, SHIRT-S are here and not in the file any more"),
            "{seen}"
        );
    }
    assert_eq!(skus(&s).await, ["SHIRT-M", "SHIRT-S"]);
    is(&s, "web.variant", "shirt - Small", "SHIRT-S", "small").await;
    let (seen, _) = products(&s, &of("Small", "Medium"), "d").await;
    assert_eq!(seen["rows"][0]["outcome"], "invalid", "{seen}");
    is(&s, "web.variant", "shirt - Medium", "SHIRT-M", "medium").await;
    let (seen, _) = products(&s, &of("Small", "Medium"), "e").await;
    assert_eq!(seen["rows"][0]["outcome"], "skipped", "{seen}");
    opened(&s, &of("Small", "Medium"), "e-shelf").await;
    assert_eq!(
        shelf(&s).await,
        on([("SHIRT-M", 5), ("SHIRT-S", 5)]),
        "ten shirts, however they are called"
    );
    // two SKUs of the platform's own are two sizes, and nobody is asked
    products(&s, &[one("Vest", "vest", "S", "V-S", &[])], "f").await;
    let (_, done) = products(&s, &[one("Vest", "vest", "XS", "V-XS", &[])], "g").await;
    assert_eq!(done["counts"], json!({"applied": 1}), "{done}");
}

/// Said of one size, a changed handle is changed for all; and an owner can say that it is another product.
#[tokio::test]
async fn a_changed_handle_is_answered_once() {
    let s = shop().await;
    let of = |handle: &'static str| {
        [
            one("Shirt", handle, "S", "", &[]),
            one("", handle, "M", "", &[]),
            one("", handle, "L", "", &[]),
        ]
    };
    products(&s, &of("shirt"), "a").await;
    is(&s, "web.variant", "linen-shirt - S", "SHIRT-S", "s").await;
    let (seen, _) = products(&s, &of("linen-shirt"), "b").await;
    assert_eq!(seen["rows"][0]["outcome"], "skipped", "{seen}");
    assert_eq!(skus(&s).await.len(), 3);
    assert_eq!(named(&s, "web.variant").await.len(), 6);
    // another shirt of that title, in a file of its own
    let (seen, _) = products(&s, &of("cotton-shirt"), "c").await;
    assert!(
        text(&seen["rows"][0]["reason"]).contains("--fixed \"renamed:no\""),
        "{seen}"
    );
    others(&s, &of("cotton-shirt"), "d").await;
    assert_eq!(skus(&s).await.len(), 6);
}

/// A code of ours that reads like a SKU of the platform's is not that SKU.
#[tokio::test]
async fn a_code_we_made_is_no_sku_of_theirs() {
    let s = shop().await;
    let goods = [one(
        "Tote bag",
        "tote-bag",
        "Default Title",
        "",
        &[COST, FIVE],
    )];
    products(&s, &goods, "a").await;
    opened(&s, &goods, "shelf").await;
    let (seen, _) = orders(&s, &[order("#1", "Something else", "TOTE-BAG")], "o").await;
    assert_eq!(seen["unknown_items"]["count"], 1, "{seen}");
    let other = [one(
        "Else",
        "else",
        "Default Title",
        "TOTE-BAG",
        &[COST, FIVE],
    )];
    let (seen, _) = opened(&s, &other, "other").await;
    assert_eq!(seen["rows"][0]["outcome"], "invalid", "{seen}");
    // and in one file the platform's SKU has the code, whichever row comes first
    products(
        &s,
        &[
            one("Pen", "pen", "Default Title", "", &[]),
            one("Case", "case", "Default Title", "PEN", &[]),
        ],
        "b",
    )
    .await;
    let named: Vec<String> = named(&s, "web.variant")
        .await
        .into_iter()
        .filter(|(_, sku)| sku == "PEN")
        .map(|(handle, _)| handle)
        .collect();
    assert_eq!(named, ["case"]);
}

/// A month later: two sizes more, and another title.
#[tokio::test]
async fn a_new_size_later() {
    let s = shop().await;
    products(&s, &[one("Shirt", "shirt", "S", "", &[COST, FIVE])], "a").await;
    let more = [
        one("Summer shirt", "shirt", "S", "", &[COST, FIVE]),
        one("", "shirt", "M", "", &[COST, FIVE]),
        one("", "shirt", "L", "", &[COST, FIVE]),
    ];
    let (seen, done) = products(&s, &more, "b").await;
    assert_eq!(done["counts"], json!({"applied": 3}), "{done}");
    assert_eq!(
        (
            events(&s, "item.add").await,
            events(&s, "variant.add").await
        ),
        (1, 1)
    );
    assert_eq!(skus(&s).await, ["SHIRT-L", "SHIRT-M", "SHIRT-S"]);
    let note = text(&seen["rows"][0]["note"]);
    assert!(
        note.contains("stays \"Shirt\" here") && note.contains("2 sizes are new"),
        "{seen}"
    );
    let (seen, _) = products(&s, &[more[0].clone()], "c").await;
    assert_eq!(seen["rows"][0]["outcome"], "skipped", "{seen}");
    assert_eq!(events(&s, "variant.add").await, 1);
    // the old words and the new ones are the same shirt
    opened(&s, &more, "shelf").await;
    let two = [
        order("#1", "Shirt - S", ""),
        order("#2", "Summer shirt - S", ""),
    ];
    let (_, done) = orders(&s, &two, "o").await;
    assert_eq!(done["counts"], json!({"applied": 2}), "{done}");
    assert_eq!(
        shelf(&s).await,
        on([("SHIRT-L", 5), ("SHIRT-M", 5), ("SHIRT-S", 3)])
    );
}

/// The handle changed on the platform: not a second shirt, a question.
#[tokio::test]
async fn a_handle_changed() {
    let s = shop().await;
    products(&s, &[one("Shirt", "shirt", "S", "", &[])], "a").await;
    let (seen, _) = products(&s, &[one("Shirt", "linen-shirt", "S", "", &[])], "b").await;
    assert_eq!(seen["rows"][0]["outcome"], "invalid", "{seen}");
    assert!(
        text(&seen["rows"][0]["reason"]).contains("externalid map --source web.variant"),
        "{seen}"
    );
    // with a SKU of its own it is known by that
    products(&s, &[one("Cap", "cap", "Default Title", "CAP-1", &[])], "c").await;
    let moved = [one("Cap", "sun-cap", "Default Title", "CAP-1", &[])];
    let (seen, _) = products(&s, &moved, "d").await;
    assert_eq!(seen["rows"][0]["outcome"], "skipped", "{seen}");
    assert_eq!(skus(&s).await, ["CAP-1", "SHIRT-S"]);
}

/// A shop that had its articles before: by its SKUs they are the same; without them it is asked.
#[tokio::test]
async fn articles_that_were_here_before() {
    let s = shop().await;
    for (code, sku) in [("SHIRTS", "SH-S"), ("MUG", "MUG-1")] {
        let item = json!({"code": code, "name": code, "kind": "good", "variants": [{"sku": sku}]});
        ok(&s.g, "owner", "item.add", item, code).await;
    }
    let (seen, _) = products(
        &s,
        &[
            one("Shirt", "shirt", "S", "SH-S", &[]),
            one("", "shirt", "M", "SH-M", &[]),
            one("Mug", "mug", "Default Title", "", &[]),
        ],
        "a",
    )
    .await;
    assert!(
        text(&seen["rows"][1]["reason"]).contains("say which is which"),
        "{seen}"
    );
    assert_eq!(skus(&s).await, ["MUG-1", "SH-M", "SH-S"]);
    assert_eq!(variants(&s).await[1].0, "SHIRTS");
    assert_eq!(
        named(&s, "web.variant").await,
        [
            ("shirt - M".to_string(), "SH-M".to_string()),
            ("shirt - S".to_string(), "SH-S".to_string())
        ]
    );
}

#[tokio::test]
async fn a_voucher_is_skipped_and_the_file_counted() {
    let s = shop().await;
    let (seen, done) = products(
        &s,
        &[
            one("Gift card", "gift", "50", "", &[("Gift card", "true")]),
            one("", "gift", "100", "", &[]),
            one(
                "Course",
                "course",
                "Default Title",
                "",
                &[("Requires shipping", "false")],
            ),
            one(
                "Old cap",
                "old-cap",
                "Default Title",
                "",
                &[("Status", "archived")],
            ),
        ],
        "a",
    )
    .await;
    assert_eq!(
        done["counts"],
        json!({"skipped": 2, "applied": 2}),
        "{done}"
    );
    assert_eq!(
        seen["products"],
        json!({"count": 3, "vouchers": 1, "not_shipped": 1, "archived": 1}),
        "{seen}"
    );
    assert_eq!(skus(&s).await, ["COURSE", "OLD-CAP"]);
}

#[tokio::test]
async fn barcodes_of_a_list() {
    let s = shop().await;
    let codes = |list: &'static str| [("Barcodes", list)];
    let (seen, _) = products(
        &s,
        &[
            one(
                "Cap",
                "cap",
                "Default Title",
                "",
                &codes("gtin: 4006381333931; 96385074"),
            ),
            one("Shirt", "shirt", "S", "", &codes("12345670")),
            one("", "shirt", "M", "", &codes("12345670")),
            one("Mug", "mug", "Default Title", "", &codes("4.00638E+12")),
        ],
        "a",
    )
    .await;
    let kept: Vec<(String, Option<String>)> =
        sqlx::query_as("select sku, barcode from kernel.item_variant order by sku")
            .fetch_all(&s.db.owner)
            .await
            .unwrap();
    let barcodes: Vec<Option<&str>> = kept.iter().map(|(_, code)| code.as_deref()).collect();
    assert_eq!(
        barcodes,
        [Some("4006381333931"), None, None, None],
        "{kept:?}"
    );
    assert!(
        text(&seen["rows"][1]["note"]).contains("2 barcodes are left out"),
        "{seen}"
    );
}

#[tokio::test]
async fn one_size_twice_is_a_fault() {
    let s = shop().await;
    let twice = [
        one("Shirt", "shirt", "S", "", &[]),
        one("", "shirt", "S", "", &[]),
    ];
    let (seen, _) = products(&s, &twice, "a").await;
    assert!(
        text(&seen["rows"][0]["reason"]).contains("rows 1 and 2 are one size"),
        "{seen}"
    );
    assert_eq!(skus(&s).await, Vec::<String>::new());
}

/// The platform's inventory and its costs, for a shop without SKUs, and for one whose SKU stands on every size.
#[tokio::test]
async fn a_shelf_without_skus() {
    for (n, sku) in ["", "SHIRT"].into_iter().enumerate() {
        let s = shop().await;
        // an article of that very name must not get the units of the sizes
        let trap =
            json!({"code": "TRAP", "name": "Trap", "kind": "good", "variants": [{"sku": "SHIRT"}]});
        ok(&s.g, "owner", "item.add", trap, "trap").await;
        let goods = [
            one("Shirt", "shirt", "S", sku, &[COST]),
            one("", "shirt", "M", sku, &[COST]),
            vec![("URL handle", "shirt"), ("Product image URL", "2.jpg")],
        ];
        products(&s, &goods, "a").await;
        let at = |size: &'static str, there: &'static str| {
            one(
                "Shirt",
                "shirt",
                size,
                sku,
                &[("Location", "stockroom"), ("On hand (current)", there)],
            )
        };
        let rows = file(&INVENTORY, &[at("S", "3"), at("M", "4")]);
        let source = json!({"source": "web"});
        let (_, done) = brought(
            &s,
            "stock_levels",
            &INVENTORY,
            &rows,
            source.clone(),
            "shelf",
        )
        .await;
        assert_eq!(done["counts"], json!({"applied": 2}), "{n}: {done}");
        assert_eq!(shelf(&s).await, on([("SHIRT-M", 4), ("SHIRT-S", 3)]));
        let rows = file(&PRODUCTS, &goods);
        let (_, done) = brought(&s, "stock_costs", &PRODUCTS, &rows, source, "costs").await;
        assert_eq!(
            done["counts"],
            json!({"applied": 2, "skipped": 1}),
            "{n}: {done}"
        );
        assert_eq!(minor(&s, "INVENTORY").await, 7 * 400);
        // without the platform's name nobody can tell the sizes: said, not added up
        if !sku.is_empty() {
            let rows = file(&INVENTORY, &[at("S", "9"), at("M", "9")]);
            let (seen, _) = brought(&s, "stock_levels", &INVENTORY, &rows, json!({}), "bare").await;
            assert!(
                text(&seen["rows"][0]["reason"]).contains("2 different sizes"),
                "{seen}"
            );
        }
    }
}

/// Shelf before products: said, by the name the file has.
#[tokio::test]
async fn a_shelf_of_unknown_products() {
    let s = shop().await;
    let goods = [one("Shirt", "shirt", "S", "", &[COST, FIVE])];
    let (seen, _) = opened(&s, &goods, "a").await;
    assert!(
        text(&seen["rows"][0]["reason"]).contains("--kind products"),
        "{seen}"
    );
    assert_eq!(shelf(&s).await, []);
    // named by handle, and nobody says whose handles they are
    let batch = uploaded(
        &s,
        "stock_levels",
        &PRODUCTS,
        &file(&PRODUCTS, &goods),
        "bare",
    )
    .await;
    let map = json!({"batch": batch, "proposed": true, "columns": {"7": "-"}, "fixed": {"location": "LOC-HOME"}});
    let reply = step(&s, "owner", "import.map", map, "bare-map").await;
    assert!(
        format!("{reply:?}").contains("say which platform"),
        "{reply:?}"
    );
    // articles that were here before are found by a SKU that is one article's, and not by one on two sizes
    let old = json!({"code": "OLD", "name": "Old", "kind": "good", "variants": [{"sku": "CAP-1"}, {"sku": "SH"}]});
    ok(&s.g, "owner", "item.add", old, "old").await;
    let more = [COST, FIVE];
    let (_, done) = opened(
        &s,
        &[
            one("Cap", "cap", "Default Title", "CAP-1", &more),
            one("Vest", "vest", "S", "SH", &more),
            one("", "vest", "M", "SH", &more),
        ],
        "b",
    )
    .await;
    assert_eq!(done["counts"], json!({"applied": 1, "failed": 2}), "{done}");
    assert_eq!(shelf(&s).await, on([("CAP-1", 5)]));
}

fn read(name: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let path = format!(
        "{}/../../examples/online-shop/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    assert!(!text.contains('"'), "a cell in quotes needs a real reader");
    let mut lines = text
        .lines()
        .map(|line| line.split(',').map(str::to_string).collect::<Vec<_>>());
    (lines.next().unwrap(), lines.collect())
}

/// The shop of `examples/online-shop`, from its products to its first payout, against the sums worked out by hand.
#[tokio::test]
async fn the_page_s_shop_to_the_cent() {
    let s = shop().await;
    // what the platform owed on the first morning: order 0998 of the week before, 54.00 less its fee of 1.90
    let owed = json!({"kind": "money", "effective_at": "2026-12-13T00:00:00+08:00", "lines": [
        {"account": "OPENING", "amount_minor": -5_210, "currency": "SGD"},
        {"account": "PLATFORM-CLEARING", "amount_minor": 5_210, "currency": "SGD"}]});
    ok(&s.g, "owner", "journal.post", owed, "owed").await;
    let sales = json!({"source": "myshop", "location": "LOC-HOME", "tax_code": "ZR", "method.shop-payments": "card"});
    for (name, kind, fixed, counts) in [
        (
            "products.csv",
            "products",
            json!({"source": "myshop"}),
            json!({"applied": 5}),
        ),
        (
            "products.csv",
            "stock_levels",
            json!({"source": "myshop", "location": "LOC-HOME", "effective_at": "2026-12-14T00:00:00+08:00"}),
            json!({"applied": 4, "skipped": 1}),
        ),
        (
            "orders-monday.csv",
            "orders",
            sales.clone(),
            json!({"applied": 3, "skipped": 2}),
        ),
        (
            "orders-tuesday.csv",
            "orders",
            sales,
            json!({"applied": 2, "skipped": 2}),
        ),
        (
            "payouts.csv",
            "payout_transactions",
            json!({"source": "myshop"}),
            json!({"applied": 6}),
        ),
    ] {
        let (heads, rows) = read(name);
        let heads: Vec<&str> = heads.iter().map(String::as_str).collect();
        let (seen, done) = brought(&s, kind, &heads, &rows, fixed, &format!("{kind}-{name}")).await;
        assert_eq!(done["counts"], counts, "{name} as {kind}: {seen} {done}");
    }
    assert_eq!(
        shelf(&s).await,
        on([
            ("LINEN-SHIRT-L", 3),
            ("LINEN-SHIRT-M", 6),
            ("LINEN-SHIRT-S", 5),
            ("TOTE-BAG", 10)
        ])
    );
    for (account, cents) in [
        ("BANK", 17_345 + 5_210 - 1_000),
        // order 1004; and the 10.00 given back of 0998, which the page posts by hand
        ("PLATFORM-CLEARING", 6_400 + 1_000),
        ("FEES", 855),
        ("SALES", -24_600),
        ("INVENTORY", 34_200),
    ] {
        assert_eq!(minor(&s, account).await, cents, "{account}");
    }
}

/// What the core takes for it by hand: several variants in one command, all or none, each with its names outside.
#[tokio::test]
async fn several_variants_in_one_command() {
    let s = shop().await;
    let bag = json!({"code": "BAG", "name": "Bag", "kind": "good",
                     "variants": [{"sku": "BAG-S", "known_as": {"web.words": "Bag - S"}}]});
    ok(&s.g, "owner", "item.add", bag, "bag").await;
    let two = |second: &str| json!({"item": "BAG", "variants": [{"sku": "BAG-M", "known_as": {"web.words": "Bag - M"}}, {"sku": second}]});
    let refused = run(&s.g, "owner", "variant.add", two("BAG-S"), "v1").await;
    assert!(!refused.is_ok(), "{refused:?}");
    assert_eq!(skus(&s).await, ["BAG-S"], "all or none");
    ok(&s.g, "owner", "variant.add", two("BAG-L"), "v2").await;
    assert_eq!(skus(&s).await, ["BAG-L", "BAG-M", "BAG-S"]);
    assert_eq!(named(&s, "web.words").await.len(), 2);
    for neither in [
        json!({"item": "BAG"}),
        json!({"item": "BAG", "sku": "X", "variants": [{"sku": "Y"}]}),
    ] {
        let reply = run(&s.g, "owner", "variant.add", neither, "v3").await;
        assert_eq!(reply.exit_code(), 4, "{reply:?}");
    }
    assert_eq!(
        count(&s, "select count(*) from kernel.item_variant").await,
        3
    );
}
