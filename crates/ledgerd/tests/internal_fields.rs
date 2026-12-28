//! What the owner marks as internal is told to nobody who may not read it (milestone M8; the classes `internal` and `cost` of a
//! business's own fields: `docs/design/m5-dictionary-rules-calculations.md`, section 5.3). A net under every read: a shop whose shoe, its
//! variant and a line of its journal hold words nobody else uses, read by somebody who may do everything but holds no class, by staff,
//! by the bookkeeper and by the owner's agents. A read that is new is asked too, or fails the net. Written before the code.
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;

#[path = "../../ledger-services/src/exports/read_back.rs"]
mod read_back;

use ledger_api::{CommandRequest, FileAnswer, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;
use std::sync::Arc;

/// Of an item, of the class internal.
const MAKER: &str = "QUIETMAKER";
/// Of an item, of the class cost.
const LANDED: &str = "DEARLANDED";
/// Of a variant, of the class internal.
const GRADE: &str = "SOFTGRADE";
/// Of a line, of the class internal.
const WHY: &str = "HUSHEDLINE";

const NOBODY: &str = "nobody";
const OFFICE: &str = "office for owner";
const ASSISTANT: &str = "assistant for owner";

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
        inputs: inputs.as_object().cloned().unwrap(),
        reason: None,
        source: None,
        state_token: None,
    };
    ledger_services::run_as(g, &who(actor), command, &request, Some(key), false).await
}

async fn ok(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, actor, command, inputs, key).await;
    assert!(reply.is_ok(), "{actor} {command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn read(g: &Gate, actor: &str, read: &str, inputs: Value) -> Reply {
    ledger_services::read_as(g, &who(actor), read, inputs.as_object().unwrap()).await
}

