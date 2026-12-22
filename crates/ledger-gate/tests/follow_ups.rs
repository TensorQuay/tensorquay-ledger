//! Tests of follow-ups (milestone M5, task 7: case RUL-014), through the gate and the job's round. Written before the
//! code, from "Task 7 in detail" in `docs/design/m5-dictionary-rules-calculations.md`.
//!
//! As these tests use them:
//!   rule.set {..., effect: follow-up, follow_command, follow_inputs}   a text `{name}` is the cause's input `name`
//!   Gate::follow_up_due(): one round of the job: each waiting follow-up run once, as `job`, with the key
//!     follow:<cause event>:<rule>, and the source {kind: follow-up, ref: <cause event>}; how many it ran now.
//!   A refused follow-up: `followup.close` by `job` marks it refused and opens a task; `task.list` (read) lists them.

use ledger_api::{CommandRequest, Reply, Source};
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

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Reply {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply
}

async fn scalar_text(db: &TestDb, sql: &str) -> String {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

async fn count(db: &TestDb, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// Alice, a bank field and a field to check it, and the rule: a change of a bank field is followed by marking the
/// bank details unchecked.
async fn shop(g: &Gate) {
    ok(
        g,
        "party.add",
        json!({"code": "P-ALICE", "kind": "person", "name": "Alice Tan", "roles": ["customer"]}),
        "set-p1",
    )
    .await;
    ok(
        g,
        "field.add",
        json!({"record_type": "party", "name": "bank_account", "data_type": "text", "field_class": "bank"}),
        "set-f1",
    )
    .await;
    ok(
        g,
        "field.add",
        json!({"record_type": "party", "name": "bank_checked", "data_type": "text"}),
        "set-f2",
    )
    .await;
    ok(
        g,
        "rule.set",
        json!({"code": "party.bank-recheck", "applies_to": "command:party.update", "effect": "follow-up",
               "condition": "changed.any(f, f.class == \"bank\")",
               "follow_command": "party.update",
               "follow_inputs": {"code": "{code}", "bank_checked": "no"}}),
        "set-r1",
    )
    .await;
}

async fn events(db: &TestDb) -> i64 {
    count(db, "select count(*) from kernel.event").await
}

// ---------------------------------------------------------------- RUL-014: a follow-up

#[tokio::test]
async fn rul_014_a_follow_up_runs_once_as_its_own_command_naming_its_cause() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let done = ok(
        &g,
        "party.update",
        json!({"code": "P-ALICE", "bank_account": "SG-DBS-0001"}),
        "change",
    )
    .await;
    assert!(
        format!("{done:?}").contains("a follow-up will run"),
        "the reply says a follow-up will run: {done:?}"
    );
    // written with the command, waiting, its inputs filled in
    assert_eq!(
        scalar_text(&db, "select status from control.follow_up").await,
        "waiting"
    );
    let inputs: Value = sqlx::query_scalar("select inputs from control.follow_up")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(inputs, json!({"code": "P-ALICE", "bank_checked": "no"}));

    let before = events(&db).await;
    assert_eq!(g.follow_up_due().await.unwrap(), 1);
    assert_eq!(
        events(&db).await,
        before + 1,
        "one event: the follow-up's own"
    );
    let cause: String = scalar_text(
        &db,
        "select id::text from kernel.event where idempotency_key = 'change'",
    )
    .await;
    let row = sqlx::query(
        "select e.source, a.code, e.idempotency_key from kernel.event e \
           join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          order by e.seq desc limit 1",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    let (source, actor, key): (Value, String, String) = (row.get(0), row.get(1), row.get(2));
    assert_eq!(actor, "job");
    assert_eq!(source, json!({"kind": "follow-up", "ref": cause}));
    assert_eq!(key, format!("follow:{cause}:party.bank-recheck"));
    assert_eq!(
        scalar_text(&db, "select status from control.follow_up").await,
        "done"
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from control.follow_up f join kernel.event e \
               on e.business_id = f.business_id and e.id = f.done_event_id where e.idempotency_key like 'follow:%'"
        )
        .await,
        1,
        "done by the follow-up's own event"
    );
    // the follow-up did what it says
    let mut asked = Map::new();
    asked.insert("type".into(), json!("party"));
    asked.insert("code".into(), json!("P-ALICE"));
    let read = g.read("record.get", &asked).await;
    assert_eq!(
        read.result_value().unwrap()["record"]["fields"]["bank_checked"],
        "no"
    );
    // once: a second round writes nothing
    assert_eq!(g.follow_up_due().await.unwrap(), 0);
    assert_eq!(events(&db).await, before + 1);
}

#[tokio::test]
async fn a_refused_follow_up_opens_a_task_and_is_not_run_again() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    // the field the follow-up sets now takes yes only: the follow-up's "no" is refused
    ok(
        &g,
        "field.update",
        json!({"record_type": "party", "name": "bank_checked", "data_type": "choice", "allowed_values": ["yes"]}),
        "set-f3",
    )
    .await;
    ok(
        &g,
        "party.update",
        json!({"code": "P-ALICE", "bank_account": "SG-DBS-0001"}),
        "change",
    )
    .await;
    assert_eq!(g.follow_up_due().await.unwrap(), 0, "nothing ran");
    assert_eq!(
        scalar_text(&db, "select status from control.follow_up").await,
        "refused"
    );
    let tasks = g.read("task.list", &Map::new()).await;
    assert!(tasks.is_ok(), "{tasks:?}");
    let listed = tasks.result_value().unwrap()["tasks"].clone();
    assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed}");
    let sentence = listed[0]["sentence"].as_str().unwrap_or_default();
    assert!(
        sentence.contains("party.bank-recheck") && sentence.contains("party.update"),
        "{sentence}"
    );
    assert_eq!(listed[0]["kind"], "follow-up");
    // the task opened by an event of the job
    assert_eq!(
        scalar_text(
            &db,
            "select a.code from kernel.event e join foundation.actor a on a.business_id = e.business_id \
               and a.id = e.actor_id where e.command = 'followup.close'"
        )
        .await,
        "job"
    );
    let before = events(&db).await;
    assert_eq!(g.follow_up_due().await.unwrap(), 0);
    assert_eq!(events(&db).await, before, "not run again by itself");
    assert_eq!(count(&db, "select count(*) from control.task").await, 1);
}

