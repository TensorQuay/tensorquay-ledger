//! Tests of field classes and the access log (milestone M3, task 7: case ACC-021, and the "personal fields" cells of
//! ACC-010 to ACC-015), through the gate and straight at the database. Written before the code, from
//! `docs/design/m3-access-structure.md`, section 5.4.
//!
//! As these tests use them:
//!   A party's name, phone and email are of class `personal`. A role holds a class by a permission `class:<name>`
//!   (`group:*` holds every class). The service role cannot read those columns of `kernel.party_version`; it reads
//!   `kernel.party_version_seen`, which gives them only to a session that holds `personal`, and nulls otherwise.
//!   A read that returns a personal value writes one row to `control.access_log`: who, which record, which classes,
//!   when. A read that returns none writes nothing.

use ledger_api::CommandRequest;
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

/// P-ALICE with her phone; the shop's people with the starter roles (fixtures, section 2.1).
async fn shop(g: &Gate) {
    ok(g, "party.add", json!({"code": "P-ALICE", "kind": "person", "name": "Alice Tan", "phone": "+65 8000 0001", "roles": ["customer"]}), "p1").await;
    ok(
        g,
        "unit.add",
        json!({"code": "RETAIL", "name": "Retail"}),
        "u1",
    )
    .await;
    for (code, kind, role, for_person) in [
        ("mgr", "person", "manager", None),
        ("staff", "person", "staff", None),
        ("acct", "person", "accountant", None),
        ("agent-a", "agent", "assistant-agent", Some("staff")),
        ("agent-c", "agent", "assistant-agent", Some("acct")),
    ] {
        let mut actor = json!({"code": code, "kind": kind});
        if let Some(for_person) = for_person {
            actor["for"] = json!(for_person);
        }
        ok(g, "actor.add", actor, &format!("a-{code}")).await;
        ok(
            g,
            "role.grant",
            json!({"actor": code, "role": role, "units": ["RETAIL"]}),
            &format!("g-{code}"),
        )
        .await;
    }
}

async fn alice(g: &Gate, who: &Principal) -> Value {
    let mut inputs = Map::new();
    inputs.insert("type".into(), json!("party"));
    inputs.insert("code".into(), json!("P-ALICE"));
    let reply = g.read_as(who, "record.get", &inputs).await;
    assert!(reply.is_ok(), "{who:?} reads P-ALICE: {reply:?}");
    reply.result_value().unwrap()["record"].clone()
}

async fn logged(db: &TestDb, actor: &str) -> Vec<(String, String)> {
    sqlx::query(
        "select coalesce(l.subject, ''), coalesce(l.field_classes, '') from control.access_log l \
           join foundation.actor a on a.business_id = l.business_id and a.id = l.actor_id \
          where l.what = 'read-personal' and a.code = $1 order by l.seq",
    )
    .bind(actor)
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|row| (row.get(0), row.get(1)))
    .collect()
}

#[tokio::test]
async fn the_personal_fields_cells_of_the_table() {
    // ACC-010 to ACC-015: owner, manager, staff see personal fields; the accountant does not; an assistant agent as
    // its person
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    for who in [person("owner"), person("mgr"), person("staff")] {
        let record = alice(&g, &who).await;
        assert_eq!(
            (record["name"].as_str(), record["phone"].as_str()),
            (Some("Alice Tan"), Some("+65 8000 0001")),
            "{who:?}"
        );
    }
    let hidden = alice(&g, &person("acct")).await;
    assert!(
        hidden["name"].is_null() && hidden["phone"].is_null(),
        "the accountant sees no personal field: {hidden}"
    );
    assert_eq!(hidden["code"], "P-ALICE", "but the record itself: {hidden}");
    let agent = Principal {
        actor: "agent-a".into(),
        kind: "agent".into(),
        on_behalf_of: Some("staff".into()),
    };
    assert_eq!(
        alice(&g, &agent).await["phone"],
        "+65 8000 0001",
        "an assistant agent as its person"
    );
    // and no more than its person: the accountant's assistant agent holds personal, the accountant does not
    let agent_c = Principal {
        actor: "agent-c".into(),
        kind: "agent".into(),
        on_behalf_of: Some("acct".into()),
    };
    assert!(
        alice(&g, &agent_c).await["phone"].is_null(),
        "an agent sees no more than its person"
    );
}

#[tokio::test]
async fn acc_021_sensitive_reads_are_logged() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    alice(&g, &person("mgr")).await;
    let rows = logged(&db, "mgr").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(
        rows[0].0.contains("P-ALICE") && rows[0].1.contains("personal"),
        "{rows:?}"
    );
    let when: bool = sqlx::query_scalar("select at > now() - interval '1 minute' from control.access_log where what = 'read-personal'")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert!(when, "and when");
    // the accountant's read returns no personal value, so it is not logged
    alice(&g, &person("acct")).await;
    assert!(logged(&db, "acct").await.is_empty());
}

#[tokio::test]
async fn a_wrong_query_cannot_read_a_personal_column() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let denied = sqlx::query("select phone from kernel.party_version")
        .fetch_all(&db.app)
        .await;
    let code = match &denied {
        Err(sqlx::Error::Database(error)) => error.code().map(|c| c.to_string()),
        _ => None,
    };
    assert_eq!(
        code.as_deref(),
        Some("42501"),
        "the service role may not read the column: {denied:?}"
    );
    let mut tx = g.session(&person("acct")).await.unwrap();
    let phone: Option<String> = sqlx::query_scalar("select phone from kernel.party_version_seen")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(
        phone, None,
        "the view gives it only to a session that holds personal"
    );
    tx.rollback().await.unwrap();
    let mut tx = g.session(&person("mgr")).await.unwrap();
    let phone: Option<String> = sqlx::query_scalar("select phone from kernel.party_version_seen")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(phone.as_deref(), Some("+65 8000 0001"));
    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn a_class_is_held_by_permission() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    // the accountant's role is given personal: now the accountant sees it; and the business may take it away again
    ok(
        &g,
        "permission.set",
        json!({"role": "accountant", "resource": "class:personal"}),
        "c1",
    )
    .await;
    assert_eq!(alice(&g, &person("acct")).await["phone"], "+65 8000 0001");
    ok(
        &g,
        "permission.set",
        json!({"role": "accountant", "resource": "class:personal", "remove": true}),
        "c2",
    )
    .await;
    assert!(alice(&g, &person("acct")).await["phone"].is_null());
    let odd = g
        .run(
            "permission.set",
            &request(json!({"role": "accountant", "resource": "class:secret"})),
            Some("c3"),
            false,
        )
        .await;
    assert_eq!(
        odd.exit_code(),
        4,
        "a class the dictionary does not know: {odd:?}"
    );
}
