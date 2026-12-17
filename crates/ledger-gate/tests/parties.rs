//! Tests of parties (milestone M2, task 1: cases KER-010, KER-031, EVT-005, EVT-016), through the gate. Written before
//! the code.
//!
//! The commands and the read, as these tests use them:
//!   party.add    {code, kind: person|organisation, name, roles: [role...], phone?, email?, effective_at?}
//!   party.update {code, name?, phone?, email?, effective_at?}      a new version; the one before is superseded
//!   record.get   {type: party, code, as_of?}                         the version in force at that time
//! A party's name, phone and email are personal: they live only in its versions, never in an event.

use ledger_api::{CommandRequest, ErrorCode};
use ledger_gate::Gate;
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

fn alice() -> Value {
    json!({"code": "P-ALICE", "kind": "person", "name": "Alice Tan", "roles": ["customer"],
           "phone": "+65 9000 0001", "email": "alice@example.com", "effective_at": "2026-12-01T09:00:00+08:00"})
}

async fn get(g: &Gate, code: &str, as_of: Option<&str>) -> Value {
    let mut inputs = Map::new();
    inputs.insert("type".into(), json!("party"));
    inputs.insert("code".into(), json!(code));
    if let Some(at) = as_of {
        inputs.insert("as_of".into(), json!(at));
    }
    let reply = g.read("record.get", &inputs).await;
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap().clone()
}

async fn one(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query(sql).fetch_one(&db.owner).await.unwrap().get(0)
}

#[tokio::test]
async fn ker_010_a_party_has_versions_and_the_one_in_force_is_read_as_of_a_time() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let added = g
        .run("party.add", &request(alice()), Some("p1"), false)
        .await;
    assert!(added.is_ok(), "{added:?}");
    let renamed = g
        .run(
            "party.update",
            &request(json!({"code": "P-ALICE", "name": "Alice Lim", "effective_at": "2026-12-02T09:00:00+08:00"})),
            Some("p2"),
            false,
        )
        .await;
    assert!(renamed.is_ok(), "{renamed:?}");

    let then = get(&g, "P-ALICE", Some("2026-12-01T18:00:00+08:00")).await;
    assert_eq!(then["found"], true);
    assert_eq!(then["record"]["name"], "Alice Tan");
    assert_eq!(then["record"]["version"], 1);
    let now = get(&g, "P-ALICE", None).await;
    assert_eq!(now["record"]["name"], "Alice Lim");
    assert_eq!(now["record"]["version"], 2);
    assert_eq!(
        now["record"]["phone"], "+65 9000 0001",
        "what the update did not give is kept"
    );
    assert_eq!(now["record"]["roles"], json!(["customer"]));

    assert_eq!(
        one(&db, "select count(*) from kernel.party_version").await,
        2
    );
    assert_eq!(
        one(
            &db,
            "select count(*) from kernel.party_version where superseded_by_event_id is null"
        )
        .await,
        1,
        "one current version"
    );
}

#[tokio::test]
async fn evt_016_as_of_a_time_before_it_existed_it_is_not_found() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    g.run("party.add", &request(alice()), Some("p1"), false)
        .await;
    let before = get(&g, "P-ALICE", Some("2026-11-30T18:00:00+08:00")).await;
    assert_eq!(before["found"], false, "{before}");
    assert!(before.get("record").is_none_or(Value::is_null), "{before}");
}

#[tokio::test]
async fn evt_005_no_personal_value_is_kept_in_an_event() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let added = g
        .run("party.add", &request(alice()), Some("p1"), false)
        .await;
    let party_id = added.result_value().unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    g.run(
        "party.update",
        &request(json!({"code": "P-ALICE", "phone": "+65 9000 0002", "effective_at": "2026-12-03T09:00:00+08:00"})),
        Some("p2"),
        false,
    )
    .await;

    let events: Vec<String> =
        sqlx::query("select inputs::text || ' | ' || result::text from kernel.event order by seq")
            .fetch_all(&db.owner)
            .await
            .unwrap()
            .iter()
            .map(|row| row.get(0))
            .collect();
    assert_eq!(events.len(), 2);
    for event in &events {
        for personal in [
            "Alice Tan",
            "+65 9000 0001",
            "+65 9000 0002",
            "alice@example.com",
        ] {
            assert!(
                !event.contains(personal),
                "an event holds {personal}: {event}"
            );
        }
        let inputs = event.split(" | ").next().unwrap();
        assert!(
            inputs.contains(&party_id),
            "the event names the record by its id: {event}"
        );
    }
}

