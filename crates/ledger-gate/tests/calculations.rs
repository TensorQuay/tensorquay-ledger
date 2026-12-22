//! Tests of rate tables and calculations (milestone M5, task 8: cases CAL-001, CAL-003, CAL-009, CAL-010, CAL-013),
//! through the gate. Written before the code, from "Task 8 in detail" in `docs/design/m5-dictionary-rules-calculations.md`.
//!
//! As these tests use them:
//!   field.add {..., time_kind?}            effective (the default) or fact
//!   ratetable.define {code, name, keys, values}         keys and values: named types (text, number, date)
//!   raterow.set {table, keys, values, valid_from, valid_to?}
//!   raterow.find (read) {table, keys, on}  the row of those keys on a day
//!   calculation.define {code, formula, record_type, fields, tables, period, output_scale, on_input_change,
//!                       valid_from}
//!   calculation.post {calculation, for, as_of, to, from, sku}: a quantity entry, `to` under the party; the reply has
//!     the value and the derivation {calculation, version, party, party_version, rows [{table, keys, valid_from}]}

use ledger_api::{CommandRequest, ErrorCode, Reply};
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

async fn read(g: &Gate, name: &str, inputs: Value) -> Reply {
    g.read(name, inputs.as_object().unwrap_or(&Map::new()))
        .await
}

const FORMULA: &str =
    "min(lookup(leave_days, record.grade).days + years_between(record.joined, period.start), 18)";

/// The office world (fixtures, section 11): the leave accounts and the day of leave, P-MEI with her grade (effective)
/// and the day she joined (a fact), the table of leave days, and the calculation of the entitlement.
async fn office(g: &Gate) {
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
               "joined": "2025-03-15", "effective_at": "2026-01-01T00:00:00+08:00"}),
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
               "on_input_change": "adjust", "valid_from": "2026-01-01"}),
        "set-c1",
    )
    .await;
}

fn post(as_of: &str) -> Value {
    json!({"calculation": "leave_entitlement", "for": "P-MEI", "as_of": as_of, "to": "LEAVE-ANNUAL",
           "from": "BND-ENTITLEMENT", "sku": "LEAVE-DAY"})
}

async fn find(g: &Gate, grade: &str, on: &str) -> Value {
    let reply = read(
        g,
        "raterow.find",
        json!({"table": "leave_days", "keys": {"grade": grade}, "on": on}),
    )
    .await;
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap().clone()
}

// ---------------------------------------------------------------- CAL-001, CAL-009: rows by date, never overlapping

#[tokio::test]
async fn cal_001_a_lookup_by_date_finds_the_row_in_force() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g).await;
    ok(
        &g,
        "raterow.set",
        json!({"table": "leave_days", "keys": {"grade": "G2"}, "values": {"days": "15"}, "valid_from": "2027-01-01"}),
        "r3",
    )
    .await;
    let old = find(&g, "G2", "2026-12-31").await;
    assert_eq!(old["row"]["values"]["days"], "14", "{old}");
    assert_eq!(
        old["row"]["valid_to"], "2026-12-31",
        "the old row closed the day before: {old}"
    );
    let new = find(&g, "G2", "2027-01-01").await;
    assert_eq!(new["row"]["values"]["days"], "15", "{new}");
    assert!(new["row"]["valid_to"].is_null(), "{new}");
}

