//! A change before a scheduled version is carried into it (milestone M6, task 7a; decision 0011). Written before the
//! code, from `docs/design/m6-foundation-exit.md`, "Task 7a in detail". Found by W2-011: a promotion scheduled for July
//! made every change before it impossible, a corrected day of joining among them.
//!
//! As these tests use it:
//!   A change that takes effect before the latest version is accepted. It applies from its own date and is carried into
//!   every version that starts after it, except for a field that version set itself. A change before the record's first
//!   version is refused (exit 4).

use ledger_api::{CommandRequest, Reply};
use ledger_gate::Gate;
use ledger_kernel::testing::TestDb;
use serde_json::{Map, Value, json};
use sqlx::Row;

const FORMULA: &str =
    "min(lookup(leave_days, record.grade).days + years_between(record.joined, period.start), 18)";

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
        "insert into foundation.business (name, time_zone) values ('Office Tiny', 'Asia/Singapore') returning id::text",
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

async fn run(g: &Gate, command: &str, inputs: Value, key: &str) -> Reply {
    g.run(command, &request(inputs), Some(key), false).await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// A value of a record as of a time, wherever the answer keeps it: with the core values, or with the business's own.
async fn value_of(g: &Gate, kind: &str, code: &str, as_of: &str, name: &str) -> Value {
    let mut inputs = Map::new();
    inputs.insert("type".into(), json!(kind));
    inputs.insert("code".into(), json!(code));
    inputs.insert("as_of".into(), json!(as_of));
    let reply = g.read("record.get", &inputs).await;
    assert!(reply.is_ok(), "{reply:?}");
    let record = reply.result_value().unwrap()["record"].clone();
    for place in [
        &record,
        &record["custom"],
        &record["fields"],
        &record["values"],
    ] {
        if let Some(found) = place.get(name) {
            return found.clone();
        }
    }
    panic!("no {name} in {record}")
}

/// The office world of task 8: P-MEI a G2 who joined on 15 March 2081, leave days G2 14 and G3 16, and the
/// entitlement with the given policy.
async fn office(g: &Gate, policy: &str) {
    ok(
        g,
        "account.add",
        json!({"code": "LEAVE-ANNUAL", "name": "Annual leave", "kind": "quantity"}),
        "set-a1",
    )
    .await;
    ok(
        g,
        "account.add",
        json!({"code": "BND-ENTITLEMENT", "name": "Entitlement", "kind": "boundary"}),
        "set-a2",
    )
    .await;
    ok(
        g,
        "item.add",
        json!({"code": "LEAVE", "name": "Leave", "kind": "day", "unit": "day", "variants": [{"sku": "LEAVE-DAY"}]}),
        "set-i1",
    )
    .await;
    ok(
        g,
        "field.add",
        json!({"record_type": "party", "name": "grade", "data_type": "choice", "allowed_values": ["G1", "G2", "G3"]}),
        "set-f1",
    )
    .await;
    ok(
        g,
        "field.add",
        json!({"record_type": "party", "name": "joined", "data_type": "date", "time_kind": "fact"}),
        "set-f2",
    )
    .await;
    ok(
        g,
        "party.add",
        json!({"code": "P-MEI", "kind": "person", "name": "Mei Lin", "roles": ["employee"], "grade": "G2",
               "joined": "2081-03-15", "effective_at": "2026-01-01T00:00:00+08:00"}),
        "set-p1",
    )
    .await;
    ok(
        g,
        "ratetable.define",
        json!({"code": "leave_days", "name": "Days of annual leave by grade",
               "keys": {"grade": "text"}, "values": {"days": "number"}}),
        "set-t1",
    )
    .await;
    for (grade, days, key) in [("G2", "14", "set-r1"), ("G3", "16", "set-r2")] {
        ok(
            g,
            "raterow.set",
            json!({"table": "leave_days", "keys": {"grade": grade}, "values": {"days": days},
                   "valid_from": "2026-01-01"}),
            key,
        )
        .await;
    }
    ok(
        g,
        "calculation.define",
        json!({"code": "leave_entitlement", "formula": FORMULA, "record_type": "party",
               "fields": ["grade", "joined"], "tables": ["leave_days"], "period": "year", "output_scale": 1,
               "on_input_change": policy, "valid_from": "2026-01-01"}),
        "set-c1",
    )
    .await;
}

async fn schedule_g3_from_july(g: &Gate) {
    ok(
        g,
        "party.update",
        json!({"code": "P-MEI", "grade": "G3", "effective_at": "2083-07-01T00:00:00+08:00"}),
        "promote",
    )
    .await;
}

#[tokio::test]
async fn a_change_before_a_scheduled_version_is_carried_into_it() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    ok(&g, "party.update", json!({"code": "P-MEI", "phone": "+65 8000 0001", "effective_at": "2026-02-01T00:00:00+08:00"}), "phone-1").await;
    schedule_g3_from_july(&g).await;
    // now (before July 2083): the day of joining corrected and a new phone
    ok(
        &g,
        "party.update",
        json!({"code": "P-MEI", "joined": "2080-03-15", "phone": "+65 8000 0002"}),
        "fix",
    )
    .await;
    let soon = "2083-01-15T00:00:00+08:00";
    let july = "2083-07-02T00:00:00+08:00";
    assert_eq!(value_of(&g, "party", "P-MEI", soon, "grade").await, "G2");
    assert_eq!(
        value_of(&g, "party", "P-MEI", soon, "joined").await,
        "2080-03-15"
    );
    assert_eq!(
        value_of(&g, "party", "P-MEI", soon, "phone").await,
        "+65 8000 0002"
    );
    assert_eq!(
        value_of(&g, "party", "P-MEI", july, "grade").await,
        "G3",
        "the scheduled grade stays"
    );
    assert_eq!(
        value_of(&g, "party", "P-MEI", july, "joined").await,
        "2080-03-15",
        "the correction is carried"
    );
    assert_eq!(
        value_of(&g, "party", "P-MEI", july, "phone").await,
        "+65 8000 0002",
        "the new phone is carried"
    );
    // before the change, as it was
    let before = "2026-06-01T00:00:00+08:00";
    assert_eq!(
        value_of(&g, "party", "P-MEI", before, "joined").await,
        "2081-03-15"
    );
    assert_eq!(
        value_of(&g, "party", "P-MEI", before, "phone").await,
        "+65 8000 0001"
    );
}