async fn answer(g: &Gate, actor: &str, name: &str, inputs: Value) -> Value {
    let reply = read(g, actor, name, inputs).await;
    assert!(reply.is_ok(), "{actor} {name}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// Everything an answer says, a file's text with it.
fn said(value: &Value) -> String {
    // a list of five words reads as a file too, by its order
    if value.is_object()
        && let Ok(file) = serde_json::from_value::<FileAnswer>(value.clone())
    {
        let bytes = file.checked_bytes().unwrap();
        return if bytes.starts_with(b"%PDF-") {
            read_back::text_of(&bytes).join("\n")
        } else {
            String::from_utf8_lossy(&bytes).into_owned()
        };
    }
    match value {
        Value::Object(fields) => fields
            .iter()
            .map(|(name, inner)| format!("{name}: {}\n", said(inner)))
            .collect(),
        Value::Array(items) => items
            .iter()
            .map(|item| format!("{}\n", said(item)))
            .collect(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn told(value: &Value) -> BTreeSet<&'static str> {
    let text = said(value);
    [MAKER, LANDED, GRADE, WHY]
        .into_iter()
        .filter(|word| text.contains(word))
        .collect()
}

struct Shop {
    db: TestDb,
    g: Gate,
    today: String,
}

/// Five shoes at LOC-BUGIS. `SHOE` has a maker (internal), a landed cost (cost) and a season (public); its variants a grade (internal)
/// and a size (public). `nobody` may do everything and holds no class; `sam` is staff, `acct` keeps the books; the owner has an
/// assistant agent and a back-office agent.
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
    assert!(init.status.success());
    let installer = Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    for path in [
        "reference/ref-stock-country-1.0.toml",
        "reference/ref-sales-country-1.0.toml",
        "domain/stock-1.2.toml",
        "domain/sales-1.3.toml",
        "domain/customers-1.1.toml",
    ] {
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
        ("tax.rounding", "line"),
    ] {
        let set = json!({"code": code, "value": value});
        ok(&g, "owner", "setting.set", set, &format!("set-{code}")).await;
    }
    for (record, name, class) in [
        ("item", "maker", "internal"),
        ("item", "landed", "cost"),
        ("item", "season", "public"),
        ("variant", "grade", "internal"),
        ("variant", "size", "public"),
        ("line", "why", "internal"),
    ] {
        let field =
            json!({"record_type": record, "name": name, "data_type": "text", "field_class": class});
        ok(&g, "owner", "field.add", field, &format!("f-{name}")).await;
    }
    let place = json!({"code": "LOC-BUGIS", "name": "Bugis", "kind": "shop"});
    ok(&g, "owner", "location.add", place, "place").await;
    ok(
        &g,
        "owner",
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "kind": "good", "maker": MAKER, "landed": LANDED, "season": "AW27",
               "variants": [{"sku": "SHOE-38", "attributes": {"size": "38", "grade": GRADE}}]}),
        "shoe",
    )
    .await;
    ok(
        &g,
        "owner",
        "variant.add",
        json!({"item": "SHOE", "sku": "SHOE-39", "attributes": {"size": "39", "grade": GRADE}}),
        "shoe-39",
    )
    .await;
    let supplier = json!({"code": "P-SUPPLY", "kind": "organisation", "name": "Supply", "roles": ["supplier"]});
    ok(&g, "owner", "party.add", supplier, "supply").await;
    let customer = json!({"code": "P-AMY", "kind": "person", "name": "Amy", "roles": ["customer"]});
    ok(&g, "owner", "party.add", customer, "amy").await;
    let came = json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY", "lines": [
        {"sku": "SHOE-38", "quantity": "3", "unit_cost": "26.37"}, {"sku": "SHOE-39", "quantity": "2", "unit_cost": "26.37"}]});
    ok(&g, "owner", "stock.receive", came, "came").await;
    let sale = json!({"location": "LOC-BUGIS", "party": "P-AMY",
                      "lines": [{"sku": "SHOE-38", "quantity": "1", "unit_price": "99.99", "tax_code": "ES"}],
                      "payments": [{"method": "cash", "amount": "99.99"}]});
    ok(&g, "owner", "sale.record", sale, "sale").await;
    let books = json!({"kind": "money", "lines": [
        {"account": "CASH", "amount_minor": 100, "currency": "SGD", "why": WHY},
        {"account": "SALES", "amount_minor": -100, "currency": "SGD"}]});
    ok(&g, "owner", "journal.post", books, "books").await;
    let report =
        json!({"code": "by-article", "measures": ["quantity_total"], "group_by": ["item"]});
    ok(&g, "owner", "report.save", report, "report").await;

    // somebody who may do everything a role can be given, and holds no class
    let groups: BTreeSet<String> = {
        let modules = modules();
        let catalogue = modules.catalogue();
        let registry = catalogue.registry();
        registry
            .commands
            .iter()
            .chain(&registry.reads)
            .map(|info| catalogue.group(&info.name).to_string())
            .collect()
    };
    let role = json!({"code": "no-class", "name": "All but the classes"});
    ok(&g, "owner", "role.add", role, "role").await;
    for group in groups {
        let may = json!({"role": "no-class", "resource": format!("group:{group}"), "scope": "all"});
        ok(&g, "owner", "permission.set", may, &format!("may-{group}")).await;
    }
    for (actor, person, role) in [
        (NOBODY, None, "no-class"),
        ("sam", None, "staff"),
        ("acct", None, "accountant"),
        ("assistant", Some("owner"), "assistant-agent"),
        ("office", Some("owner"), "back-office-agent"),
    ] {
        let mut add =
            json!({"code": actor, "kind": if person.is_some() { "agent" } else { "person" }});
        if let Some(person) = person {
            add["for"] = json!(person);
        }
        ok(&g, "owner", "actor.add", add, actor).await;
        let grant = json!({"actor": actor, "role": role, "units": ["ROOT"]});
        ok(&g, "owner", "role.grant", grant, &format!("g-{actor}")).await;
    }
    let today = sqlx::query_scalar("select (now() at time zone 'Asia/Singapore')::date::text")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    Shop { db, g, today }
}