#[tokio::test]
async fn a_repeat_of_a_command_with_personal_inputs_is_still_recognised() {
    // the event no longer holds the inputs as sent, so the gate compares a digest of them
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let first = g
        .run("party.add", &request(alice()), Some("p1"), false)
        .await;
    let again = g
        .run("party.add", &request(alice()), Some("p1"), false)
        .await;
    assert!(again.is_replayed(), "{again:?}");
    assert_eq!(again.result_value(), first.result_value());
    let mut other = alice();
    other["phone"] = json!("+65 9000 0009");
    let conflict = g.run("party.add", &request(other), Some("p1"), false).await;
    assert_eq!(
        conflict.error_body().unwrap().code,
        ErrorCode::Conflict,
        "{conflict:?}"
    );
    assert_eq!(one(&db, "select count(*) from kernel.event").await, 1);
}

#[tokio::test]
async fn ker_031_a_party_role_is_data() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let mut patient = alice();
    patient["roles"] = json!(["patient"]);
    let refused = g
        .run("party.add", &request(patient.clone()), Some("r1"), false)
        .await;
    assert_eq!(
        refused.error_body().unwrap().code,
        ErrorCode::Invalid,
        "{refused:?}"
    );
    assert!(
        refused.error_body().unwrap().message.contains("patient"),
        "{refused:?}"
    );

    // a pack (later) or the owner adds the role as a row: no change to the kernel
    sqlx::query("insert into kernel.party_role_kind (business_id, role) select id, 'patient' from foundation.business")
        .execute(&db.owner)
        .await
        .unwrap();
    let added = g
        .run("party.add", &request(patient), Some("r2"), false)
        .await;
    assert!(added.is_ok(), "{added:?}");
    for role in ["customer", "supplier", "employee", "own_business"] {
        let shipped: i64 =
            sqlx::query("select count(*) from kernel.party_role_kind where role = $1")
                .bind(role)
                .fetch_one(&db.owner)
                .await
                .unwrap()
                .get(0);
        assert_eq!(shipped, 1, "the core ships the role {role}");
    }
}

#[tokio::test]
async fn a_party_code_is_used_once_and_an_unknown_party_is_named() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    g.run("party.add", &request(alice()), Some("p1"), false)
        .await;
    let twice = g
        .run("party.add", &request(alice()), Some("p2"), false)
        .await;
    assert_eq!(
        twice.error_body().unwrap().code,
        ErrorCode::Refused,
        "{twice:?}"
    );
    assert_eq!(
        twice.error_body().unwrap().rule.as_ref().unwrap().id,
        "record.code-unique"
    );
    let nobody = g
        .run(
            "party.update",
            &request(json!({"code": "P-NOBODY", "name": "X"})),
            Some("p3"),
            false,
        )
        .await;
    assert_eq!(
        nobody.error_body().unwrap().code,
        ErrorCode::Invalid,
        "{nobody:?}"
    );
    assert!(
        nobody.error_body().unwrap().message.contains("P-NOBODY"),
        "{nobody:?}"
    );
    let empty = g
        .run(
            "party.update",
            // dated after the first version, so that only "it gives nothing" can refuse it
            &request(json!({"code": "P-ALICE", "effective_at": "2026-12-03T09:00:00+08:00"})),
            Some("p4"),
            false,
        )
        .await;
    assert_eq!(
        empty.error_body().unwrap().code,
        ErrorCode::Invalid,
        "an update that changes nothing: {empty:?}"
    );
    assert!(
        empty
            .error_body()
            .unwrap()
            .message
            .contains("name, phone or email"),
        "{empty:?}"
    );
}

/// Since M6, task 7a (decision 0011) a change may take effect before a scheduled version, and is carried into it; one
/// before the party's first version is still refused, and nothing is written.
#[tokio::test]
async fn a_version_cannot_take_effect_before_the_party_existed() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    g.run("party.add", &request(alice()), Some("p1"), false)
        .await;
    let earlier = g
        .run(
            "party.update",
            &request(json!({"code": "P-ALICE", "name": "Alice Lim", "effective_at": "2026-11-30T09:00:00+08:00"})),
            Some("p2"),
            false,
        )
        .await;
    assert_eq!(
        earlier.error_body().unwrap().code,
        ErrorCode::Invalid,
        "{earlier:?}"
    );
    assert!(
        earlier
            .error_body()
            .unwrap()
            .message
            .contains("before the party's first version"),
        "{earlier:?}"
    );
    assert_eq!(
        one(&db, "select count(*) from kernel.party_version").await,
        1,
        "nothing written"
    );
}

#[tokio::test]
async fn the_service_role_cannot_write_the_party_tables() {
    let db = TestDb::fresh().await;
    for table in ["party", "party_version", "party_role", "party_role_kind"] {
        let sql = format!(
            "select has_table_privilege('kernel.{table}', 'insert') or has_table_privilege('kernel.{table}', 'update') or has_table_privilege('kernel.{table}', 'delete')"
        );
        let can: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&db.app)
            .await
            .unwrap();
        assert!(!can, "the service role may write kernel.{table}");
    }
}