#[tokio::test]
async fn a_scheduled_version_keeps_what_it_set_itself() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    schedule_g3_from_july(&g).await;
    ok(
        &g,
        "party.update",
        json!({"code": "P-MEI", "grade": "G1"}),
        "demote",
    )
    .await;
    assert_eq!(
        value_of(&g, "party", "P-MEI", "2083-01-15T00:00:00+08:00", "grade").await,
        "G1"
    );
    assert_eq!(
        value_of(&g, "party", "P-MEI", "2083-07-02T00:00:00+08:00", "grade").await,
        "G3"
    );
}

#[tokio::test]
async fn a_change_before_the_record_existed_is_refused() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    let early = run(&g, "party.update", json!({"code": "P-MEI", "phone": "+65 8000 0009", "effective_at": "2025-06-01T00:00:00+08:00"}), "early").await;
    assert_eq!(early.exit_code(), 4, "{early:?}");
}

#[tokio::test]
async fn an_item_s_scheduled_name_keeps_a_unit_changed_before_it() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(&g, "item.add", json!({"code": "TEA", "name": "Tea", "kind": "good", "unit": "box", "effective_at": "2026-01-01T00:00:00+08:00",
        "variants": [{"sku": "TEA-1"}]}), "i1").await;
    ok(
        &g,
        "item.update",
        json!({"code": "TEA", "name": "Green tea", "effective_at": "2083-07-01T00:00:00+08:00"}),
        "rename",
    )
    .await;
    ok(
        &g,
        "item.update",
        json!({"code": "TEA", "unit": "tin"}),
        "unit",
    )
    .await;
    let july = "2083-07-02T00:00:00+08:00";
    assert_eq!(value_of(&g, "item", "TEA", july, "name").await, "Green tea");
    assert_eq!(value_of(&g, "item", "TEA", july, "unit").await, "tin");
    assert_eq!(
        value_of(&g, "item", "TEA", "2083-01-15T00:00:00+08:00", "name").await,
        "Tea"
    );
    assert_eq!(
        value_of(&g, "item", "TEA", "2083-01-15T00:00:00+08:00", "unit").await,
        "tin"
    );
}