#[tokio::test]
async fn cal_009_rows_of_the_same_keys_never_cover_the_same_day() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g).await;
    // a row that begins with the open one, and one that falls inside a closed one
    let same_start = run(
        &g,
        "raterow.set",
        json!({"table": "leave_days", "keys": {"grade": "G2"}, "values": {"days": "15"}, "valid_from": "2026-01-01"}),
        "r3",
    )
    .await;
    assert_eq!(same_start.exit_code(), 2, "{same_start:?}");
    assert_eq!(
        same_start
            .error_body()
            .unwrap()
            .rule
            .as_ref()
            .map(|r| r.id.as_str()),
        Some("raterow.overlap")
    );
    ok(
        &g,
        "raterow.set",
        json!({"table": "leave_days", "keys": {"grade": "G1"}, "values": {"days": "12"},
               "valid_from": "2026-01-01", "valid_to": "2026-12-31"}),
        "r4",
    )
    .await;
    let inside = run(
        &g,
        "raterow.set",
        json!({"table": "leave_days", "keys": {"grade": "G1"}, "values": {"days": "13"}, "valid_from": "2026-06-01"}),
        "r5",
    )
    .await;
    assert_eq!(inside.exit_code(), 2, "{inside:?}");
    // a value that does not fit the table's type
    let bad = run(
        &g,
        "raterow.set",
        json!({"table": "leave_days", "keys": {"grade": "G3"}, "values": {"days": "many"}, "valid_from": "2027-01-01"}),
        "r6",
    )
    .await;
    assert_eq!(bad.exit_code(), 4, "{bad:?}");
}

// ---------------------------------------------------------------- CAL-003: where a value came from

#[tokio::test]
async fn cal_003_the_entitlement_is_credited_with_where_it_came_from() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g).await;
    let posted = ok(&g, "calculation.post", post("2027-01-01"), "post-2027").await;
    assert_eq!(
        posted["value"], "15.0",
        "14 days, plus 1 full year: {posted}"
    );
    let derivation = &posted["derivation"];
    assert_eq!(derivation["calculation"], "leave_entitlement");
    assert_eq!(derivation["version"], 1);
    assert_eq!(derivation["party"], "P-MEI");
    assert_eq!(derivation["party_version"], 1);
    assert_eq!(
        derivation["rows"],
        json!([{"table": "leave_days", "keys": ["G2"], "valid_from": "2026-01-01"}]),
        "{posted}"
    );
    // the entry: 15 days on LEAVE-ANNUAL under P-MEI
    let balances = read(
        &g,
        "balance.list",
        json!({"account": "LEAVE-ANNUAL", "party": "P-MEI"}),
    )
    .await;
    let text = balances.result_value().unwrap().to_string();
    assert!(text.contains("15"), "{text}");
    // the derivation is kept, with what it read
    let reads: i64 = sqlx::query_scalar("select count(*) from control.derivation_read")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(reads, 2, "the party's version and the rate row");
    // and what it posted and the values it read, for task 9's adjustments and explain
    let kept: Value = sqlx::query_scalar(
        "select jsonb_build_object('posting', posting, 'inputs', inputs) from control.derivation",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        kept["posting"],
        json!({"to": "LEAVE-ANNUAL", "from": "BND-ENTITLEMENT", "sku": "LEAVE-DAY"})
    );
    assert_eq!(
        kept["inputs"]["parts"][0]["record"],
        json!({"grade": "G2", "joined": "2025-03-15"}),
        "{kept}"
    );
    assert_eq!(
        kept["inputs"]["period"],
        json!({"start": "2027-01-01", "end": "2027-12-31", "days": 365})
    );
    assert_eq!(
        kept["inputs"]["parts"][0]["rows"][0]["values"],
        json!({"days": "14"}),
        "{kept}"
    );
}

#[tokio::test]
async fn an_effective_field_is_read_as_of_the_date_and_a_fact_as_known_now() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g).await;
    // from 1 July 2027 a G3; and the join day corrected (a fact: true of every day)
    ok(
        &g,
        "party.update",
        json!({"code": "P-MEI", "grade": "G3", "joined": "2024-03-15", "effective_at": "2027-07-01T00:00:00+08:00"}),
        "u1",
    )
    .await;
    // Task 9 takes the year in parts (task 8 took it as of the day, and gave 16.0 here). January to June a G2 (14),
    // July to December a G3 (16); two full years by the corrected day in both, a fact being true of every day:
    // 16 x 181 + 18 x 184 over 365 = 17.0
    let january = ok(&g, "calculation.post", post("2027-01-01"), "p1").await;
    assert_eq!(january["value"], "17.0", "{january}");
    assert_eq!(
        january["derivation"]["party_version"], 1,
        "the version in force on the day it is posted as of"
    );
    // posted as of 1 July 2027, the same year: the same value
    let july = ok(&g, "calculation.post", post("2027-07-01"), "p2").await;
    assert_eq!(july["value"], "17.0", "{july}");
    assert_eq!(july["derivation"]["party_version"], 2);
}

