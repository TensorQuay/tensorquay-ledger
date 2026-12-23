//! Tests of values over a period, the recheck, explain and tasks (milestone M5, task 9: cases CAL-004 to CAL-008,
//! CAL-011, CAL-012, CAL-014, CAL-015), through the gate. Written before the code, from "Task 9 in detail" in
//! `docs/design/m5-dictionary-rules-calculations.md`.
//!
//! As these tests use them:
//!   calculation.recheck {cause?, party?, calculation?}: {values: [{derivation, calculation, party, as_of, posted, now,
//!     difference, done: adjusted | kept | flagged | unchanged}]}; a dry run gives the same and writes nothing
//!   calculation.explain (read) {derivation} | {account, party, sku?}: one value {calculation, version, formula, words,
//!     value, as_of, inputs, cause}, or a balance's {chain: [...], total}
//!   task.close {task, note}
//!   a new party version, or a rate row closing, that a derivation read: one follow-up `calculation.recheck`, key
//!   `recheck:<event>`, run by the job's round (`Gate::follow_up_due`)

use ledger_api::{CommandRequest, Reply, ReplyKind};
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

async fn read(g: &Gate, name: &str, inputs: Value) -> Value {
    let reply = g
        .read(name, inputs.as_object().unwrap_or(&Map::new()))
        .await;
    assert!(reply.is_ok(), "{name}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn count(db: &TestDb, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

async fn event_of(db: &TestDb, key: &str) -> String {
    sqlx::query_scalar("select id::text from kernel.event where idempotency_key = $1")
        .bind(key)
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// P-MEI's balance of annual leave, as text.
async fn leave(g: &Gate) -> String {
    let balances = read(
        g,
        "balance.list",
        json!({"account": "LEAVE-ANNUAL", "party": "P-MEI"}),
    )
    .await;
    balances.to_string()
}

const FORMULA: &str =
    "min(lookup(leave_days, record.grade).days + years_between(record.joined, period.start), 18)";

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

fn post(as_of: &str) -> Value {
    json!({"calculation": "leave_entitlement", "for": "P-MEI", "as_of": as_of, "to": "LEAVE-ANNUAL",
           "from": "BND-ENTITLEMENT", "sku": "LEAVE-DAY"})
}

/// The promotion of CAL-004: a G3 from 1 July 2027.
async fn promote(g: &Gate, key: &str) {
    ok(
        g,
        "party.update",
        json!({"code": "P-MEI", "grade": "G3", "effective_at": "2083-07-01T00:00:00+08:00"}),
        key,
    )
    .await;
}

// ---------------------------------------------------------------- the period in parts, the job's recheck

#[tokio::test]
async fn cal_004_a_promotion_inside_the_period_adjusts_by_the_difference_naming_its_cause() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    let first = ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    assert_eq!(first["value"], "15.0");
    promote(&g, "promo").await;
    let cause = event_of(&db, "promo").await;
    // one recheck is due, for the promotion's event
    let due: Value = sqlx::query_scalar(
        "select jsonb_build_object('command', command, 'key', key, 'cause', inputs ->> 'cause') from control.follow_up",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(due["command"], "calculation.recheck", "{due}");
    assert_eq!(due["key"], format!("recheck:{cause}"));
    assert_eq!(due["cause"], cause.as_str());
    // the job's round runs it: 15 x 181 + 17 x 184 over 365 = 16.0, so 1.0 more
    assert_eq!(g.follow_up_due().await.unwrap(), 1);
    let adjustment: Value = sqlx::query_scalar(
        "select jsonb_build_object('value', a.value, 'adjusts', a.adjusts_id = f.id, 'cause', a.cause_event_id::text) \
           from control.derivation a join control.derivation f on f.id = a.adjusts_id",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(adjustment["value"], "1.0", "{adjustment}");
    assert_eq!(adjustment["adjusts"], true);
    assert_eq!(
        adjustment["cause"],
        cause.as_str(),
        "the adjustment names the promotion as its cause"
    );
    assert!(leave(&g).await.contains("16.0"), "{}", leave(&g).await);
    // the adjustment kept its parts: January to June as a G2, July to December as a G3
    let parts: Value = sqlx::query_scalar(
        "select inputs -> 'parts' from control.derivation where adjusts_id is not null",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(parts.as_array().map(Vec::len), Some(2), "{parts}");
    assert_eq!(parts[0]["days"], 181, "{parts}");
    assert_eq!(parts[1]["days"], 184, "{parts}");
}

#[tokio::test]
async fn a_post_after_a_known_promotion_takes_the_period_in_parts() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    promote(&g, "promo").await;
    // nothing was derived yet, so nothing is due
    assert_eq!(
        count(&db, "select count(*) from control.follow_up").await,
        0
    );
    let posted = ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    assert_eq!(
        posted["value"], "16.0",
        "15 x 181 + 17 x 184 over 365: {posted}"
    );
}

#[tokio::test]
async fn a_row_taking_over_inside_the_period_adjusts_too() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    // G2 has 15 days from 1 July 2083: 15 x 181 + 16 x 184 over 365 = 15.5
    ok(
        &g,
        "raterow.set",
        json!({"table": "leave_days", "keys": {"grade": "G2"}, "values": {"days": "15"}, "valid_from": "2083-07-01"}),
        "row",
    )
    .await;
    assert_eq!(g.follow_up_due().await.unwrap(), 1);
    assert_eq!(
        count(
            &db,
            "select count(*) from control.derivation where adjusts_id is not null and value = '0.5'"
        )
        .await,
        1
    );
}

// ---------------------------------------------------------------- keep, flag, dry run, again, two at once

#[tokio::test]
async fn cal_005_keep_changes_nothing_in_the_past() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "keep").await;
    ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    let entries = count(&db, "select count(*) from kernel.entry").await;
    promote(&g, "promo").await;
    let done = ok(&g, "calculation.recheck", json!({}), "r1").await;
    assert_eq!(done["values"][0]["done"], "kept", "{done}");
    assert_eq!(done["values"][0]["now"], "16.0", "{done}");
    assert_eq!(
        count(&db, "select count(*) from control.derivation").await,
        1
    );
    assert_eq!(
        count(&db, "select count(*) from kernel.entry").await,
        entries
    );
    assert!(leave(&g).await.contains("15.0"));
}

#[tokio::test]
async fn cal_006_flag_opens_one_task_and_writes_nothing_else() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "flag").await;
    ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    let entries = count(&db, "select count(*) from kernel.entry").await;
    promote(&g, "promo").await;
    let done = ok(&g, "calculation.recheck", json!({}), "r1").await;
    assert_eq!(done["values"][0]["done"], "flagged", "{done}");
    let tasks = read(&g, "task.list", json!({})).await;
    let open: Vec<&Value> = tasks["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["kind"] == "flag")
        .collect();
    assert_eq!(open.len(), 1, "{tasks}");
    assert!(
        open[0]["sentence"].as_str().unwrap().contains("15.0")
            && open[0]["sentence"].as_str().unwrap().contains("16.0"),
        "the task says the value posted and the value now: {tasks}"
    );
    assert_eq!(
        count(&db, "select count(*) from control.derivation").await,
        1
    );
    assert_eq!(
        count(&db, "select count(*) from kernel.entry").await,
        entries
    );
    // a second recheck opens no second task
    ok(&g, "calculation.recheck", json!({}), "r2").await;
    assert_eq!(
        count(
            &db,
            "select count(*) from control.task where kind = 'flag' and status = 'open'"
        )
        .await,
        1
    );
}