#[tokio::test]
async fn a_join_date_corrected_before_a_scheduled_promotion_counts_in_every_part() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    ok(
        &g,
        "calculation.post",
        json!({"calculation": "leave_entitlement", "for": "P-MEI", "as_of": "2083-01-01",
        "to": "LEAVE-ANNUAL", "from": "BND-ENTITLEMENT", "sku": "LEAVE-DAY"}),
        "p2027",
    )
    .await;
    schedule_g3_from_july(&g).await;
    ok(
        &g,
        "calculation.recheck",
        json!({"party": "P-MEI"}),
        "recheck-1",
    )
    .await;
    ok(
        &g,
        "party.update",
        json!({"code": "P-MEI", "joined": "2080-03-15"}),
        "fix",
    )
    .await;
    ok(
        &g,
        "calculation.recheck",
        json!({"party": "P-MEI"}),
        "recheck-2",
    )
    .await;
    // 15.0 (G2, one year of service); 16.0 with G3 from July; 17.0 with two years of service in both parts
    let values: Vec<String> =
        sqlx::query_scalar("select value from control.derivation order by id")
            .fetch_all(&db.owner)
            .await
            .unwrap();
    assert_eq!(
        values,
        ["15.0", "1.0", "1.0"],
        "the first value, then each difference"
    );
}

/// An item with no values of its own until a version from July gives one; then, now, a change before July: the July
/// value must not show before July (the change's version has its own row, empty, so July's row does not show through).
#[tokio::test]
async fn a_value_scheduled_for_later_does_not_show_before_its_day() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "season", "data_type": "choice",
        "allowed_values": ["SS27", "AW27"]}),
        "f1",
    )
    .await;
    ok(
        &g,
        "item.add",
        json!({"code": "TEA", "name": "Tea", "kind": "good", "unit": "box",
        "effective_at": "2026-01-01T00:00:00+08:00", "variants": [{"sku": "TEA-1"}]}),
        "i1",
    )
    .await;
    ok(
        &g,
        "item.update",
        json!({"code": "TEA", "season": "AW27", "effective_at": "2083-07-01T00:00:00+08:00"}),
        "autumn",
    )
    .await;
    ok(
        &g,
        "item.update",
        json!({"code": "TEA", "unit": "tin"}),
        "unit",
    )
    .await;
    let january = "2083-01-15T00:00:00+08:00";
    let season = {
        let mut inputs = Map::new();
        inputs.insert("type".into(), json!("item"));
        inputs.insert("code".into(), json!("TEA"));
        inputs.insert("as_of".into(), json!(january));
        let reply = g.read("record.get", &inputs).await;
        reply.result_value().unwrap()["record"].to_string()
    };
    assert!(
        !season.contains("AW27"),
        "July's season shows in January: {season}"
    );
    assert_eq!(
        value_of(&g, "item", "TEA", "2083-07-02T00:00:00+08:00", "season").await,
        "AW27"
    );
    assert_eq!(
        value_of(&g, "item", "TEA", "2083-07-02T00:00:00+08:00", "unit").await,
        "tin"
    );
}
