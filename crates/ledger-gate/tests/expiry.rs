//! Tests of expiry and "propose only" (milestone M4, task 6: GAT-013 (a request can expire), ACC-015's "propose only").
//! Written before the code, from `docs/design/m4-gate-tql.md`, sections 7.2, 7.4 and 11.
//!
//! As these tests use them:
//!   A request waits as long as its rule says (`expires_after`, 7 days when not given). Gate::expire_due() (the job
//!   worker's round) still voids holds past their time, and now also closes each pending request past its time as
//!   `expired`, by an event `approval.expire` of the actor `job`, key `expire:<request>`; it returns how many it closed.
//!   An expired request cannot be decided (exit 2, approval.not-pending).
//!   permission.set {..., propose: true}: a permission that only proposes. A command allowed only by such a permission
//!   is held as a request (rule `propose-only`), whatever the rules say. An agent never has more than its person,
//!   proposing included: its person must hold the command too (to run it or to propose it). The person an agent acted
//!   for may decide a proposal (that is the point of proposing) when it may run the command itself; so may anyone else
//!   who may decide requests and run it.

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

fn person(code: &str) -> Principal {
    Principal {
        actor: code.into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

fn agent(code: &str, person: &str) -> Principal {
    Principal {
        actor: code.into(),
        kind: "agent".into(),
        on_behalf_of: Some(person.into()),
    }
}

/// Money accounts, `mgr` Manager at the root with its back-office agent `agent-b`, and the rule journal.limit (a
/// manager's money journal over SGD 500.00 needs approval), waiting `wait` (the rule's default when None).
async fn shop(g: &Gate, wait: Option<&str>) {
    for code in ["CASH", "SALES"] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
    }
    ok(
        g,
        "actor.add",
        json!({"code": "mgr", "kind": "person"}),
        "a1",
    )
    .await;
    ok(
        g,
        "role.grant",
        json!({"actor": "mgr", "role": "manager", "units": ["ROOT"]}),
        "g1",
    )
    .await;
    ok(
        g,
        "actor.add",
        json!({"code": "agent-b", "kind": "agent", "for": "mgr"}),
        "a2",
    )
    .await;
    ok(
        g,
        "role.grant",
        json!({"actor": "agent-b", "role": "back-office-agent", "units": ["ROOT"]}),
        "g2",
    )
    .await;
    let mut rule = json!({"code": "journal.limit", "applies_to": "group:journal", "effect": "approval",
        "fact": "amount_minor", "currency": "SGD", "over": "50000", "roles": ["manager"]});
    if let Some(wait) = wait {
        rule["expires_after"] = json!(wait);
    }
    ok(g, "rule.set", rule, "r1").await;
}

fn cash(minor: i64) -> Value {
    json!({"kind": "money", "lines": [
        {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
    ]})
}

async fn decide(g: &Gate, who: &Principal, command: &str, number: &str, key: &str) -> Reply {
    let mut asked = request(json!({"request": number}));
    asked.reason = Some("checked".into());
    g.run_as(who, command, &asked, Some(key), false).await
}

async fn status(g: &Gate, number: &str) -> String {
    let mut inputs = Map::new();
    inputs.insert("request".into(), json!(number));
    let reply = g.read("approval.get", &inputs).await;
    reply.result_value().unwrap()["status"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

/// mgr proposes 600.00: held. The request's number.
async fn held_journal(g: &Gate) -> String {
    let reply = g
        .run_as(
            &person("mgr"),
            "journal.post",
            &request(cash(60_000)),
            Some("p1"),
            false,
        )
        .await;
    assert_eq!(
        reply.error_body().map(|e| e.code),
        Some(ErrorCode::NeedsApproval),
        "{reply:?}"
    );
    reply.error_body().unwrap().facts["request"]
        .as_str()
        .unwrap()
        .to_string()
}

/// A role of the business's own, proposed by `who` (key `k`): its reply.
async fn propose_role(g: &Gate, who: &Principal, code: &str, key: &str) -> Reply {
    g.run_as(
        who,
        "role.add",
        &request(json!({"code": code, "name": "Cashier"})),
        Some(key),
        false,
    )
    .await
}

async fn role_exists(db: &TestDb, code: &str) -> bool {
    sqlx::query_scalar("select exists (select 1 from control.role where code = $1)")
        .bind(code)
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// The event of a command: (actor, on_behalf_of, approved_by), by command name.
async fn event_of(db: &TestDb, command: &str) -> (String, Option<String>, Option<String>) {
    let row = sqlx::query(
        "select a.code, p.code, x.code from kernel.event e \
           join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
           left join foundation.actor p on p.business_id = e.business_id and p.id = e.on_behalf_of \
           left join foundation.actor x on x.business_id = e.business_id and x.id = e.approved_by \
          where e.command = $1",
    )
    .bind(command)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    (row.get(0), row.get(1), row.get(2))
}

#[tokio::test]
async fn gat_013_a_request_not_decided_in_time_expires_as_an_event_of_the_job() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, Some("1 second")).await;
    let number = held_journal(&g).await;
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    assert_eq!(g.expire_due().await.unwrap(), 1, "the request is closed");
    assert_eq!(status(&g, &number).await, "expired");
    let row = sqlx::query(
        "select a.code, e.idempotency_key from kernel.event e \
           join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          where e.command = 'approval.expire'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        (row.get::<String, _>(0), row.get::<String, _>(1)),
        ("job".into(), format!("expire:{number}"))
    );
    let late = decide(&g, &person("owner"), "approval.approve", &number, "late").await;
    assert_eq!(late.exit_code(), 2, "{late:?}");
    assert_eq!(
        late.error_body()
            .unwrap()
            .rule
            .as_ref()
            .map(|r| r.id.as_str()),
        Some("approval.not-pending")
    );
    assert_eq!(
        g.expire_due().await.unwrap(),
        0,
        "a second round closes nothing more"
    );
}

#[tokio::test]
async fn a_request_in_its_time_does_not_expire() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    let number = held_journal(&g).await;
    assert_eq!(g.expire_due().await.unwrap(), 0);
    assert_eq!(status(&g, &number).await, "pending");
    let approved = decide(&g, &person("owner"), "approval.approve", &number, "ok1").await;
    assert!(approved.is_ok(), "{approved:?}");
}

#[tokio::test]
async fn acc_015_an_agent_that_may_only_propose_has_its_role_held() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    // managers and their back-office agents may propose access changes; the owner runs them
    for (role, key) in [("manager", "s1"), ("back-office-agent", "s2")] {
        ok(
            &g,
            "permission.set",
            json!({"role": role, "resource": "group:access", "scope": "unit", "propose": true}),
            key,
        )
        .await;
    }
    let proposed = propose_role(&g, &agent("agent-b", "mgr"), "cashier", "p1").await;
    assert_eq!(proposed.exit_code(), 3, "{proposed:?}");
    let error = proposed.error_body().unwrap();
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some("propose-only")
    );
    let number = error.facts["request"].as_str().unwrap().to_string();
    assert!(
        !role_exists(&db, "cashier").await,
        "nothing is added while proposed"
    );
    // mgr may only propose, so it may not decide it
    let by_mgr = decide(&g, &person("mgr"), "approval.approve", &number, "d1").await;
    assert_eq!(by_mgr.exit_code(), 5, "{by_mgr:?}");
    let by_owner = decide(&g, &person("owner"), "approval.approve", &number, "d2").await;
    assert!(by_owner.is_ok(), "{by_owner:?}");
    assert!(role_exists(&db, "cashier").await);
    assert_eq!(
        event_of(&db, "role.add").await,
        ("agent-b".into(), Some("mgr".into()), Some("owner".into()))
    );
    assert_eq!(status(&g, &number).await, "committed");
}