#[tokio::test]
async fn cal_007_a_recheck_dry_run_shows_the_difference_and_writes_nothing() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    promote(&g, "promo").await;
    let preview = g
        .run("calculation.recheck", &request(json!({})), None, true)
        .await;
    assert_eq!(preview.kind(), ReplyKind::Preview, "{preview:?}");
    let shown = preview.result_value().unwrap();
    assert_eq!(shown["values"][0]["difference"], "1.0", "{shown}");
    assert_eq!(shown["values"][0]["done"], "adjusted", "{shown}");
    assert_eq!(
        count(&db, "select count(*) from control.derivation").await,
        1
    );
    assert!(leave(&g).await.contains("15.0"));
}

#[tokio::test]
async fn cal_011_the_recheck_does_not_repeat_itself() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    promote(&g, "promo").await;
    g.follow_up_due().await.unwrap();
    let derivations = count(&db, "select count(*) from control.derivation").await;
    let entries = count(&db, "select count(*) from kernel.entry").await;
    assert_eq!(derivations, 2);
    let again = ok(&g, "calculation.recheck", json!({}), "r-again").await;
    assert_eq!(again["values"][0]["done"], "unchanged", "{again}");
    assert_eq!(
        count(&db, "select count(*) from control.derivation").await,
        derivations
    );
    assert_eq!(
        count(&db, "select count(*) from kernel.entry").await,
        entries
    );
}