/// A change of the shoe by the owner's back-office agent, held for a person: the request's number.
async fn held(s: &Shop) -> String {
    let rule = json!({"code": "a-person-looks", "applies_to": "command:item.update", "effect": "approval", "condition": "true",
                      "roles": ["back-office-agent"]});
    ok(&s.g, "owner", "rule.set", rule, "rule").await;
    let change = json!({"code": "SHOE", "name": "Court shoe", "maker": MAKER});
    let reply = run(&s.g, OFFICE, "item.update", change, "change").await;
    reply
        .error_body()
        .and_then(|error| error.facts.get("request")?.as_str())
        .unwrap_or_else(|| panic!("{reply:?}"))
        .to_string()
}

/// An items file with a maker and a grade, its second row at fault: its batch, mapped by the owner.
async fn file(s: &Shop) -> String {
    let tier = json!({"record_type": "item", "name": "tier", "data_type": "choice", "allowed_values": ["A", "B"],
                      "field_class": "internal"});
    ok(&s.g, "owner", "field.add", tier, "f-tier").await;
    let up = json!({"kind": "items", "file_name": "items.csv", "file_digest": "a".repeat(128),
        "headers": ["code", "name", "sku", "How good", "maker", "tier", "season"], "total_rows": 2, "rows": [
            {"n": 1, "cells": ["BOOT", "Boot", "BOOT-40", GRADE, MAKER, "A", "AW27"]},
            {"n": 2, "cells": ["CLOG", "Clog", "CLOG-40", GRADE, MAKER, LANDED, "SS28"]}]});
    let up = ok(&s.g, "owner", "import.upload", up, "up").await;
    let batch = up["batch"].as_str().unwrap().to_string();
    let map = json!({"batch": batch, "proposed": true, "columns": {"4": "attribute.grade"}});
    ok(&s.g, "owner", "import.map", map, "map").await;
    batch
}

/// What a read is asked with where it can't be asked with nothing. A read that needs something and stands neither here nor in `NOT_ASKED`
/// fails the net.
fn asked(s: &Shop, request: &str, batch: &str) -> BTreeMap<&'static str, Vec<Value>> {
    let days = json!({"from": s.today, "to": s.today});
    let by_article = json!({"measures": ["quantity_total"], "group_by": ["item"]});
    let mut as_file = by_article.clone();
    as_file["format"] = json!("csv");
    let mut as_page = by_article.clone();
    as_page["format"] = json!("pdf");
    BTreeMap::from([
        ("approval.get", vec![json!({"request": request})]),
        ("customer.get", vec![json!({"party": "P-AMY"})]),
        (
            "document.get",
            ["S-000001", "GR-000001"]
                .map(|n| json!({"number": n}))
                .to_vec(),
        ),
        (
            "document.render",
            vec![
                json!({"number": "S-000001", "format": "text"}),
                json!({"number": "S-000001"}),
                json!({"number": "GR-000001"}),
            ],
        ),
        ("entry.list", vec![days.clone()]),
        ("event.list", vec![json!({"limit": 1000})]),
        ("export.entries", vec![days]),
        (
            "export.records",
            vec![json!({"type": "item"}), json!({"type": "party"})],
        ),
        ("import.describe", vec![json!({"batch": batch})]),
        (
            "record.get",
            vec![
                json!({"type": "item", "code": "SHOE"}),
                json!({"type": "party", "code": "P-AMY"}),
            ],
        ),
        (
            "record.list",
            vec![json!({"type": "item"}), json!({"type": "party"})],
        ),
        ("report.query", vec![by_article]),
        ("report.render", vec![as_file, as_page]),
        ("report.run", vec![json!({"code": "by-article"})]),
        (
            "rule.check",
            vec![json!({"applies_to": "command:item.update", "condition": "true"})],
        ),
        ("setting.get", vec![json!({"code": "sales.sales_account"})]),
        (
            "stock.list",
            vec![
                json!({}),
                json!({"item": "SHOE"}),
                json!({"sku": "SHOE-38"}),
            ],
        ),
        ("stock.low", vec![json!({"all": true})]),
    ])
}