#[tokio::test]
async fn a_follow_up_rule_needs_a_command_of_the_catalogue() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    for (extra, key) in [
        (json!({}), "r-none"),
        (json!({"follow_command": "party.shout"}), "r-unknown"),
    ] {
        let mut rule = json!({"code": "party.x", "applies_to": "command:party.update", "effect": "follow-up",
                              "condition": "changed.any(f, f.class == \"bank\")"});
        for (name, value) in extra.as_object().unwrap() {
            rule[name] = value.clone();
        }
        let reply = g.run("rule.set", &request(rule), Some(key), false).await;
        assert_eq!(reply.exit_code(), 4, "{key}: {reply:?}");
    }
}

#[tokio::test]
async fn only_the_job_marks_a_follow_up_done() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "party.update",
        json!({"code": "P-ALICE", "bank_account": "SG-DBS-0001"}),
        "change",
    )
    .await;
    let cause = scalar_text(
        &db,
        "select id::text from kernel.event where idempotency_key = 'change'",
    )
    .await;
    // the owner sends a command that claims to be the follow-up
    let mut claimed = request(json!({"code": "P-ALICE", "bank_checked": "yes"}));
    claimed.source = Some(Source {
        kind: "follow-up".into(),
        reference: cause.clone(),
    });
    // with the follow-up's own key, as the job would send it
    let key = format!("follow:{cause}:party.bank-recheck");
    let reply = g
        .run_as(
            &Principal::built_in("owner"),
            "party.update",
            &claimed,
            Some(&key),
            false,
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");
    assert_eq!(
        scalar_text(&db, "select status from control.follow_up").await,
        "waiting",
        "only the job's run marks it done"
    );
}

