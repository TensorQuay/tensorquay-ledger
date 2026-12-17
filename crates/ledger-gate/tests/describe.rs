//! Tests of what `tql` asks of the gate (milestone M4, task 8: CLI-011 describe, CLI-021 status, CLI-013 paging).
//! Written before the code, from `docs/design/m4-gate-tql.md`, section 9 ("Task 8 in detail").
//!
//! As these tests use them:
//!   Gate::describe(name): a command's or a read's definition with its inputs, its permission ({resource, group, all}),
//!     the live rules that apply to it (code, layer, effect, words), an example in tql's words, the error codes it can
//!     give with their exit codes, and the registry version. An unknown name is invalid (exit 4).
//!   status.get: the schema version, the registry version, the last event (seq, command, recorded_at), the last chain
//!     verification this gate answered (at, ok; null before any), the last backup (null: none yet).
//!   event.list {limit, cursor, fields}: a page; `next_cursor` while there may be more; with the cursor, the next page,
//!     without a gap or a repeat; `fields` keeps only those fields of each event.

use ledger_api::{CommandRequest, ErrorCode};
use ledger_gate::Gate;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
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

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn read(g: &Gate, name: &str, inputs: Value) -> Value {
    let reply = g
        .read(name, &inputs.as_object().cloned().unwrap_or_default())
        .await;
    assert!(reply.is_ok(), "{name}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn codes(errors: &Value) -> Vec<(String, i64)> {
    errors
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["code"].as_str().unwrap().to_string(),
                e["exit"].as_i64().unwrap(),
            )
        })
        .collect()
}

#[tokio::test]
async fn cli_011_describe_a_command_with_its_permission_rules_example_and_errors() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "rule.set",
        json!({"code": "journal.limit", "applies_to": "group:journal", "effect": "approval",
               "fact": "amount_minor", "currency": "SGD", "over": "50000", "roles": ["manager"]}),
        "r1",
    )
    .await;
    ok(
        &g,
        "rule.set",
        json!({"code": "accounts.many", "applies_to": "command:account.add", "effect": "warn",
               "fact": "quantity", "over": "1000"}),
        "r2",
    )
    .await;
    let described = g.describe("journal.post").await.unwrap();
    assert_eq!(described["name"], "journal.post");
    assert_eq!(described["kind"], "command");
    assert!(
        described["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["name"] == "lines")
    );
    assert_eq!(
        described["permission"],
        json!({"resource": "command:journal.post", "group": "group:journal", "all": "group:*"})
    );
    let rules = described["rules"].as_array().unwrap();
    assert_eq!(rules.len(), 1, "only the rule that applies: {rules:?}");
    assert_eq!(rules[0]["code"], "journal.limit");
    assert_eq!(rules[0]["layer"], "business");
    assert_eq!(
        rules[0]["words"],
        "journal.limit: a journal command over SGD 500.00 by a manager needs approval"
    );
    let example = described["example"].as_str().unwrap();
    assert!(example.starts_with("tql journal post "), "{example}");
    assert!(
        example.contains("--kind ") && example.contains("--line "),
        "every required input: {example}"
    );
    assert_eq!(
        codes(&described["errors"]),
        vec![
            ("ok".into(), 0),
            ("error".into(), 1),
            ("refused".into(), 2),
            ("needs_approval".into(), 3),
            ("invalid".into(), 4),
            ("forbidden".into(), 5),
            ("conflict".into(), 6)
        ]
    );
    assert_eq!(described["registry_version"], ledger_gate::REGISTRY_VERSION);
}

#[tokio::test]
async fn describe_a_read_and_a_name_that_does_not_exist() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let described = g.describe("balance.list").await.unwrap();
    assert_eq!(described["kind"], "read");
    assert_eq!(described["permission"]["resource"], "read:balance.list");
    assert_eq!(
        codes(&described["errors"]),
        vec![
            ("ok".into(), 0),
            ("error".into(), 1),
            ("invalid".into(), 4),
            ("forbidden".into(), 5)
        ]
    );
    assert!(
        described["example"]
            .as_str()
            .unwrap()
            .starts_with("tql balance list")
    );
    let missing = g.describe("journal.burn").await.unwrap_err();
    assert_eq!(missing.code, ErrorCode::Invalid);
    assert!(
        missing.message.contains("journal.burn"),
        "{}",
        missing.message
    );
}