#[tokio::test]
async fn cal_012_two_inputs_changed_by_one_command_give_one_adjustment() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    // a G3 from 1 July, and the join day corrected, in one command
    ok(
        &g,
        "party.update",
        json!({"code": "P-MEI", "grade": "G3", "joined": "2080-03-15", "effective_at": "2083-07-01T00:00:00+08:00"}),
        "both",
    )
    .await;
    assert_eq!(
        count(&db, "select count(*) from control.follow_up").await,
        1
    );
    g.follow_up_due().await.unwrap();
    // 16 x 181 + 18 x 184 over 365 = 17.0: one adjustment of 2.0
    let adjustments: Vec<String> =
        sqlx::query_scalar("select value from control.derivation where adjusts_id is not null")
            .fetch_all(&db.owner)
            .await
            .unwrap();
    assert_eq!(adjustments, ["2.0"]);
}

#[tokio::test]
async fn cal_015_a_corrected_join_date_adds_a_day_linked_to_the_correction() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    ok(
        &g,
        "party.update",
        json!({"code": "P-MEI", "joined": "2080-03-15"}),
        "fix",
    )
    .await;
    let cause = event_of(&db, "fix").await;
    g.follow_up_due().await.unwrap();
    let adjustment: Value = sqlx::query_scalar(
        "select jsonb_build_object('value', value, 'cause', cause_event_id::text) from control.derivation \
          where adjusts_id is not null",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(adjustment["value"], "1.0", "{adjustment}");
    assert_eq!(adjustment["cause"], cause.as_str());
}

// ---------------------------------------------------------------- explain

#[tokio::test]
async fn cal_008_explain_gives_the_formula_the_inputs_and_their_values() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    let posted = ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    let explained = read(
        &g,
        "calculation.explain",
        json!({"derivation": posted["derivation"]["id"]}),
    )
    .await;
    assert_eq!(explained["calculation"], "leave_entitlement");
    assert_eq!(explained["version"], 1);
    assert_eq!(explained["formula"], FORMULA);
    assert!(
        explained["words"].as_str().is_some_and(|w| !w.is_empty()),
        "{explained}"
    );
    assert_eq!(explained["value"], "15.0");
    let part = &explained["inputs"]["parts"][0];
    assert_eq!(
        part["record"],
        json!({"grade": "G2", "joined": "2081-03-15"}),
        "{explained}"
    );
    assert_eq!(
        part["rows"][0]["values"],
        json!({"days": "14"}),
        "{explained}"
    );
}

#[tokio::test]
async fn cal_013_a_value_is_explained_by_the_version_that_made_it() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    let posted = ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    ok(
        &g,
        "calculation.define",
        json!({"code": "leave_entitlement",
               "formula": "min(lookup(leave_days, record.grade).days + years_between(record.joined, period.start), 20)",
               "record_type": "party", "fields": ["grade", "joined"], "tables": ["leave_days"], "period": "year",
               "output_scale": 1, "on_input_change": "adjust", "valid_from": "2084-01-01"}),
        "c2",
    )
    .await;
    let explained = read(
        &g,
        "calculation.explain",
        json!({"derivation": posted["derivation"]["id"]}),
    )
    .await;
    assert_eq!(explained["version"], 1, "{explained}");
    assert_eq!(explained["formula"], FORMULA);
}

#[tokio::test]
async fn cal_014_explain_on_a_balance_gives_the_chain_each_with_its_reason() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    promote(&g, "promo").await;
    g.follow_up_due().await.unwrap();
    let explained = read(
        &g,
        "calculation.explain",
        json!({"account": "LEAVE-ANNUAL", "party": "P-MEI", "sku": "LEAVE-DAY"}),
    )
    .await;
    let chain = explained["chain"].as_array().unwrap();
    assert_eq!(chain.len(), 2, "{explained}");
    assert_eq!(chain[0]["value"], "15.0");
    assert!(
        chain[0]["cause"].is_null(),
        "the first value was posted, not caused: {explained}"
    );
    assert_eq!(chain[1]["value"], "1.0");
    assert_eq!(chain[1]["cause"]["command"], "party.update", "{explained}");
    assert_eq!(explained["total"], "16.0", "{explained}");
}

// ---------------------------------------------------------------- tasks

#[tokio::test]
async fn task_close_closes_an_open_task_with_a_note() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "flag").await;
    ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    promote(&g, "promo").await;
    ok(&g, "calculation.recheck", json!({}), "r1").await;
    let tasks = read(&g, "task.list", json!({})).await;
    let id = tasks["tasks"][0]["id"].as_str().unwrap().to_string();
    ok(
        &g,
        "task.close",
        json!({"task": id, "note": "Mei keeps 15 days this year, agreed with her"}),
        "t1",
    )
    .await;
    let after = read(&g, "task.list", json!({})).await;
    assert_eq!(after["tasks"].as_array().map(Vec::len), Some(0), "{after}");
    let again = run(&g, "task.close", json!({"task": id, "note": "again"}), "t2").await;
    assert_eq!(again.exit_code(), 4, "{again:?}");
}