#[tokio::test]
async fn the_person_an_agent_proposed_for_may_decide_it() {
    // the point of proposing: the person decides what its agent proposed (a rule's hold forbids that person)
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    ok(
        &g,
        "permission.set",
        json!({"role": "manager", "resource": "group:access", "scope": "unit"}),
        "s1",
    )
    .await;
    ok(&g, "permission.set", json!({"role": "back-office-agent", "resource": "group:access", "scope": "unit", "propose": true}), "s2").await;
    let proposed = propose_role(&g, &agent("agent-b", "mgr"), "cashier", "p1").await;
    assert_eq!(proposed.exit_code(), 3, "{proposed:?}");
    let number = proposed.error_body().unwrap().facts["request"]
        .as_str()
        .unwrap()
        .to_string();
    let approvers = proposed.error_body().unwrap().facts["approvers"].clone();
    assert!(
        approvers.as_array().unwrap().contains(&json!("mgr")),
        "its person is listed to decide: {approvers}"
    );
    let by_mgr = decide(&g, &person("mgr"), "approval.approve", &number, "d1").await;
    assert!(by_mgr.is_ok(), "{by_mgr:?}");
    assert_eq!(
        event_of(&db, "role.add").await,
        ("agent-b".into(), Some("mgr".into()), Some("mgr".into()))
    );
}