#[tokio::test]
async fn cli_021_status_gives_versions_the_last_event_and_the_last_verification() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let before = read(&g, "status.get", json!({})).await;
    // the newest migration built into the program, not a number written here: each new migration changed it (M5, 1b)
    let newest = ledger_kernel::migrations().last().unwrap().0;
    assert_eq!(before["schema_version"], newest);
    assert_eq!(before["registry_version"], ledger_gate::REGISTRY_VERSION);
    assert_eq!(
        before["last_verification"],
        Value::Null,
        "none since the gate opened"
    );
    assert_eq!(before["last_backup"], Value::Null, "none yet");
    ok(
        &g,
        "account.add",
        json!({"code": "CASH", "name": "Cash", "kind": "money", "currency": "SGD"}),
        "a1",
    )
    .await;
    let after = read(&g, "status.get", json!({})).await;
    assert_eq!(after["last_event"]["command"], "account.add");
    assert!(after["last_event"]["seq"].as_i64().unwrap() >= 1);
    assert!(after["last_event"]["recorded_at"].is_string());
    read(&g, "audit.verify", json!({})).await;
    let verified = read(&g, "status.get", json!({})).await;
    assert_eq!(verified["last_verification"]["ok"], true);
    assert!(verified["last_verification"]["at"].is_string());
}

#[tokio::test]
async fn set_021_status_names_the_business_its_zone_its_day_and_its_offset() {
    // M7, task 7b: `tql setup` names the profile after the business, offers tomorrow by the business's clock, and
    // writes each opening's time with the business's offset
    for (zone, offset) in [
        ("Asia/Singapore", "+08:00"),
        ("Asia/Kolkata", "+05:30"),
        ("America/Bogota", "-05:00"),
    ] {
        let db = TestDb::fresh().await;
        let id: String = sqlx::query(
            "insert into foundation.business (name, time_zone) values ('Bugis Shoes', $1) returning id::text",
        )
        .bind(zone)
        .fetch_one(&db.owner)
        .await
        .unwrap()
        .get(0);
        sqlx::query("insert into foundation.actor (business_id, code, kind) values ($1::uuid, 'owner', 'person')")
            .bind(&id)
            .execute(&db.owner)
            .await
            .unwrap();
        let g = Gate::open(db.app.clone()).await.unwrap();
        let today = |db: &TestDb| {
            let pool = db.owner.clone();
            async move {
                sqlx::query_scalar::<_, String>(
                    "select ((pg_catalog.now() at time zone $1)::date)::text",
                )
                .bind(zone)
                .fetch_one(&pool)
                .await
                .unwrap()
            }
        };
        let before = today(&db).await;
        let status = read(&g, "status.get", json!({})).await;
        let after = today(&db).await;
        let business = &status["business"];
        assert_eq!(business["name"], "Bugis Shoes", "{zone}");
        assert_eq!(business["time_zone"], zone);
        assert_eq!(business["utc_offset"], offset, "{zone}");
        let day = business["today"].as_str().unwrap_or_default();
        assert!(
            day == before || day == after,
            "{zone}: {day} is the business's today"
        );
        assert_eq!(
            business.as_object().map(|business| business.len()),
            Some(4),
            "nothing else of the business: {business}"
        );
    }
}

#[tokio::test]
async fn cli_013_a_page_of_events_only_its_fields_and_a_cursor_without_gap_or_repeat() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    for n in 0..30 {
        ok(
            &g,
            "account.add",
            json!({"code": format!("A{n:02}"), "name": format!("Account {n}"), "kind": "quantity"}),
            &format!("k{n}"),
        )
        .await;
    }
    let mut seen: Vec<i64> = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut inputs = json!({"limit": 10, "fields": ["seq", "command"]});
        if let Some(cursor) = &cursor {
            inputs["cursor"] = json!(cursor);
        }
        let page = read(&g, "event.list", inputs).await;
        let events = page["events"].as_array().unwrap();
        assert!(events.len() <= 10);
        for event in events {
            let keys: Vec<&String> = event.as_object().unwrap().keys().collect();
            assert_eq!(keys, vec!["command", "seq"], "only those fields: {event}");
            seen.push(event["seq"].as_i64().unwrap());
        }
        match page["next_cursor"].as_str() {
            Some(next) => {
                assert!(next.starts_with("tqc1."), "opaque: {next}");
                cursor = Some(next.to_string());
            }
            None => break,
        }
        assert!(seen.len() <= 40, "the pages end");
    }
    let all: Vec<i64> = read(&g, "event.list", json!({"limit": 1000})).await["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["seq"].as_i64().unwrap())
        .collect();
    assert_eq!(seen, all, "every event once, in order");
    assert!(seen.len() >= 30);
    let bad = g
        .read(
            "event.list",
            &json!({"cursor": "not-a-cursor"})
                .as_object()
                .cloned()
                .unwrap_or_default(),
        )
        .await;
    assert_eq!(bad.exit_code(), 4, "{bad:?}");
}