// ---------------------------------------------------------------- CAL-010: inputs are declared

#[tokio::test]
async fn cal_010_a_formula_reads_only_what_it_declares() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g).await;
    for (fields, tables, formula, word) in [
        (json!(["grade"]), json!(["leave_days"]), FORMULA, "joined"),
        (json!(["grade", "joined"]), json!([]), FORMULA, "leave_days"),
        (
            json!(["grade"]),
            json!(["leave_days"]),
            "record.grade == \"G2\"",
            "a number",
        ),
    ] {
        let mut inputs = json!({"code": "leave_x", "formula": formula, "record_type": "party", "fields": fields,
                                "tables": tables, "period": "year", "output_scale": 1, "on_input_change": "adjust",
                                "valid_from": "2026-01-01"});
        // a calculation that declares no table leaves the input out
        if inputs["tables"] == json!([]) {
            inputs.as_object_mut().unwrap().remove("tables");
        }
        let reply = run(&g, "calculation.define", inputs, &format!("d-{word}")).await;
        assert_eq!(reply.exit_code(), 4, "{word}: {reply:?}");
        assert!(
            reply.error_body().unwrap().message.contains(word),
            "{word}: {reply:?}"
        );
    }
}

// ---------------------------------------------------------------- CAL-013: a new version

#[tokio::test]
async fn cal_013_a_new_version_takes_over_from_its_date_and_the_old_keeps_its_values() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g).await;
    let before = ok(&g, "calculation.post", post("2027-01-01"), "p2027").await;
    ok(
        &g,
        "calculation.define",
        json!({"code": "leave_entitlement",
               "formula": "min(lookup(leave_days, record.grade).days + years_between(record.joined, period.start), 20)",
               "record_type": "party", "fields": ["grade", "joined"], "tables": ["leave_days"], "period": "year",
               "output_scale": 1, "on_input_change": "adjust", "valid_from": "2028-01-01"}),
        "c2",
    )
    .await;
    let again = ok(&g, "calculation.post", post("2027-06-01"), "p2027b").await;
    assert_eq!(
        again["derivation"]["version"], 1,
        "2027 is version 1's: {again}"
    );
    let next = ok(&g, "calculation.post", post("2028-01-01"), "p2028").await;
    assert_eq!(next["derivation"]["version"], 2, "{next}");
    assert_eq!(before["derivation"]["version"], 1);
    let kept: i32 = sqlx::query_scalar(
        "select version from control.derivation order by created_event_id limit 1",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        kept, 1,
        "the first value still names the version that made it"
    );
}

// ---------------------------------------------------------------- refusals and rounding

#[tokio::test]
async fn a_lookup_with_no_row_refuses_the_post() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g).await;
    ok(
        &g,
        "party.update",
        json!({"code": "P-MEI", "grade": "G1"}),
        "u1",
    )
    .await;
    let reply = run(&g, "calculation.post", post("2027-01-01"), "p1").await;
    assert_eq!(reply.exit_code(), 2, "{reply:?}");
    let error = reply.error_body().unwrap();
    assert_eq!(error.code, ErrorCode::Refused);
    assert!(
        error.message.contains("leave_entitlement") && error.message.contains("no row"),
        "{}",
        error.message
    );
}

#[tokio::test]
async fn the_value_is_rounded_half_to_even_at_its_scale() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g).await;
    // 3.5 goes up to 4 (cut off it would be 3); 2.5 goes down to 2 (half up it would be 3)
    for (code, formula, value) in [
        (
            "leave_quarter",
            "lookup(leave_days, record.grade).days / 4",
            "4",
        ),
        (
            "leave_eighth",
            "(lookup(leave_days, record.grade).days + 6) / 8",
            "2",
        ),
    ] {
        ok(
            &g,
            "calculation.define",
            json!({"code": code, "formula": formula,
                   "record_type": "party", "fields": ["grade"], "tables": ["leave_days"], "period": "year",
                   "output_scale": 0, "on_input_change": "keep", "valid_from": "2026-01-01"}),
            &format!("c-{code}"),
        )
        .await;
        let mut inputs = post("2027-01-01");
        inputs["calculation"] = json!(code);
        let posted = ok(&g, "calculation.post", inputs, &format!("p-{code}")).await;
        assert_eq!(posted["value"], value, "{formula}, half to even: {posted}");
    }
}