#[tokio::test]
async fn propose_only_is_not_a_way_around_the_person() {
    // mgr holds nothing of access: its agent may not even propose
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    ok(&g, "permission.set", json!({"role": "back-office-agent", "resource": "group:access", "scope": "unit", "propose": true}), "s2").await;
    let proposed = propose_role(&g, &agent("agent-b", "mgr"), "cashier", "p1").await;
    assert_eq!(proposed.exit_code(), 5, "{proposed:?}");
    let requests: i64 = sqlx::query_scalar("select count(*) from control.pending_command")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(requests, 0, "nothing is held");
}

#[tokio::test]
async fn a_permission_that_runs_beside_one_that_proposes_lets_the_command_run() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    ok(
        &g,
        "permission.set",
        json!({"role": "manager", "resource": "group:access", "scope": "unit"}),
        "s1",
    )
    .await;
    ok(&g, "permission.set", json!({"role": "back-office-agent", "resource": "group:access", "scope": "unit", "propose": true}), "s2").await;
    ok(
        &g,
        "permission.set",
        json!({"role": "back-office-agent", "resource": "command:role.add", "scope": "unit"}),
        "s3",
    )
    .await;
    let ran = propose_role(&g, &agent("agent-b", "mgr"), "cashier", "p1").await;
    assert!(ran.is_ok(), "{ran:?}");
    assert!(role_exists(&db, "cashier").await);
}

#[tokio::test]
async fn a_person_who_may_only_propose_cannot_approve_its_own() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    ok(
        &g,
        "permission.set",
        json!({"role": "manager", "resource": "group:access", "scope": "unit", "propose": true}),
        "s1",
    )
    .await;
    let proposed = propose_role(&g, &person("mgr"), "cashier", "p1").await;
    assert_eq!(proposed.exit_code(), 3, "{proposed:?}");
    let number = proposed.error_body().unwrap().facts["request"]
        .as_str()
        .unwrap()
        .to_string();
    let own = decide(&g, &person("mgr"), "approval.approve", &number, "d1").await;
    assert_eq!(own.exit_code(), 5, "{own:?}");
    assert_eq!(status(&g, &number).await, "pending");
}

#[tokio::test]
async fn setting_propose_only_is_access_and_is_checked() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    // on another role: mgr itself holds nothing of access, so it may not set it
    let set = ok(
        &g,
        "permission.set",
        json!({"role": "accountant", "resource": "group:access", "propose": true}),
        "s0",
    )
    .await;
    assert_eq!(
        set["propose"],
        json!(true),
        "the reply says it only proposes: {set}"
    );
    let wrong = g
        .run(
            "permission.set",
            &request(json!({"role": "manager", "resource": "group:access", "propose": "yes"})),
            Some("s1"),
            false,
        )
        .await;
    assert_eq!(wrong.exit_code(), 4, "{wrong:?}");
    let by_mgr = g
        .run_as(
            &person("mgr"),
            "permission.set",
            &request(json!({"role": "manager", "resource": "group:access", "propose": true})),
            Some("s2"),
            false,
        )
        .await;
    assert_eq!(by_mgr.exit_code(), 5, "{by_mgr:?}");
}