#[tokio::test]
async fn the_job_may_run_only_the_command_its_follow_up_names() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "party.update",
        json!({"code": "P-ALICE", "bank_account": "SG-DBS-0001"}),
        "change",
    )
    .await;
    let cause = scalar_text(
        &db,
        "select id::text from kernel.event where idempotency_key = 'change'",
    )
    .await;
    let mut other =
        request(json!({"code": "CASH", "name": "Cash", "kind": "money", "currency": "SGD"}));
    other.source = Some(Source {
        kind: "follow-up".into(),
        reference: cause.clone(),
    });
    let reply = g
        .run_as(
            &Principal::built_in("job"),
            "account.add",
            &other,
            Some(&format!("follow:{cause}:party.bank-recheck")),
            false,
        )
        .await;
    assert_eq!(
        reply.exit_code(),
        5,
        "the follow-up names party.update, not account.add: {reply:?}"
    );
}

// ---------------------------------------------------------------- a rule once in a chain (M8)

/// Rounds of the job until one runs nothing, at most eight: how many follow-ups each ran.
async fn rounds(g: &Gate) -> Vec<usize> {
    let mut ran = Vec::new();
    for _ in 0..8 {
        ran.push(g.follow_up_due().await.unwrap());
        if ran.last() == Some(&0) {
            break;
        }
    }
    ran
}

async fn of(db: &TestDb, command: &str) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event where command = $1")
        .bind(command)
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// A rule on every journal whose follow-up is that journal again posts it once more, not for ever.
#[tokio::test]
async fn a_rule_that_matches_its_own_follow_up_runs_once() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    for code in ["CASH", "SALES"] {
        ok(
            &g,
            "account.add",
            json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}),
            code,
        )
        .await;
    }
    let set = ok(
        &g,
        "rule.set",
        json!({"code": "again", "applies_to": "group:journal", "effect": "follow-up", "condition": "true",
               "follow_command": "journal.post", "follow_inputs": {"kind": "{kind}", "lines": "{lines}"}}),
        "r1",
    )
    .await;
    assert!(
        set.warnings()
            .iter()
            .any(|warning| warning["warning"] == "rule.matches-its-own-follow-up"),
        "it is said when the rule is set: {set:?}"
    );
    let journal = json!({"kind": "money", "lines": [
        {"account": "CASH", "amount_minor": 100, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -100, "currency": "SGD"}]});
    ok(&g, "journal.post", journal.clone(), "j1").await;
    assert_eq!(rounds(&g).await, [1, 0]);
    assert_eq!(of(&db, "journal.post").await, 2);
    // a person's next journal begins a chain of its own
    ok(&g, "journal.post", journal, "j2").await;
    assert_eq!(rounds(&g).await, [1, 0]);
    assert_eq!(of(&db, "journal.post").await, 4);
}

/// Three rules, each on the command the one before it runs, and the last leads back to the first: each runs once.
#[tokio::test]
async fn a_chain_runs_to_its_end_and_a_ring_ends() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38"}]}),
        "shoe",
    )
    .await;
    for (code, applies, follows, inputs) in [
        (
            "a",
            "party.update",
            "item.update",
            json!({"code": "SHOE", "name": "Shoe two"}),
        ),
        (
            "b",
            "item.update",
            "externalid.map",
            json!({"source": "web", "external_id": "W-1", "type": "variant", "code": "SHOE-38"}),
        ),
        (
            "c",
            "externalid.map",
            "party.update",
            json!({"code": "P-ALICE", "name": "Alice Two"}),
        ),
    ] {
        let set = ok(
            &g,
            "rule.set",
            json!({"code": code, "applies_to": format!("command:{applies}"), "effect": "follow-up", "condition": "true",
                   "follow_command": follows, "follow_inputs": inputs}),
            code,
        )
        .await;
        assert!(
            set.warnings().is_empty(),
            "no rule here matches its own follow-up: {set:?}"
        );
    }
    ok(
        &g,
        "party.update",
        json!({"code": "P-ALICE", "phone": "+65 8000 0001"}),
        "start",
    )
    .await;
    assert_eq!(rounds(&g).await, [1, 1, 1, 0]);
    assert_eq!(of(&db, "externalid.map").await, 1, "a, b and c all ran");
    assert_eq!(of(&db, "party.update").await, 2);
    let chain: Vec<String> =
        sqlx::query_scalar("select chain from control.follow_up where rule_code = 'c'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(chain, ["a", "b", "c"]);
}