// ---------------------------------------------------------------- two at once (a fix after task 9)

#[tokio::test]
async fn two_rechecks_at_once_adjust_once() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    promote(&g, "promo").await;
    // the test holds P-MEI's balance of annual leave, so that each recheck stops where it posts; without the value's
    // own lock both would have read "15.0 so far" by then
    let mut hold = db.owner.begin().await.unwrap();
    sqlx::query(
        "select 1 from kernel.balance k join kernel.account a on a.business_id = k.business_id and a.id = k.account_id \
          where a.code = 'LEAVE-ANNUAL' for update of k",
    )
    .fetch_all(&mut *hold)
    .await
    .unwrap();
    let pool = &db;
    let release = async move {
        let mut waiting = 0;
        for _ in 0..100 {
            waiting = count(
                pool,
                // pg_locks, not pg_stat_activity: the test's role cannot see another role's wait events there
                "select count(distinct pid) from pg_locks where not granted",
            )
            .await;
            if waiting >= 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert!(
            waiting >= 2,
            "both rechecks wait, one on the balance and one on the value (or both on the balance): {waiting}"
        );
        hold.commit().await.unwrap();
    };
    let (a, b, ()) = tokio::join!(
        run(&g, "calculation.recheck", json!({}), "at-once-a"),
        run(&g, "calculation.recheck", json!({}), "at-once-b"),
        release
    );
    assert!(a.is_ok() && b.is_ok(), "{a:?} {b:?}");
    let adjustments: Vec<String> =
        sqlx::query_scalar("select value from control.derivation where adjusts_id is not null")
            .fetch_all(&db.owner)
            .await
            .unwrap();
    assert_eq!(adjustments, ["1.0"], "one adjustment, not one each");
    assert!(leave(&g).await.contains("16.0"), "{}", leave(&g).await);
}

/// The task of a value to look at again says what was posted and where it stands now: it is listed to who reaches the
/// posting (M8), here one office's manager and not the other's.
#[tokio::test]
async fn a_flag_is_listed_to_who_reaches_the_posting() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "flag").await;
    for (unit, manager) in [("OFFICE-A", "mia"), ("OFFICE-B", "ben")] {
        ok(
            &g,
            "unit.add",
            json!({"code": unit, "name": unit, "under": "ROOT"}),
            unit,
        )
        .await;
        ok(
            &g,
            "actor.add",
            json!({"code": manager, "kind": "person"}),
            manager,
        )
        .await;
        ok(
            &g,
            "role.grant",
            json!({"actor": manager, "role": "manager", "units": [unit]}),
            &format!("g-{manager}"),
        )
        .await;
    }
    ok(
        &g,
        "account.add",
        json!({"code": "LEAVE-A", "name": "Leave of A", "kind": "quantity", "unit": "OFFICE-A"}),
        "leave-a",
    )
    .await;
    let mut inputs = post("2083-01-01");
    inputs["to"] = json!("LEAVE-A");
    ok(&g, "calculation.post", inputs, "p2027").await;
    promote(&g, "promo").await;
    ok(&g, "calculation.recheck", json!({}), "r1").await;
    for (manager, tasks) in [("mia", 1), ("ben", 0)] {
        let who = ledger_gate::Principal {
            actor: manager.into(),
            kind: "person".into(),
            on_behalf_of: None,
        };
        let listed = g.read_as(&who, "task.list", &Default::default()).await;
        let listed = listed.result_value().unwrap()["tasks"].clone();
        assert_eq!(
            listed.as_array().unwrap().len(),
            tasks,
            "{manager}: {listed}"
        );
    }
}

/// A rule cannot come back through a recheck: its follow-up changes the party, which makes a recheck due, which the rule
/// matches again (M8). Each recheck still runs, as the values must be right.
#[tokio::test]
async fn a_rule_does_not_feed_itself_through_a_recheck() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g, "adjust").await;
    ok(&g, "calculation.post", post("2083-01-01"), "p2027").await;
    ok(
        &g,
        "rule.set",
        json!({"code": "look", "applies_to": "command:calculation.recheck", "effect": "follow-up", "condition": "true",
               "follow_command": "party.update", "follow_inputs": {"code": "P-MEI", "grade": "G3"}}),
        "look",
    )
    .await;
    promote(&g, "promo").await;
    let mut ran = Vec::new();
    for _ in 0..8 {
        ran.push(g.follow_up_due().await.unwrap());
    }
    assert_eq!(
        ran,
        [1, 1, 1, 0, 0, 0, 0, 0],
        "a recheck, the rule's change, its recheck"
    );
    // a G3 for the whole of 2083 now: 17 days
    assert!(leave(&g).await.contains("17.0"), "{}", leave(&g).await);
}
