//! Tests of a company profile's export at the gate (milestone M7, task 7a). Written before the code, from
//! `docs/design/m7-shared-services.md`, "Task 7 in detail".
//!
//! As these tests use it:
//!   profile.export (read) {}   the business's own set-up, as the sections of a profile: each object as the command
//!                   that makes it takes it; nothing the core or a pack made; no person, no party; answers
//!                   {profile: {profile: {name, format, exported_at}, requires?, units?, dimensions?, ...}}

use ledger_api::{CommandRequest, Reply};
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

async fn business(db: &TestDb) {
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
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn export(g: &Gate, who: &str) -> Reply {
    let principal = if who == "owner" {
        Principal::built_in("owner")
    } else {
        Principal {
            actor: who.into(),
            kind: "person".into(),
            on_behalf_of: None,
        }
    };
    g.read_as(&principal, "profile.export", &Map::new()).await
}

/// The entries of a section, each cut to the inputs named.
fn cut(profile: &Value, section: &str, names: &[&str]) -> Vec<Value> {
    profile[section]
        .as_array()
        .unwrap_or_else(|| panic!("no section {section}: {profile}"))
        .iter()
        .map(|entry| {
            Value::Object(
                names
                    .iter()
                    .filter_map(|name| {
                        entry
                            .get(*name)
                            .map(|value| (name.to_string(), value.clone()))
                    })
                    .collect(),
            )
        })
        .collect()
}

/// A business set up by hand, a little of everything a set-up holds, with some of it changed after: the export holds
/// each object as it is now, as the command that makes it takes it; nothing the core made, no person, no party.
#[tokio::test]
async fn set_004_the_export_holds_the_business_s_own_set_up_as_it_is_now() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    // units: one renamed, one under it, one closed
    ok(
        &g,
        "unit.add",
        json!({"code": "RETAIL", "name": "Retail"}),
        "u-1",
    )
    .await;
    ok(
        &g,
        "unit.add",
        json!({"code": "SHOP-1", "name": "Bugis shop", "under": "RETAIL"}),
        "u-2",
    )
    .await;
    ok(
        &g,
        "unit.add",
        json!({"code": "SHOP-OLD", "name": "Old shop"}),
        "u-3",
    )
    .await;
    ok(
        &g,
        "unit.update",
        json!({"unit": "RETAIL", "name": "Retail shops"}),
        "u-4",
    )
    .await;
    ok(&g, "unit.close", json!({"unit": "SHOP-OLD"}), "u-5").await;
    // a dimension and its value
    ok(
        &g,
        "dimension.define",
        json!({"code": "channel", "name": "Channel"}),
        "d-1",
    )
    .await;
    ok(
        &g,
        "dimvalue.add",
        json!({"dimension": "channel", "code": "shop", "name": "In the shop"}),
        "d-2",
    )
    .await;
    // a role and its permission, the permission set again with another scope
    ok(
        &g,
        "role.add",
        json!({"code": "cashier", "name": "Cashier"}),
        "r-1",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "cashier", "resource": "group:journal", "scope": "all"}),
        "p-1",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "cashier", "resource": "group:journal", "scope": "unit"}),
        "p-2",
    )
    .await;
    // an account
    ok(
        &g,
        "account.add",
        json!({"code": "TILL", "name": "Till", "kind": "money", "currency": "SGD"}),
        "a-1",
    )
    .await;
    // fields: one as added, one renamed, one retired
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "tier", "data_type": "choice",
                               "allowed_values": ["gold", "silver"]}),
        "f-1",
    )
    .await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "season", "data_type": "text"}),
        "f-2",
    )
    .await;
    ok(
        &g,
        "field.rename",
        json!({"record_type": "item", "name": "season", "new_name": "collection"}),
        "f-3",
    )
    .await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "old_code", "data_type": "text"}),
        "f-4",
    )
    .await;
    ok(
        &g,
        "field.retire",
        json!({"record_type": "item", "name": "old_code"}),
        "f-5",
    )
    .await;
    // a measure of the business's own, a saved report saved twice
    ok(
        &g,
        "measure.define",
        json!({"code": "avg_line", "expression": "amount_total / line_count"}),
        "m-1",
    )
    .await;
    ok(
        &g,
        "report.save",
        json!({"code": "lines", "measures": ["line_count"]}),
        "s-1",
    )
    .await;
    ok(
        &g,
        "report.save",
        json!({"code": "lines", "measures": ["line_count", "avg_line"]}),
        "s-2",
    )
    .await;
    // a rate table, its row, a calculation
    ok(
        &g,
        "ratetable.define",
        json!({"code": "bonus", "name": "Bonus by tier", "keys": {"tier": "text"},
                                      "values": {"rate": "number"}}),
        "t-1",
    )
    .await;
    ok(
        &g,
        "raterow.set",
        json!({"table": "bonus", "keys": {"tier": "gold"}, "values": {"rate": "2"},
                                 "valid_from": "2026-01-01"}),
        "t-2",
    )
    .await;
    // a rule of the business's own
    let rule = json!({"code": "big.post", "applies_to": "group:journal", "effect": "approval",
                      "condition": "amount > 500.00", "currency": "SGD", "roles": ["manager"]});
    ok(&g, "rule.set", rule.clone(), "rule-1").await;
    // retired and closed: left out
    ok(
        &g,
        "dimension.define",
        json!({"code": "season", "name": "Season"}),
        "z-1",
    )
    .await;
    ok(
        &g,
        "dimension.retire",
        json!({"dimension": "season"}),
        "z-2",
    )
    .await;
    ok(
        &g,
        "dimvalue.add",
        json!({"dimension": "channel", "code": "web", "name": "Online"}),
        "z-3",
    )
    .await;
    ok(
        &g,
        "dimvalue.close",
        json!({"dimension": "channel", "code": "web"}),
        "z-4",
    )
    .await;
    ok(
        &g,
        "measure.define",
        json!({"code": "gone", "expression": "line_count"}),
        "z-5",
    )
    .await;
    ok(&g, "measure.retire", json!({"code": "gone"}), "z-6").await;
    ok(
        &g,
        "rule.set",
        json!({"code": "old.rule", "applies_to": "group:journal", "effect": "warn",
                              "condition": "amount > 1.00", "currency": "SGD"}),
        "z-7",
    )
    .await;
    ok(&g, "rule.retire", json!({"code": "old.rule"}), "z-8").await;
    // what is not set-up: a person and a party
    ok(
        &g,
        "actor.add",
        json!({"code": "mei", "kind": "person"}),
        "x-1",
    )
    .await;
    ok(
        &g,
        "party.add",
        json!({"code": "C-0001", "kind": "person", "name": "Aisha Rahman", "roles": ["customer"]}),
        "x-2",
    )
    .await;

    let reply = export(&g, "owner").await;
    assert!(reply.is_ok(), "{reply:?}");
    let profile = reply.result_value().unwrap()["profile"].clone();
    assert_eq!(
        json!([profile["profile"]["name"], profile["profile"]["format"]]),
        json!(["Bugis Shoes", 1])
    );
    assert!(profile["profile"]["exported_at"].is_string(), "{profile}");
    assert!(
        profile.get("requires").is_none(),
        "no pack installed: {profile}"
    );
    assert_eq!(
        cut(&profile, "units", &["code", "name", "under"]),
        vec![
            json!({"code": "RETAIL", "name": "Retail shops", "under": "ROOT"}),
            json!({"code": "SHOP-1", "name": "Bugis shop", "under": "RETAIL"}),
        ]
    );
    assert_eq!(
        profile["dimensions"],
        json!([{"code": "channel", "name": "Channel"}])
    );
    assert_eq!(
        cut(
            &profile,
            "dimension_values",
            &["dimension", "code", "name", "under"]
        ),
        vec![json!({"dimension": "channel", "code": "shop", "name": "In the shop"})]
    );
    assert_eq!(
        profile["roles"],
        json!([{"code": "cashier", "name": "Cashier"}])
    );
    assert_eq!(
        cut(&profile, "permissions", &["role", "resource", "scope"]),
        vec![json!({"role": "cashier", "resource": "group:journal", "scope": "unit"})]
    );
    assert_eq!(
        profile["accounts"],
        json!([{"code": "TILL", "name": "Till", "kind": "money", "currency": "SGD"}])
    );
    assert_eq!(
        cut(
            &profile,
            "fields",
            &["record_type", "name", "data_type", "allowed_values"]
        ),
        vec![
            json!({"record_type": "party", "name": "tier", "data_type": "choice", "allowed_values": ["gold", "silver"]}),
            json!({"record_type": "item", "name": "collection", "data_type": "text"}),
        ]
    );
    assert_eq!(
        profile["measures"],
        json!([{"code": "avg_line", "expression": "amount_total / line_count"}])
    );
    assert_eq!(
        profile["reports"],
        json!([{"code": "lines", "measures": ["line_count", "avg_line"]}])
    );
    assert_eq!(
        profile["rate_tables"],
        json!([{"code": "bonus", "name": "Bonus by tier", "keys": {"tier": "text"}, "values": {"rate": "number"}}])
    );
    assert_eq!(
        cut(
            &profile,
            "rate_rows",
            &["table", "keys", "values", "valid_from"]
        ),
        vec![
            json!({"table": "bonus", "keys": {"tier": "gold"}, "values": {"rate": "2"}, "valid_from": "2026-01-01"})
        ]
    );
    assert_eq!(profile["rules"], json!([rule]));
    // nothing the core made, no person, no party
    let text = profile.to_string();
    for word in [
        "\"owner\"",
        "ROOT\",\"name",
        "amount_total\",\"expression",
        "mei",
        "Aisha",
        "C-0001",
    ] {
        assert!(!text.contains(word), "{word} in {profile}");
    }
    // a profile is applied through ledgerd, which gives the gate its digest: without one, refused
    let direct = g
        .run(
            "profile.apply",
            &request(json!({"profile": "[profile]"})),
            Some("direct"),
            false,
        )
        .await;
    assert_eq!(direct.exit_code(), 4, "{direct:?}");
    assert!(
        direct
            .error_body()
            .unwrap()
            .message
            .contains("through ledgerd"),
        "{direct:?}"
    );
    // who may not read the set-up
    ok(
        &g,
        "actor.add",
        json!({"code": "staff", "kind": "person"}),
        "a-staff",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "staff", "role": "staff", "units": ["ROOT"]}),
        "g-staff",
    )
    .await;
    assert_eq!(export(&g, "staff").await.exit_code(), 5);
    db.drop().await;
}