/// A follow-up that is refused is closed by a command of the job; a rule on every command does not begin again there.
#[tokio::test]
async fn a_refused_follow_up_begins_no_new_one() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "rule.set",
        json!({"code": "all", "applies_to": "*", "effect": "follow-up", "condition": "true",
               "follow_command": "party.update", "follow_inputs": {"code": "P-NOBODY", "name": "No One"}}),
        "all",
    )
    .await;
    ok(
        &g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38"}]}),
        "shoe",
    )
    .await;
    rounds(&g).await;
    let asked = "select count(*) from control.follow_up where rule_code = 'all'";
    let so_far = count(&db, asked).await;
    rounds(&g).await;
    assert_eq!(count(&db, asked).await, so_far);
    assert_eq!(
        count(
            &db,
            "select count(*) from control.follow_up where status = 'waiting'"
        )
        .await,
        0
    );
    let causes: Vec<String> = sqlx::query_scalar(
        "select e.command from control.follow_up f join kernel.event e on e.id = f.cause_event_id \
          where f.rule_code = 'all' order by e.seq",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        causes,
        ["rule.set", "item.add"],
        "for what a person did, and for nothing the job did"
    );
}

/// A follow-up that an approval rule holds waits with its request, in its chain: approved, by whoever may, it runs once, as
/// the rule's own permission lets it, and asks for no other.
#[tokio::test]
async fn a_held_follow_up_keeps_its_chain_when_it_is_approved() {
    for (decision, ends, journals) in [
        ("approval.approve", "done", 2),
        ("approval.reject", "refused", 1),
    ] {
        let db = TestDb::fresh().await;
        let g = gate(&db).await;
        for code in ["CASH", "SALES"] {
            ok(
                &g,
                "account.add",
                json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}),
                code,
            )
            .await;
        }
        ok(
            &g,
            "rule.set",
            json!({"code": "again", "applies_to": "group:journal", "effect": "follow-up", "condition": "true",
                   "follow_command": "journal.post", "follow_inputs": {"kind": "{kind}", "lines": "{lines}"}}),
            "r1",
        )
        .await;
        let journal = json!({"kind": "money", "lines": [
            {"account": "CASH", "amount_minor": 100, "currency": "SGD"},
            {"account": "SALES", "amount_minor": -100, "currency": "SGD"}]});
        ok(&g, "journal.post", journal, "j1").await;
        // from now on every journal is held, the job's too
        ok(
            &g,
            "rule.set",
            json!({"code": "look", "applies_to": "group:journal", "effect": "approval", "fact": "amount_minor",
                   "currency": "SGD", "over": "0"}),
            "r2",
        )
        .await;
        assert_eq!(rounds(&g).await, [0]);
        let status = "select status from control.follow_up";
        assert_eq!(scalar_text(&db, status).await, "held");
        assert_eq!(
            count(&db, "select count(*) from control.task").await,
            0,
            "no task: the request is there to decide"
        );
        let done = g
            .run(
                decision,
                &request(json!({"request": "APR-000001"})),
                Some("decided"),
                false,
            )
            .await;
        assert!(done.is_ok(), "{decision}: {done:?}");
        rounds(&g).await;
        assert_eq!(scalar_text(&db, status).await, ends);
        assert_eq!(
            count(&db, "select count(*) from control.pending_command").await,
            1
        );
        assert_eq!(
            count(&db, "select count(*) from control.follow_up").await,
            1
        );
        assert_eq!(of(&db, "journal.post").await, journals);
    }
}

/// A follow-up waiting since before the chain was kept is read as its own rule's.
#[tokio::test]
async fn a_follow_up_of_before_ends_too() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "rule.set",
        json!({"code": "name", "applies_to": "command:party.update", "effect": "follow-up", "condition": "true",
               "follow_command": "party.update", "follow_inputs": {"code": "{code}", "bank_checked": "no"}}),
        "name",
    )
    .await;
    ok(
        &g,
        "party.update",
        json!({"code": "P-ALICE", "phone": "+65 8000 0001"}),
        "start",
    )
    .await;
    sqlx::query("update control.follow_up set chain = '{}'")
        .execute(&db.owner)
        .await
        .unwrap();
    assert_eq!(rounds(&g).await, [1, 0]);
}