/// Found by a pack whose row did not fit its own table (M7, task 3; PCK-017): a row with the right number of keys but
/// another name for one of them was stored, its key empty. A missing key or value is a misfit like any other.
#[tokio::test]
async fn a_rate_row_gives_the_keys_and_values_its_table_names() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let reply = g
        .run(
            "ratetable.define",
            &request(json!({"code": "days", "name": "Days by grade", "keys": {"grade": "text"}, "values": {"days": "number"}})),
            Some("t1"),
            false,
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");
    for (row, named) in [
        (
            json!({"table": "days", "keys": {"level": "G2"}, "values": {"days": "14"}, "valid_from": "2026-01-01"}),
            "grade",
        ),
        (
            json!({"table": "days", "keys": {"grade": "G2"}, "values": {"hours": "14"}, "valid_from": "2026-01-01"}),
            "days",
        ),
    ] {
        let reply = g
            .run("raterow.set", &request(row.clone()), Some(named), false)
            .await;
        assert_eq!(reply.exit_code(), 4, "{row}: {reply:?}");
        let message = &reply.error_body().unwrap().message;
        assert!(
            message.contains(named) && message.contains("missing"),
            "{message}"
        );
    }
    let rows: i64 = sqlx::query_scalar("select count(*) from control.rate_row")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(rows, 0, "nothing stored");
    db.drop().await;
}

/// A posting from another unit's account is refused for where it lands, whatever that account holds (M8): with nothing
/// there, and with enough.
#[tokio::test]
async fn a_posting_from_another_unit_s_account_does_not_tell_what_it_holds() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g).await;
    for (unit, account) in [("OFFICE-A", "LEAVE-A"), ("OFFICE-B", "LEAVE-B")] {
        ok(
            &g,
            "unit.add",
            json!({"code": unit, "name": unit, "under": "ROOT"}),
            unit,
        )
        .await;
        ok(
            &g,
            "account.add",
            json!({"code": account, "name": account, "kind": "quantity", "unit": unit}),
            account,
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
        json!({"actor": "mia", "role": "manager", "units": ["OFFICE-A"]}),
        "g-mia",
    )
    .await;
    let mia = Principal {
        actor: "mia".into(),
        kind: "person".into(),
        on_behalf_of: None,
    };
    let post = |from: &str| {
        let mut inputs = post("2027-01-01");
        inputs["from"] = json!(from);
        inputs["to"] = json!("LEAVE-A");
        request(inputs)
    };
    let mut said = Vec::new();
    for round in ["empty", "enough"] {
        let reply = g
            .run_as(
                &mia,
                "calculation.post",
                &post("LEAVE-B"),
                Some(round),
                false,
            )
            .await;
        let e = reply.error_body().unwrap();
        said.push(json!([format!("{:?}", e.code), e.rule, e.message, e.facts]).to_string());
        ok(
            &g,
            "journal.post",
            json!({"kind": "quantity", "lines": [
                {"account": "BND-ENTITLEMENT", "sku": "LEAVE-DAY", "quantity": "-40"},
                {"account": "LEAVE-B", "sku": "LEAVE-DAY", "quantity": "40"}]}),
            &format!("fill-{round}"),
        )
        .await;
    }
    assert_eq!(said[0], said[1]);
    assert!(
        said[0].contains("it lands outside the units of its grants"),
        "{said:?}"
    );
    // from the boundary into their own unit's, as before
    let own = g
        .run_as(
            &mia,
            "calculation.post",
            &post("BND-ENTITLEMENT"),
            Some("own"),
            false,
        )
        .await;
    assert!(own.is_ok(), "{own:?}");
}