/// Reads that need a table, a calculation, an answers file or a country's pack of their own: no record of the shop is in them but the numbers
/// of a tax return's papers.
const NOT_ASKED: &[&str] = &[
    "calculation.explain",
    "raterow.find",
    "setup.answer",
    "setup.plan",
    "taxreturn.get",
];

#[tokio::test]
async fn no_read_tells_what_is_marked_internal() {
    let s = shop().await;
    let batch = file(&s).await;
    let request = held(&s).await;
    let asked = asked(&s, &request, &batch);
    let registry = s.g.registry();
    let (mut leaks, mut unasked, mut answered) = (Vec::new(), Vec::new(), BTreeSet::new());
    for info in &registry.reads {
        let name = info.name.as_str();
        if NOT_ASKED.contains(&name) {
            continue;
        }
        let each = match asked.get(name) {
            Some(each) => each.clone(),
            None if info.inputs.iter().any(|input| input.required) => {
                unasked.push(name.to_string());
                continue;
            }
            None => vec![json!({})],
        };
        for inputs in each {
            for actor in [NOBODY, "sam", "acct", ASSISTANT, OFFICE] {
                let reply = read(&s.g, actor, name, inputs.clone()).await;
                if reply.is_ok() {
                    answered.insert(name.to_string());
                }
                let mut found = told(&serde_json::from_str(&reply.to_json()).unwrap());
                // the bookkeeper and the back-office agent hold the class cost
                if ["acct", OFFICE].contains(&actor) {
                    found.remove(LANDED);
                }
                // a person who may decide a request sees what they decide
                if name == "approval.get" && !actor.contains(" for ") {
                    continue;
                }
                if !found.is_empty() {
                    leaks.push(format!("{name} {inputs} tells {actor}: {found:?}"));
                }
            }
        }
    }
    let silent: Vec<&str> = registry
        .reads
        .iter()
        .map(|info| info.name.as_str())
        .filter(|name| {
            !answered.contains(*name)
                && !NOT_ASKED.contains(name)
                && !unasked.iter().any(|one| one == name)
        })
        .collect();
    assert!(leaks.is_empty(), "told:\n{}", leaks.join("\n"));
    assert!(
        unasked.is_empty() && silent.is_empty(),
        "say what these are asked with, or that no record is in them: {unasked:?}; answered nobody: {silent:?}"
    );

    // the owner holds every class, and is told: the words were there to be found
    for (name, words) in [
        ("record.list", vec![MAKER, LANDED, GRADE]),
        ("record.get", vec![MAKER, LANDED, GRADE]),
        ("export.records", vec![MAKER, LANDED, GRADE]),
        ("stock.list", vec![GRADE]),
        ("report.query", vec![GRADE]),
        ("report.render", vec![GRADE]),
        ("report.run", vec![GRADE]),
        ("import.describe", vec![MAKER, GRADE]),
        ("approval.get", vec![MAKER]),
        ("event.list", vec![MAKER, LANDED, GRADE, WHY]),
    ] {
        let found = answer(&s.g, "owner", name, asked[name][0].clone()).await;
        let found = told(&found);
        assert!(
            words.iter().all(|word| found.contains(word)),
            "{name} tells the owner {found:?}, not {words:?}"
        );
    }
}

