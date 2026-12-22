//! Tests of reading one's own request (milestone M8; case GAT-029). Written before the code, from
//! `docs/design/m4-gate-tql.md`, section 6.2, "Reading one's own request".
//!
//! As these tests use them:
//!   approval.get {request} is answered to whoever holds the approval right, as before, and, for that one request, to
//!   the actor that proposed it (an agent: while it acts for the same person) and to the person an agent proposed it
//!   for. Its answer carries `event`, {seq, command, key} of the event that decided it: null while it waits.
//!   Anyone else: `forbidden`, rule `access.not-permitted`, in the same words whether or not the request exists.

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

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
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

/// Money accounts (TILL may not go below zero); the role `clerk`, which posts journals and holds no approval right;
/// the clerks `cleo` and `carl`; their agents (cleo has two); the manager `mgr`; and a rule that holds a clerk's
/// journal over SGD 500.00, for `wait` (7 days when None).
async fn shop(g: &Gate, wait: Option<&str>) {
    for (code, negative) in [("CASH", true), ("SALES", true), ("TILL", false)] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": negative}), code).await;
    }
    ok(
        g,
        "role.add",
        json!({"code": "clerk", "name": "Clerk", "for_kind": "person"}),
        "r-clerk",
    )
    .await;
    ok(
        g,
        "permission.set",
        json!({"role": "clerk", "resource": "group:journal", "scope": "unit"}),
        "p-clerk",
    )
    .await;
    for (code, role) in [("cleo", "clerk"), ("carl", "clerk"), ("mgr", "manager")] {
        ok(
            g,
            "actor.add",
            json!({"code": code, "kind": "person"}),
            &format!("a-{code}"),
        )
        .await;
        ok(
            g,
            "role.grant",
            json!({"actor": code, "role": role, "units": ["ROOT"]}),
            &format!("g-{code}"),
        )
        .await;
    }
    for (code, whose) in [
        ("cleo-agent", "cleo"),
        ("cleo-agent-2", "cleo"),
        ("carl-agent", "carl"),
    ] {
        ok(
            g,
            "actor.add",
            json!({"code": code, "kind": "agent", "for": whose}),
            &format!("a-{code}"),
        )
        .await;
        ok(
            g,
            "role.grant",
            json!({"actor": code, "role": "back-office-agent", "units": ["ROOT"]}),
            &format!("g-{code}"),
        )
        .await;
    }
    let mut rule = json!({"code": "journal.limit", "applies_to": "group:journal", "effect": "approval",
        "fact": "amount_minor", "currency": "SGD", "over": "50000", "roles": ["clerk"]});
    if let Some(wait) = wait {
        rule["expires_after"] = json!(wait);
    }
    ok(g, "rule.set", rule, "r1").await;
}

fn moved(to: &str, from: &str) -> Value {
    json!({"kind": "money", "lines": [
        {"account": to, "amount_minor": 60_000, "currency": "SGD"},
        {"account": from, "amount_minor": -60_000, "currency": "SGD"}
    ]})
}

/// `who` posts SGD 600.00, and it is held: the request's number.
async fn held(g: &Gate, who: &Principal, journal: Value) -> String {
    let reply = g
        .run_as(who, "journal.post", &request(journal), Some("p1"), false)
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

async fn decide(g: &Gate, who: &Principal, command: &str, number: &str, key: &str) -> Reply {
    let mut asked = request(json!({"request": number}));
    asked.reason = Some("checked".into());
    g.run_as(who, command, &asked, Some(key), false).await
}

async fn get(g: &Gate, who: &Principal, number: &str) -> Reply {
    let mut inputs = Map::new();
    inputs.insert("request".into(), json!(number));
    g.read_as(who, "approval.get", &inputs).await
}

/// The request as cleo's agent, which proposed it, and cleo, whom it acted for, both read it: the same answer.
async fn read_by_both(g: &Gate, number: &str) -> Value {
    let by_agent = get(g, &agent("cleo-agent", "cleo"), number).await;
    assert!(by_agent.is_ok(), "its proposer reads it: {by_agent:?}");
    let by_person = get(g, &person("cleo"), number).await;
    assert!(by_person.is_ok(), "its person reads it: {by_person:?}");
    let seen = by_agent.result_value().unwrap().clone();
    assert_eq!(&seen, by_person.result_value().unwrap());
    assert_eq!(seen["proposed_by"], "cleo-agent");
    assert_eq!(seen["on_behalf_of"], "cleo");
    seen
}

/// The event under a key, as `approval.get` names it.
async fn event_under(db: &TestDb, key: &str, command: &str) -> Value {
    let seq: i64 = sqlx::query_scalar(
        "select seq from kernel.event where idempotency_key = $1 and command = $2",
    )
    .bind(key)
    .bind(command)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    json!({"seq": seq, "command": command, "key": key})
}

fn assert_forbidden(reply: &Reply, who: &str) {
    let error = reply
        .error_body()
        .unwrap_or_else(|| panic!("{who} reads it: {reply:?}"));
    assert_eq!(error.code, ErrorCode::Forbidden, "{who}: {reply:?}");
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some("access.not-permitted"),
        "{who}"
    );
}

#[tokio::test]
async fn gat_029_while_it_waits_its_proposer_and_its_person_read_it() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    let number = held(&g, &agent("cleo-agent", "cleo"), moved("CASH", "SALES")).await;
    let seen = read_by_both(&g, &number).await;
    assert_eq!(seen["status"], "pending");
    assert!(
        seen.as_object().unwrap().contains_key("event") && seen["event"].is_null(),
        "no event yet: {seen}"
    );
}