#[tokio::test]
async fn a_request_past_its_time_cannot_be_decided_even_before_the_job_runs() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, Some("1 second")).await;
    let number = held_journal(&g).await;
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    let late = decide(&g, &person("owner"), "approval.approve", &number, "late").await;
    assert_eq!(late.exit_code(), 2, "{late:?}");
    assert_eq!(
        late.error_body()
            .unwrap()
            .rule
            .as_ref()
            .map(|r| r.id.as_str()),
        Some("approval.not-pending")
    );
    let rejected = decide(&g, &person("owner"), "approval.reject", &number, "late2").await;
    assert_eq!(rejected.exit_code(), 2, "{rejected:?}");
    // the job's round still closes it as expired
    assert_eq!(g.expire_due().await.unwrap(), 1);
    assert_eq!(status(&g, &number).await, "expired");
}

#[tokio::test]
async fn a_request_past_its_time_does_not_move_even_at_the_door() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, Some("1 second")).await;
    let number = held_journal(&g).await;
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    let moved =
        sqlx::query("update control.pending_command set status = 'committed' where number = $1")
            .bind(&number)
            .execute(&db.owner)
            .await;
    let code = match &moved {
        Err(sqlx::Error::Database(error)) => error.code().map(|c| c.to_string()),
        _ => None,
    };
    assert_eq!(
        code.as_deref(),
        Some("LG002"),
        "the database refuses: {moved:?}"
    );
}

#[tokio::test]
async fn a_request_in_its_time_is_not_expired_by_hand() {
    // approval.expire is the job's; the owner holds it through group:*, and still may not close a request early
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    let number = held_journal(&g).await;
    let early = g
        .run(
            "approval.expire",
            &request(json!({"request": number})),
            Some("e1"),
            false,
        )
        .await;
    assert_eq!(early.exit_code(), 2, "{early:?}");
    assert_eq!(
        early
            .error_body()
            .unwrap()
            .rule
            .as_ref()
            .map(|r| r.id.as_str()),
        Some("approval.not-due")
    );
    assert_eq!(status(&g, &number).await, "pending");
}

#[tokio::test]
async fn a_permission_to_decide_that_only_proposes_does_not_decide() {
    // the accountant may post journals, and may only propose decisions: it is not listed, and may not approve
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    ok(
        &g,
        "actor.add",
        json!({"code": "acc", "kind": "person"}),
        "a3",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "acc", "role": "accountant"}),
        "g3",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "accountant", "resource": "group:journal"}),
        "s1",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "accountant", "resource": "group:approval", "propose": true}),
        "s2",
    )
    .await;
    let reply = g
        .run_as(
            &person("mgr"),
            "journal.post",
            &request(cash(60_000)),
            Some("p1"),
            false,
        )
        .await;
    let error = reply.error_body().unwrap();
    let number = error.facts["request"].as_str().unwrap().to_string();
    assert!(
        !error.facts["approvers"]
            .as_array()
            .unwrap()
            .contains(&json!("acc")),
        "not listed: {:?}",
        error.facts["approvers"]
    );
    let by_acc = decide(&g, &person("acc"), "approval.approve", &number, "d1").await;
    assert_eq!(by_acc.exit_code(), 5, "{by_acc:?}");
    assert_eq!(status(&g, &number).await, "pending");
}

#[tokio::test]
async fn the_person_an_agent_acted_for_may_not_decide_what_a_rule_held() {
    // only a proposal is for the person to decide: a rule's hold of its agent's command goes to someone else
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    let reply = g
        .run_as(
            &agent("agent-b", "mgr"),
            "journal.post",
            &request(cash(60_000)),
            Some("p1"),
            false,
        )
        .await;
    let error = reply.error_body().unwrap();
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some("journal.limit"),
        "{reply:?}"
    );
    let number = error.facts["request"].as_str().unwrap().to_string();
    assert!(
        !error.facts["approvers"]
            .as_array()
            .unwrap()
            .contains(&json!("mgr")),
        "not listed: {:?}",
        error.facts["approvers"]
    );
    let by_mgr = decide(&g, &person("mgr"), "approval.approve", &number, "d1").await;
    assert_eq!(by_mgr.exit_code(), 5, "{by_mgr:?}");
    let by_owner = decide(&g, &person("owner"), "approval.approve", &number, "d2").await;
    assert!(by_owner.is_ok(), "{by_owner:?}");
}