/// What is left out is left out whole, and what anybody may read stays.
#[tokio::test]
async fn what_anybody_may_read_stays() {
    let s = shop().await;
    let listed = answer(&s.g, "sam", "record.list", json!({"type": "item"})).await;
    let shoe = &listed["records"][0];
    assert_eq!(shoe["fields"], json!({"season": "AW27"}));
    assert_eq!(shoe["variants"][0]["attributes"], json!({"size": "38"}));
    assert_eq!(
        listed["withheld"],
        json!([{"field": "attribute.grade", "class": "internal"}, {"field": "landed", "class": "cost"},
               {"field": "maker", "class": "internal"}])
    );
    let one = answer(
        &s.g,
        ASSISTANT,
        "record.get",
        json!({"type": "item", "code": "SHOE"}),
    )
    .await;
    assert_eq!(
        one["record"]["variants"][1]["attributes"],
        json!({"size": "39"})
    );
    let shelf = answer(&s.g, "sam", "stock.list", json!({"sku": "SHOE-39"})).await;
    assert_eq!(
        shelf["rows"][0]["attributes"],
        json!({"size": "39"}),
        "{shelf}"
    );
    let named = json!({"measures": ["quantity_total"], "group_by": ["item"]});
    let named = answer(&s.g, "acct", "report.query", named).await;
    assert!(said(&named["names"]).contains("Shoe, 38"), "{named}");
    // an attribute no field was made of is of no class
    let plain = json!({"item": "SHOE", "sku": "SHOE-40", "attributes": {"box": "torn"}});
    ok(&s.g, "owner", "variant.add", plain, "plain").await;
    let listed = answer(&s.g, "sam", "record.list", json!({"type": "item"})).await;
    assert_eq!(
        listed["records"][0]["variants"][2]["attributes"],
        json!({"box": "torn"})
    );
}

/// A field that was renamed or retired since is of its class all the same, in the events and in what the variants hold.
#[tokio::test]
async fn a_renamed_or_retired_field_keeps_its_class() {
    let s = shop().await;
    let renamed = json!({"record_type": "item", "name": "maker", "new_name": "made_by"});
    ok(&s.g, "owner", "field.rename", renamed, "rename").await;
    let retired = json!({"record_type": "variant", "name": "grade"});
    ok(&s.g, "owner", "field.retire", retired, "retire").await;
    for (name, inputs) in [
        ("event.list", json!({"limit": 1000})),
        ("record.list", json!({"type": "item"})),
        ("record.get", json!({"type": "item", "code": "SHOE"})),
        ("stock.list", json!({})),
    ] {
        let found = answer(&s.g, NOBODY, name, inputs).await;
        assert_eq!(told(&found), BTreeSet::new(), "{name}: {found}");
    }
}