#[tokio::test]
async fn gat_029_once_approved_they_read_who_decided_and_the_event_it_made() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    let number = held(&g, &agent("cleo-agent", "cleo"), moved("CASH", "SALES")).await;
    let approved = decide(&g, &person("owner"), "approval.approve", &number, "d1").await;
    assert!(approved.is_ok(), "{approved:?}");
    let seen = read_by_both(&g, &number).await;
    assert_eq!(seen["status"], "committed");
    assert_eq!(seen["decided_by"], "owner");
    assert_eq!(seen["event"], event_under(&db, "d1", "journal.post").await);
}

#[tokio::test]
async fn gat_029_once_rejected_they_read_why() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    let number = held(&g, &agent("cleo-agent", "cleo"), moved("CASH", "SALES")).await;
    let rejected = decide(&g, &person("owner"), "approval.reject", &number, "d1").await;
    assert!(rejected.is_ok(), "{rejected:?}");
    let seen = read_by_both(&g, &number).await;
    assert_eq!(seen["status"], "rejected");
    assert_eq!(seen["reason"], "checked");
    assert_eq!(
        seen["event"],
        event_under(&db, "d1", "approval.reject").await
    );
}

#[tokio::test]
async fn gat_029_approved_but_no_longer_valid_they_read_that_it_was_refused() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    ok(&g, "journal.post", moved("TILL", "SALES"), "in").await;
    let number = held(&g, &agent("cleo-agent", "cleo"), moved("CASH", "TILL")).await;
    // meanwhile the owner empties the till
    ok(&g, "journal.post", moved("CASH", "TILL"), "out").await;
    let late = decide(&g, &person("owner"), "approval.approve", &number, "d1").await;
    assert_eq!(late.exit_code(), 2, "{late:?}");
    let seen = read_by_both(&g, &number).await;
    assert_eq!(seen["status"], "refused");
    assert_eq!(
        seen["event"],
        event_under(&db, "d1", "approval.approve").await
    );
}

#[tokio::test]
async fn gat_029_once_expired_they_read_that() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, Some("1 second")).await;
    let number = held(&g, &agent("cleo-agent", "cleo"), moved("CASH", "SALES")).await;
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    assert_eq!(g.expire_due().await.unwrap(), 1, "the request is closed");
    let seen = read_by_both(&g, &number).await;
    assert_eq!(seen["status"], "expired");
    assert_eq!(
        seen["event"],
        event_under(&db, &format!("expire:{number}"), "approval.expire").await
    );
}

#[tokio::test]
async fn gat_029_a_person_s_own_request_is_the_person_s_not_their_agent_s() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    let number = held(&g, &person("cleo"), moved("CASH", "SALES")).await;
    let own = get(&g, &person("cleo"), &number).await;
    assert!(own.is_ok(), "{own:?}");
    assert_eq!(own.result_value().unwrap()["status"], "pending");
    let by_agent = get(&g, &agent("cleo-agent", "cleo"), &number).await;
    assert_forbidden(&by_agent, "cleo's agent, which did not make it");
}

#[tokio::test]
async fn gat_029_no_one_else_reads_it_nor_learns_whether_it_exists() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    let number = held(&g, &agent("cleo-agent", "cleo"), moved("CASH", "SALES")).await;
    for who in [
        person("carl"),
        agent("carl-agent", "carl"),
        agent("cleo-agent-2", "cleo"),
        // the same agent, acting for someone else
        agent("cleo-agent", "carl"),
    ] {
        let theirs = get(&g, &who, &number).await;
        assert_forbidden(&theirs, &format!("{who:?}"));
        let nothing = get(&g, &who, "APR-999999").await;
        assert_eq!(
            format!("{:?}", theirs.error_body()),
            format!("{:?}", nothing.error_body()),
            "the same words whether or not it exists"
        );
    }
}

#[tokio::test]
async fn gat_029_the_approval_right_reads_every_request_as_before() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    let number = held(&g, &agent("cleo-agent", "cleo"), moved("CASH", "SALES")).await;
    for who in ["owner", "mgr"] {
        let seen = get(&g, &person(who), &number).await;
        assert!(seen.is_ok(), "{who}: {seen:?}");
        let nothing = get(&g, &person(who), "APR-999999").await;
        assert_eq!(
            nothing.error_body().map(|e| e.code),
            Some(ErrorCode::Invalid),
            "{who}: {nothing:?}"
        );
    }
}

#[tokio::test]
async fn gat_029_to_read_it_is_not_to_decide_it() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, None).await;
    let number = held(&g, &agent("cleo-agent", "cleo"), moved("CASH", "SALES")).await;
    for (n, who) in [person("cleo"), agent("cleo-agent", "cleo")]
        .iter()
        .enumerate()
    {
        let reply = decide(&g, who, "approval.approve", &number, &format!("yes-{n}")).await;
        assert_eq!(reply.exit_code(), 5, "{who:?}: {reply:?}");
    }
    let seen = get(&g, &person("owner"), &number).await;
    assert_eq!(seen.result_value().unwrap()["status"], "pending");
    // to take it back is theirs, and it is said to be that (fix-held-by-two)
    let back = decide(
        &g,
        &agent("cleo-agent", "cleo"),
        "approval.reject",
        &number,
        "back",
    )
    .await;
    assert_eq!(back.exit_code(), 0, "{back:?}");
    assert_eq!(back.result_value().unwrap()["withdrawn_by"], "cleo-agent");
}

#[tokio::test]
async fn gat_029_describe_says_who_may_read_it() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let described = g.describe("approval.get").await.unwrap();
    let summary = described["summary"].as_str().unwrap_or_default();
    assert!(
        summary.contains("whoever made the request may read it"),
        "{summary}"
    );
}
