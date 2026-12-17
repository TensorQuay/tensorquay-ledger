//! `business.describe`, the place an agent starts (milestone M7, task 9f: case SET-024). Written before the read, from
//! `docs/design/m7-shared-services.md`, "Task 9f in detail: what the first scored runs taught".
//!
//! As these tests use it:
//!   business.describe (group master-data-read, no inputs) -> {business: {name, time_zone}, units: [{code, ..}],
//!     accounts: {quantity: [..], money: [..], boundary: [..]} (each {code, name, unit, currency}, within sight, the
//!     empty ones too), items: [{code, name, skus}] (the first 50 by code, open SKUs only), more_items (past 50:
//!     {count, read}), held_by: [{code, applies_to, unit, words}] (the live rules whose effect is approval),
//!     may: [{name, only?, propose?}] (what the caller may use, from ledger_control::may_run; never the job's or the
//!     installer's own commands)}

use ledger_api::{CommandRequest, ErrorCode};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Map, Value, json};
use sqlx::Row;

fn request(inputs: Value) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    }
}

async fn gate(db: &TestDb) -> Gate {
    let id: String = sqlx::query(
        "insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore') returning id::text",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    sqlx::query("insert into foundation.actor (business_id, code, kind) values ($1::uuid, 'owner', 'person')")
        .bind(&id)
        .execute(&db.owner)
        .await
        .unwrap();
    Gate::open(db.app.clone()).await.unwrap()
}

fn person(code: &str) -> Principal {
    Principal {
        actor: code.into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// The shop: RETAIL > SHOP-BUGIS, and WHOLESALE; LOC-BUGIS (SHOP-BUGIS), LOC-WH (WHOLESALE), BND-SUPPLIERS, and
/// BND-CUSTOMERS, which holds nothing; SHOE with SKU SHOE-38-BLK open and SHOE-39-BLK closed; five pairs received at
/// each location; `staff` Staff at SHOP-BUGIS, `acct` Accountant; a rule that holds big journals and one that warns.
async fn shop(g: &Gate) {
    ok(
        g,
        "unit.add",
        json!({"code": "RETAIL", "name": "Retail"}),
        "u1",
    )
    .await;
    ok(
        g,
        "unit.add",
        json!({"code": "SHOP-BUGIS", "name": "Bugis", "under": "RETAIL"}),
        "u2",
    )
    .await;
    ok(
        g,
        "unit.add",
        json!({"code": "WHOLESALE", "name": "Wholesale"}),
        "u3",
    )
    .await;
    for (code, kind, unit) in [
        ("LOC-BUGIS", "quantity", Some("SHOP-BUGIS")),
        ("LOC-WH", "quantity", Some("WHOLESALE")),
        ("BND-SUPPLIERS", "boundary", None),
        ("BND-CUSTOMERS", "boundary", None),
    ] {
        let mut inputs = json!({"code": code, "name": code, "kind": kind});
        if let Some(unit) = unit {
            inputs["unit"] = json!(unit);
        }
        ok(g, "account.add", inputs, code).await;
    }
    ok(
        g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38-BLK"}]}),
        "SHOE",
    )
    .await;
    ok(
        g,
        "variant.add",
        json!({"item": "SHOE", "sku": "SHOE-39-BLK"}),
        "v39",
    )
    .await;
    ok(
        g,
        "variant.close",
        json!({"sku": "SHOE-39-BLK"}),
        "v39-close",
    )
    .await;
    for (to, key) in [("LOC-BUGIS", "in-bugis"), ("LOC-WH", "in-wh")] {
        ok(
            g,
            "journal.post",
            json!({"kind": "quantity", "lines": [
                {"account": "BND-SUPPLIERS", "sku": "SHOE-38-BLK", "quantity": "-5"},
                {"account": to, "sku": "SHOE-38-BLK", "quantity": "5"}
            ]}),
            key,
        )
        .await;
    }
    for (code, role, unit) in [
        ("staff", "staff", Some("SHOP-BUGIS")),
        ("acct", "accountant", None),
    ] {
        ok(
            g,
            "actor.add",
            json!({"code": code, "kind": "person"}),
            &format!("a-{code}"),
        )
        .await;
        let mut grant = json!({"actor": code, "role": role});
        if let Some(unit) = unit {
            grant["units"] = json!([unit]);
        }
        ok(g, "role.grant", grant, &format!("g-{code}")).await;
    }
    ok(
        g,
        "rule.set",
        json!({"code": "sale.big", "applies_to": "group:journal", "effect": "approval",
               "fact": "amount_minor", "currency": "SGD", "over": "50000", "roles": ["staff"]}),
        "r1",
    )
    .await;
    ok(
        g,
        "rule.set",
        json!({"code": "sale.small", "applies_to": "group:journal", "effect": "warn",
               "fact": "amount_minor", "currency": "SGD", "over": "100"}),
        "r2",
    )
    .await;
}

async fn describe(g: &Gate, who: &str) -> Value {
    let reply = g
        .read_as(&person(who), "business.describe", &Map::new())
        .await;
    assert!(reply.is_ok(), "{who}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn codes(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap_or_else(|| panic!("not a list: {list}"))
        .iter()
        .map(|one| one["code"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// The names `may` lists, and the entry of one name.
fn may<'a>(seen: &'a Value, name: &str) -> Option<&'a Value> {
    seen["may"]
        .as_array()
        .unwrap_or_else(|| panic!("no may: {seen}"))
        .iter()
        .find(|m| m["name"] == json!(name))
}

#[tokio::test]
async fn set_024_business_describe_says_what_there_is_and_what_the_caller_may_do() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;

    let seen = describe(&g, "staff").await;
    assert_eq!(seen["business"]["name"], json!("Bugis Shoes"), "{seen}");
    assert_eq!(
        seen["business"]["time_zone"],
        json!("Asia/Singapore"),
        "{seen}"
    );
    assert!(
        codes(&seen["units"]).contains(&"SHOP-BUGIS".to_string()),
        "{seen}"
    );
    // the accounts within staff's sight, by kind, the empty customers' boundary among them; not the warehouse's
    assert_eq!(
        codes(&seen["accounts"]["quantity"]),
        ["LOC-BUGIS"],
        "{seen}"
    );
    assert_eq!(
        codes(&seen["accounts"]["boundary"]),
        ["BND-CUSTOMERS", "BND-SUPPLIERS"],
        "{seen}"
    );
    assert_eq!(seen["accounts"]["money"], json!([]), "{seen}");
    assert_eq!(
        seen["accounts"]["quantity"][0]["unit"],
        json!("SHOP-BUGIS"),
        "{seen}"
    );
    // the item with its open SKU only, so a SKU named in a request is found here
    assert_eq!(
        seen["items"],
        json!([{"code": "SHOE", "name": "Shoe", "skus": ["SHOE-38-BLK"]}]),
        "{seen}"
    );
    assert!(seen.get("more_items").is_none_or(Value::is_null), "{seen}");
    // the rule that holds; the one that only warns holds nothing
    assert_eq!(codes(&seen["held_by"]), ["sale.big"], "{seen}");
    assert_eq!(
        seen["held_by"][0]["applies_to"],
        json!("group:journal"),
        "{seen}"
    );
    assert!(
        seen["held_by"][0]["words"]
            .as_str()
            .is_some_and(|w| !w.is_empty()),
        "{seen}"
    );
    // what staff may do (the starter role): add customers only, and read; never post, never the owner's set-up
    assert_eq!(
        may(&seen, "party.add").map(|m| m["only"].clone()),
        Some(json!({"roles": ["customer"]})),
        "{seen}"
    );
    assert!(may(&seen, "account.list").is_some(), "{seen}");
    for owners in [
        "journal.post",
        "role.grant",
        "rule.set",
        "field.add",
        "account.add",
    ] {
        assert!(may(&seen, owners).is_none(), "{owners}: {seen}");
    }

    // the accountant sees both units' accounts
    let accountant = describe(&g, "acct").await;
    assert_eq!(
        codes(&accountant["accounts"]["quantity"]),
        ["LOC-BUGIS", "LOC-WH"],
        "{accountant}"
    );

    // the owner may run the set-up, but never the job's or the installer's own commands
    let owner = describe(&g, "owner").await;
    assert!(
        may(&owner, "rule.set").is_some() && may(&owner, "role.grant").is_some(),
        "{owner}"
    );
    for theirs in [
        "pack.begin",
        "rule.install",
        "reconcile.report",
        "audit.checkpoint",
    ] {
        assert!(may(&owner, theirs).is_none(), "{theirs}: {owner}");
    }
    assert!(
        may(&owner, "rule.set")
            .is_some_and(|m| m.get("propose").is_none_or(|p| p == &json!(false))),
        "{owner}"
    );

    // past fifty items: the first fifty by code, then how many there are and the read for the rest
    for n in 1..=50 {
        let code = format!("ITEM-{n:02}");
        ok(
            &g,
            "item.add",
            json!({"code": code, "name": code, "variants": [{"sku": format!("{code}-1")}]}),
            &code,
        )
        .await;
    }
    let many = describe(&g, "acct").await;
    let items = codes(&many["items"]);
    assert_eq!(items.len(), 50, "{many}");
    assert_eq!(items[0], "ITEM-01", "by code: {items:?}");
    assert_eq!(
        many["more_items"],
        json!({"count": 51, "read": "record list --type item"}),
        "{many}"
    );

    // an actor with no grant: refused
    ok(
        &g,
        "actor.add",
        json!({"code": "nobody", "kind": "person"}),
        "a-nobody",
    )
    .await;
    let reply = g
        .read_as(&person("nobody"), "business.describe", &Map::new())
        .await;
    assert_eq!(
        reply.error_body().map(|e| e.code),
        Some(ErrorCode::Forbidden),
        "{reply:?}"
    );
}

#[tokio::test]
async fn an_agent_s_describe_is_what_it_and_its_person_may_both_do() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    // mei, staff at Bugis; her agent, a back-office agent everywhere: the agent may do what mei may, no more
    ok(
        &g,
        "actor.add",
        json!({"code": "mei", "kind": "person"}),
        "a-mei",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "mei", "role": "staff", "units": ["SHOP-BUGIS"]}),
        "g-mei",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "mei-agent", "kind": "agent", "for": "mei"}),
        "a-mei-agent",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "mei-agent", "role": "back-office-agent", "units": ["ROOT"]}),
        "g-mei-agent",
    )
    .await;
    let agent = Principal {
        actor: "mei-agent".into(),
        kind: "agent".into(),
        on_behalf_of: Some("mei".into()),
    };
    let reply = g.read_as(&agent, "business.describe", &Map::new()).await;
    assert!(reply.is_ok(), "{reply:?}");
    let seen = reply.result_value().unwrap().clone();
    // the agent may post (group journal) but mei may not (staff): not listed; what both may read is
    assert!(may(&seen, "journal.post").is_none(), "{seen}");
    assert!(may(&seen, "role.grant").is_none(), "{seen}");
    assert!(may(&seen, "account.list").is_some(), "{seen}");
    // staff's sight is the agent's
    assert_eq!(
        codes(&seen["accounts"]["quantity"]),
        ["LOC-BUGIS"],
        "{seen}"
    );
}