/// An event is shown with the other inputs, and nothing is put into it that was never given.
#[tokio::test]
async fn an_event_keeps_its_other_inputs() {
    let s = shop().await;
    let events = answer(&s.g, NOBODY, "event.list", json!({"limit": 1000})).await;
    let of = |key: &str| {
        events["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|event| event["key"] == key)
            .unwrap_or_else(|| panic!("{key}"))["inputs"]
            .clone()
    };
    assert_eq!(
        of("shoe"),
        json!({"code": "SHOE", "name": "Shoe", "kind": "good", "season": "AW27",
               "variants": [{"sku": "SHOE-38", "attributes": {"size": "38"}}]})
    );
    assert_eq!(
        of("shoe-39"),
        json!({"item": "SHOE", "sku": "SHOE-39", "attributes": {"size": "39"}})
    );
    assert!(of("books")["lines"][0].get("why").is_none());
    assert_eq!(of("books")["lines"][0]["account"], "CASH");
    let kept: Value =
        sqlx::query_scalar("select inputs from kernel.event where idempotency_key = 'shoe'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(kept["maker"], MAKER, "the event keeps it");
}

/// The agent that asked reads its request without the maker, and is told that it was left out; a person who decides sees it.
#[tokio::test]
async fn a_request_names_to_an_agent_what_it_leaves_out() {
    let s = shop().await;
    let request = held(&s).await;
    let asked = json!({"request": request});
    let agent = answer(&s.g, OFFICE, "approval.get", asked.clone()).await;
    assert_eq!(told(&agent), BTreeSet::new(), "{agent}");
    assert_eq!(agent["withheld"], json!(["maker"]));
    assert_eq!(agent["inputs"]["name"], "Court shoe");
    let person = answer(&s.g, NOBODY, "approval.get", asked).await;
    assert_eq!(person["inputs"]["maker"], MAKER);
    assert!(person.get("withheld").is_none(), "{person}");
}

/// A file with an internal column: its samples and its rows' reasons are for who may read them; the rest of it is for every importer.
#[tokio::test]
async fn a_file_is_described_and_previewed_without_them() {
    let s = shop().await;
    let batch = file(&s).await;
    let of = json!({"batch": batch});
    let seen = answer(&s.g, NOBODY, "import.describe", of.clone()).await;
    let columns = seen["columns"].as_array().unwrap();
    for (at, hidden) in [(0, false), (3, true), (4, true), (5, true), (6, false)] {
        assert_eq!(columns[at]["samples"].is_null(), hidden, "{}", columns[at]);
    }
    assert!(
        seen["note"].as_str().unwrap().contains("internal"),
        "{seen}"
    );

    let reason = |preview: &Value| preview["rows"][1]["reason"].clone();
    let owner = ok(&s.g, "owner", "import.preview", of.clone(), "pv-owner").await;
    assert!(
        reason(&owner).as_str().unwrap().contains(LANDED),
        "the reason quotes the cell: {owner}"
    );
    let other = ok(&s.g, NOBODY, "import.preview", of, "pv-nobody").await;
    assert_eq!(told(&other), BTreeSet::new(), "{other}");
    assert!(reason(&other).is_null());
    assert_eq!(
        (&other["rows"][1]["outcome"], &other["rows"][1]["field"]),
        (&json!("invalid"), &json!("tier"))
    );
    assert!(
        other["note"].as_str().unwrap().contains("internal"),
        "{other}"
    );
}

/// A mapping that is refused as none of a column's values fits: who holds the class of the column is told the first value, anybody else
/// its row. By the field it is to fill, a new one too, by the one it filled until now, and by the one its header names.
#[tokio::test]
async fn a_mapping_refused_does_not_quote_the_cell() {
    let s = shop().await;
    let batch = file(&s).await;
    let up = json!({"kind": "items", "file_name": "more.csv", "file_digest": "c".repeat(128), "headers": ["code", "maker"],
        "total_rows": 1, "rows": [{"n": 1, "cells": ["SOCK", MAKER]}]});
    let fresh = ok(&s.g, "owner", "import.upload", up, "more").await["batch"].clone();
    let refused = async |actor: &str, columns: Value, new: Value, key: &str| {
        let of = if key == "header" {
            fresh.clone()
        } else {
            json!(batch)
        };
        let mut inputs = json!({"batch": of, "proposed": true, "columns": columns});
        if new != json!([]) {
            inputs["new_fields"] = new;
        }
        let reply = run(&s.g, actor, "import.map", inputs, &format!("{key}-{actor}")).await;
        let error = reply
            .error_body()
            .unwrap_or_else(|| panic!("{actor} {key}: {reply:?}"));
        serde_json::to_value(error).unwrap()
    };
    let rating =
        |class: &str| json!([{"name": "rating", "data_type": "whole", "field_class": class}]);
    let nothing = json!([]);
    for (key, columns, new, word, column) in [
        // onto an internal field of its own: the grade, which filled an internal one until now, too
        (
            "tier",
            json!({"4": "tier", "6": "-"}),
            &nothing,
            GRADE,
            "column 4",
        ),
        // onto a field anybody may read: the class of what it filled until now
        (
            "until",
            json!({"4": "rating"}),
            &rating("public"),
            GRADE,
            "column 4",
        ),
        // a file not mapped before: the class of the field its header names
        (
            "header",
            json!({"2": "rating"}),
            &rating("public"),
            MAKER,
            "column 2",
        ),
        // a public column onto a new field that is internal
        (
            "new",
            json!({"7": "rating"}),
            &rating("internal"),
            "AW27",
            "column 7",
        ),
    ] {
        let mine = refused("owner", columns.clone(), new.clone(), key).await;
        let other = refused(NOBODY, columns, new.clone(), key).await;
        assert!(said(&mine).contains(word), "{key}: {mine}");
        let other = said(&other);
        assert!(!other.contains(word), "{key}: {other}");
        for says in [column, "row 1", "internal"] {
            assert!(other.contains(says), "{key}, {says}: {other}");
        }
    }
    // what anybody may read is quoted to anybody
    let open = refused(NOBODY, json!({"7": "rating"}), rating("public"), "open").await;
    assert!(said(&open).contains("AW27"), "{open}");
}

/// In a platform's file the file itself says what an option is called: none of the options' values is shown to who may not read a field of
/// a variant. A value the mapping gives the whole file is left out of it too.
#[tokio::test]
async fn a_platform_s_file_and_a_value_for_all_its_rows() {
    let s = shop().await;
    let up = json!({"kind": "products", "file_name": "products.csv", "file_digest": "b".repeat(128),
        "headers": ["Title", "URL handle", "Option1 name", "Option1 value", "SKU"], "total_rows": 1,
        "rows": [{"n": 1, "cells": ["Boot", "boot", "Grade", GRADE, "BOOT-40"]}]});
    let up = ok(&s.g, "owner", "import.upload", up, "up").await;
    let batch = up["batch"].as_str().unwrap().to_string();
    let map = json!({"batch": batch, "proposed": true, "fixed": {"source": "web", "maker": MAKER, "option2": LANDED}});
    ok(&s.g, "owner", "import.map", map, "map").await;
    let seen = answer(&s.g, NOBODY, "import.describe", json!({"batch": batch})).await;
    assert_eq!(told(&seen), BTreeSet::new(), "{seen}");
    assert_eq!(seen["mapping"]["fixed"], json!({"source": "web"}));
    assert_eq!(seen["columns"][0]["samples"], json!(["Boot"]));
    let owner = answer(&s.g, "owner", "import.describe", json!({"batch": batch})).await;
    assert_eq!(
        told(&owner),
        BTreeSet::from([GRADE, LANDED, MAKER]),
        "{owner}"
    );
    // its event has the mapping twice, as it was asked and as it was kept
    let events = answer(&s.g, NOBODY, "event.list", json!({"limit": 1000})).await;
    assert_eq!(told(&events), BTreeSet::new());
    let mapped = (events["events"].as_array().unwrap().iter())
        .find(|event| event["command"] == "import.map")
        .unwrap();
    for fixed in [
        &mapped["inputs"]["fixed"],
        &mapped["result"]["mapping"]["fixed"],
    ] {
        assert_eq!(*fixed, json!({"source": "web"}), "{mapped}");
    }
}

/// The service's own role reads no attribute but through the view: a read that forgets the class fails, and tells nothing.
#[tokio::test]
async fn the_service_role_reads_attributes_through_the_view_alone() {
    let s = shop().await;
    let bare = sqlx::query("select attributes from kernel.item_variant")
        .fetch_all(&s.db.app)
        .await;
    assert!(bare.is_err(), "the service role read the bare column");
    let business: String = sqlx::query_scalar("select id::text from foundation.business")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    for (classes, words) in [
        ("public", BTreeSet::new()),
        ("public,cost", BTreeSet::new()),
        ("public,internal", BTreeSet::from([GRADE])),
    ] {
        let mut tx = s.db.app.begin().await.unwrap();
        sqlx::query(
            "select set_config('ledger.business_id', $1, true), set_config('ledger.classes', $2, true)",
        )
        .bind(&business)
        .bind(classes)
        .execute(&mut *tx)
        .await
        .unwrap();
        let seen: Vec<Value> = sqlx::query_scalar(
            "select attributes from kernel.variant_attributes_seen order by attributes ->> 'size'",
        )
        .fetch_all(&mut *tx)
        .await
        .unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0]["size"], "38");
        assert_eq!(told(&json!(seen)), words, "{classes}");
    }
}
