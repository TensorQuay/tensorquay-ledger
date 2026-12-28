//! Tests of approvals (milestone M4, task 5: GAT-012, GAT-013 (the proposer), GAT-017, GAT-018, GAT-019, ACC-007,
//! ACC-018). Written before the code, from `docs/design/m4-gate-tql.md`, sections 5.2, 6.2, 7.2, 7.3 and 8.1.
//!
//! As these tests use them:
//!   A command a rule holds is kept as a request (number APR-000001) and an event `approval.request` names the
//!   command, the proposer (and an agent's person), the rule and who may approve. Nothing else is written. The reply:
//!   `needs_approval`, exit 3, facts {request, approvers}.
//!   approval.approve {request}: the approver must be a person, not the proposer (nor an agent proposer's person), hold
//!     a permission for approval.approve (group approval) where the command lands, and be allowed to run the command,
//!     within their own limits. Then the command runs again, as its proposer, on the state as it is now, with the rule
//!     that held it set aside: done (its event names the proposer and `approved_by`), or refused (the request closes
//!     as refused). A request already decided: exit 2, rule `approval.not-pending`.
//!   approval.reject {request, reason}: the same checks; the request closes as rejected.
//!   approval.get {request}: the request and its status (pending, committed, refused, rejected, expired).

use ledger_api::{CommandRequest, ErrorCode, Reply, ReplyKind};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use ledger_kernel::{Role, Settings, connect};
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

/// Money accounts, shoes at Bugis, `mgr` Manager at the root with its back-office agent, and the fixtures' rule
/// journal.limit: a manager's money journal over SGD 500.00 needs approval.
async fn shop(g: &Gate) {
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
    ok(
        g,
        "rule.set",
        json!({"code": "journal.limit", "applies_to": "group:journal", "effect": "approval",
        "fact": "amount_minor", "currency": "SGD", "over": "50000", "roles": ["manager"]}),
        "r1",
    )
    .await;
}

fn cash(minor: i64) -> Value {
    json!({"kind": "money", "lines": [
        {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
    ]})
}

async fn cash_balance(db: &TestDb) -> i64 {
    sqlx::query_scalar(
        "select coalesce(sum(b.amount_posted_minor), 0)::bigint from kernel.balance b \
           join kernel.account a on a.business_id = b.business_id and a.id = b.account_id where a.code = 'CASH'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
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
async fn held(g: &Gate, db: &TestDb) -> String {
    let before = cash_balance(db).await;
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
    assert_eq!(reply.exit_code(), 3);
    assert_eq!(cash_balance(db).await, before, "nothing moves while held");
    reply.error_body().unwrap().facts["request"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn gat_012_a_journal_over_the_limit_is_held_and_its_request_is_an_event() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    assert_eq!(number, "APR-000001");
    let row = sqlx::query(
        "select e.command, a.code, e.result::text from kernel.event e \
           join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          where e.command = 'approval.request'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(row.get::<String, _>(1), "mgr", "the proposer");
    let result: String = row.get(2);
    assert!(
        result.contains("journal.post")
            && result.contains("journal.limit")
            && result.contains("owner"),
        "the command, the rule and who may approve: {result}"
    );
    assert_eq!(status(&g, &number).await, "pending");
}

#[tokio::test]
async fn gat_017_the_owner_approves_and_it_commits_naming_both() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    let before = cash_balance(&db).await;
    let approved = decide(&g, &person("owner"), "approval.approve", &number, "ok1").await;
    assert!(approved.is_ok(), "{approved:?}");
    assert_eq!(
        cash_balance(&db).await - before,
        60_000,
        "committed on the state as it is"
    );
    let row = sqlx::query(
        "select a.code, x.code from kernel.event e \
           join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
           join foundation.actor x on x.business_id = e.business_id and x.id = e.approved_by \
          where e.command = 'journal.post'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        (row.get::<String, _>(0), row.get::<String, _>(1)),
        ("mgr".into(), "owner".into())
    );
    assert_eq!(status(&g, &number).await, "committed");
    let verified = g.read("audit.verify", &Map::new()).await;
    assert!(
        verified
            .result_value()
            .unwrap()
            .to_string()
            .contains("true"),
        "the chain still holds: {verified:?}"
    );
}

#[tokio::test]
async fn gat_013_the_proposer_cannot_approve_and_acc_007_an_agent_cannot() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    assert_eq!(
        decide(&g, &person("mgr"), "approval.approve", &number, "x1")
            .await
            .exit_code(),
        5
    );
    assert_eq!(
        decide(
            &g,
            &agent("agent-b", "mgr"),
            "approval.approve",
            &number,
            "x2"
        )
        .await
        .exit_code(),
        5
    );
    assert_eq!(status(&g, &number).await, "pending");
}

#[tokio::test]
async fn acc_018_an_approver_within_their_own_limits() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "permission.set",
        json!({"role": "manager", "resource": "group:journal", "scope": "unit",
        "limits": {"amount_minor": "200000", "currency": "SGD"}}),
        "l1",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "accountant", "resource": "group:journal"}),
        "l2",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "acct", "kind": "person"}),
        "a3",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "acct", "role": "accountant"}),
        "g3",
    )
    .await;
    ok(
        &g,
        "rule.set",
        json!({"code": "big.journal", "applies_to": "group:journal", "effect": "approval",
        "fact": "amount_minor", "currency": "SGD", "over": "250000"}),
        "r2",
    )
    .await;
    let reply = g
        .run_as(
            &person("acct"),
            "journal.post",
            &request(cash(300_000)),
            Some("p1"),
            false,
        )
        .await;
    assert_eq!(reply.exit_code(), 3, "{reply:?}");
    let number = reply.error_body().unwrap().facts["request"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        decide(&g, &person("mgr"), "approval.approve", &number, "m1")
            .await
            .exit_code(),
        5,
        "the manager may not approve more than its own limit"
    );
    assert!(
        decide(&g, &person("owner"), "approval.approve", &number, "o1")
            .await
            .is_ok()
    );
}

/// GAT-017 (H5): an approval that committed, sent again under the approver's key, gives back its first answer, marked
/// as a replay, and writes nothing. Before, the event under the key was the held command's own (its actor the
/// proposer), so the replay took it for another command of another actor and answered a conflict (exit 6).
#[tokio::test]
async fn gat_017_a_committed_approval_sent_again_gives_its_first_answer() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    let before = cash_balance(&db).await;
    let first = decide(
        &g,
        &person("owner"),
        "approval.approve",
        &number,
        "approve-1",
    )
    .await;
    assert!(first.is_ok(), "{first:?}");
    let events: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let again = decide(
        &g,
        &person("owner"),
        "approval.approve",
        &number,
        "approve-1",
    )
    .await;
    assert_eq!(
        again.exit_code(),
        0,
        "its first answer, not a conflict: {again:?}"
    );
    assert!(again.is_replayed(), "{again:?}");
    assert_eq!(
        again.result_value(),
        first.result_value(),
        "the same result"
    );
    assert_eq!(again.idempotency_key(), Some("approve-1"));
    let after: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(after, events, "nothing written");
    assert_eq!(cash_balance(&db).await - before, 60_000, "committed once");
    assert_eq!(status(&g, &number).await, "committed");
}

/// GAT-017 (H5), the guards: the first answer of a committed approval is the approver's, for that request alone. Under
/// the approver's key, the proposer (whose name the event bears), another person who may approve, and the approver for
/// another request each get a conflict; an input approval.approve does not take is refused before any replay.
#[tokio::test]
async fn gat_017_a_committed_approvals_key_answers_no_one_else() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    ok(
        &g,
        "actor.add",
        json!({"code": "mgr2", "kind": "person"}),
        "a-mgr2",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "mgr2", "role": "manager", "units": ["ROOT"]}),
        "g-mgr2",
    )
    .await;
    let other = g
        .run_as(
            &person("mgr"),
            "journal.post",
            &request(cash(70_000)),
            Some("p2"),
            false,
        )
        .await;
    let other = other.error_body().unwrap().facts["request"]
        .as_str()
        .unwrap()
        .to_string();
    let first = decide(
        &g,
        &person("owner"),
        "approval.approve",
        &number,
        "approve-1",
    )
    .await;
    assert!(first.is_ok(), "{first:?}");
    let events = || async {
        sqlx::query_scalar::<_, i64>("select count(*) from kernel.event")
            .fetch_one(&db.owner)
            .await
            .unwrap()
    };
    let before = events().await;
    for (who, asked) in [("mgr", &number), ("mgr2", &number), ("owner", &other)] {
        let again = decide(&g, &person(who), "approval.approve", asked, "approve-1").await;
        assert_eq!(
            again.error_body().map(|e| e.code),
            Some(ErrorCode::Conflict),
            "{who} on {asked}: {again:?}"
        );
        assert!(!again.is_replayed(), "{again:?}");
    }
    let mut more = request(json!({"request": number, "note": "again"}));
    more.reason = Some("checked".into());
    let more = g
        .run_as(
            &person("owner"),
            "approval.approve",
            &more,
            Some("approve-1"),
            false,
        )
        .await;
    assert_eq!(more.exit_code(), 4, "not an input: {more:?}");
    assert!(!more.is_replayed(), "{more:?}");
    assert_eq!(events().await, before, "nothing written");
    assert_eq!(status(&g, &other).await, "pending");
}

#[tokio::test]
async fn gat_018_approved_but_no_longer_valid() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    for (code, kind) in [
        ("LOC-BUGIS", "quantity"),
        ("BND-SUPPLIERS", "boundary"),
        ("BND-CUSTOMERS", "boundary"),
    ] {
        ok(
            &g,
            "account.add",
            json!({"code": code, "name": code, "kind": kind}),
            code,
        )
        .await;
    }
    ok(
        &g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38-BLK"}]}),
        "i1",
    )
    .await;
    let shoes = |n: i64, from: &str, to: &str| {
        json!({"kind": "quantity", "lines": [
        {"account": from, "sku": "SHOE-38-BLK", "quantity": (-n).to_string()},
        {"account": to, "sku": "SHOE-38-BLK", "quantity": n.to_string()}]})
    };
    ok(
        &g,
        "journal.post",
        shoes(1, "BND-SUPPLIERS", "LOC-BUGIS"),
        "in",
    )
    .await;
    ok(
        &g,
        "rule.set",
        json!({"code": "every.sale", "applies_to": "group:journal", "effect": "approval",
        "fact": "quantity", "over": "0", "roles": ["manager"]}),
        "r2",
    )
    .await;
    let reply = g
        .run_as(
            &person("mgr"),
            "journal.post",
            &request(shoes(1, "LOC-BUGIS", "BND-CUSTOMERS")),
            Some("p1"),
            false,
        )
        .await;
    let number = reply.error_body().unwrap().facts["request"]
        .as_str()
        .unwrap()
        .to_string();
    // meanwhile the owner sells the last pair
    ok(
        &g,
        "journal.post",
        shoes(1, "LOC-BUGIS", "BND-CUSTOMERS"),
        "sold",
    )
    .await;
    let late = decide(&g, &person("owner"), "approval.approve", &number, "o1").await;
    assert_eq!(late.exit_code(), 2, "{late:?}");
    assert_eq!(
        late.error_body().unwrap().rule.as_ref().unwrap().id,
        "account.no-negative"
    );
    assert_eq!(status(&g, &number).await, "refused");
}

/// An approval the gate refused, sent again under its key, answers its first refusal: the same code (here forbidden,
/// exit 5: the proposer lost its right before the approval), the same words, marked as a replay, and nothing written.
/// Before, the approver's event under the key was replayed as done (exit 0).
#[tokio::test]
async fn gat_018_a_refused_approval_sent_again_gives_its_first_refusal() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    // meanwhile the proposer loses its role (the grant's id: role.grant's own answer, under its key, again)
    let grant = ok(
        &g,
        "role.grant",
        json!({"actor": "mgr", "role": "manager", "units": ["ROOT"]}),
        "g1",
    )
    .await;
    ok(&g, "role.revoke", json!({"grant": grant["grant"]}), "rv1").await;
    let first = decide(&g, &person("owner"), "approval.approve", &number, "o1").await;
    assert_eq!(first.exit_code(), 5, "{first:?}");
    assert_eq!(status(&g, &number).await, "refused");
    let events: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let again = decide(&g, &person("owner"), "approval.approve", &number, "o1").await;
    assert_eq!(again.exit_code(), 5, "the same code, kept: {again:?}");
    assert!(again.is_replayed(), "{again:?}");
    let (first, again) = (first.error_body().unwrap(), again.error_body().unwrap());
    assert_eq!(
        (&again.code, &again.message, &again.rule),
        (&first.code, &first.message, &first.rule),
        "the same refusal"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("select count(*) from kernel.event")
            .fetch_one(&db.owner)
            .await
            .unwrap(),
        events,
        "nothing written"
    );
    // a refusal recorded before the refusal was kept with it (none kept under the key): still a refusal, never done;
    // its first code was not kept, so it is answered as refused (exit 2), with the rule its event names
    sqlx::query("delete from control.refused_key where key = 'o1'")
        .execute(&db.owner)
        .await
        .unwrap();
    let old = decide(&g, &person("owner"), "approval.approve", &number, "o1").await;
    assert_eq!(old.exit_code(), 2, "{old:?}");
    assert!(old.is_replayed(), "{old:?}");
    assert_eq!(
        old.error_body()
            .unwrap()
            .rule
            .as_ref()
            .map(|r| r.id.as_str()),
        first.rule.as_ref().map(|r| r.id.as_str()),
        "the rule the event names"
    );
}

/// What a decision may leave behind, counted: events, the request's status, refusals kept under a key.
async fn traces(g: &Gate, db: &TestDb, number: &str) -> (i64, String, i64) {
    let events: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let kept: i64 = sqlx::query_scalar("select count(*) from control.refused_key")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    (events, status(g, number).await, kept)
}

/// A held command sent again under its key hears how its request ended, and by whom, not that it waits still (M8).
#[tokio::test]
async fn a_held_command_sent_again_hears_how_its_request_ended() {
    let ends: [(&str, &str, &str, bool); 3] = [
        ("owner", "rejected", "was rejected by owner", false),
        ("mgr", "rejected", "was taken back by mgr", false),
        ("job", "expired", "expired before anybody decided it", true),
    ];
    for (who, status, words, may_ask_again) in ends {
        let db = TestDb::fresh().await;
        let g = gate(&db).await;
        shop(&g).await;
        let number = held(&g, &db).await;
        let sent = async || {
            g.run_as(
                &person("mgr"),
                "journal.post",
                &request(cash(60_000)),
                Some("p1"),
                false,
            )
            .await
        };
        let waits = sent().await;
        assert_eq!(waits.exit_code(), 3, "it waits still: {waits:?}");
        if who == "job" {
            sqlx::query("update control.pending_command set expires_at = clock_timestamp() - interval '1 second'")
                .execute(&db.owner)
                .await
                .unwrap();
            assert_eq!(g.expire_due().await.unwrap(), 1);
        } else {
            let no = decide(&g, &person(who), "approval.reject", &number, "no").await;
            assert!(no.is_ok(), "{no:?}");
        }
        let before = traces(&g, &db, &number).await;
        let told = sent().await;
        assert!(told.is_replayed(), "{told:?}");
        assert_eq!(told.exit_code(), 2, "{told:?}");
        let error = told.error_body().unwrap();
        assert_eq!(
            error.rule.as_ref().map(|rule| rule.id.as_str()),
            Some("approval.not-pending")
        );
        assert!(
            error.message.contains(&format!("{number} {words}")),
            "{}",
            error.message
        );
        assert_eq!(
            error.message.contains("under a new key"),
            may_ask_again,
            "{}",
            error.message
        );
        assert_eq!(error.facts["status"], status);
        assert_eq!(traces(&g, &db, &number).await, before, "nothing written");
    }
}

/// Approved and booked, it answers as done: who approved it and by which event, and no amount. Nothing is written once more.
#[tokio::test]
async fn a_held_command_sent_again_once_booked_is_done() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    let yes = decide(&g, &person("owner"), "approval.approve", &number, "yes").await;
    assert!(yes.is_ok(), "{yes:?}");
    let before = (traces(&g, &db, &number).await, cash_balance(&db).await);
    let again = async |minor: i64| {
        g.run_as(
            &person("mgr"),
            "journal.post",
            &request(cash(minor)),
            Some("p1"),
            false,
        )
        .await
    };
    let told = again(60_000).await;
    assert_eq!(told.exit_code(), 0, "{told:?}");
    assert!(told.is_replayed(), "{told:?}");
    let result = told.result_value().unwrap();
    assert_eq!(
        json!([
            result["request"],
            result["status"],
            result["decided_by"],
            result["documents"]
        ]),
        json!([number, "committed", "owner", ["J-000001"]])
    );
    // the event as approval.get names it: its key is the approval's
    assert_eq!(result["event"]["command"], "journal.post");
    assert_eq!(result["event"]["key"], "yes");
    assert!(!result.to_string().contains("60000"), "no amount: {result}");
    // other inputs under the key are a conflict, as ever
    assert_eq!(again(70_000).await.exit_code(), 6);
    assert_eq!(
        (traces(&g, &db, &number).await, cash_balance(&db).await),
        before,
        "nothing is written"
    );
}

/// A decision sent as a dry run, under a key: it shows, and decides nothing.
async fn dry_run(g: &Gate, command: &str, number: &str, key: &str) -> Reply {
    let mut asked = request(json!({"request": number}));
    asked.reason = Some("checked".into());
    g.run_as(&person("owner"), command, &asked, Some(key), true)
        .await
}

/// GAT-030 (H4): a dry run of approval.approve shows what the approval would do, and decides nothing: no event, the request
/// still pending, nothing moved, no refusal kept; the approval for real, under the same key, works after it.
#[tokio::test]
async fn gat_030_a_dry_run_approval_decides_nothing() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    let (before, cash) = (traces(&g, &db, &number).await, cash_balance(&db).await);
    let shown = dry_run(&g, "approval.approve", &number, "approve-1").await;
    assert_eq!(traces(&g, &db, &number).await, before, "nothing decided");
    assert_eq!(shown.kind(), ReplyKind::Preview, "a preview: {shown:?}");
    assert_eq!(cash_balance(&db).await, cash, "nothing moved");
    let done = decide(
        &g,
        &person("owner"),
        "approval.approve",
        &number,
        "approve-1",
    )
    .await;
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(status(&g, &number).await, "committed");
}

/// GAT-030 (H4): a dry run of approval.reject decides nothing either: no event, the request still pending; the rejection for
/// real, under the same key, works after it.
#[tokio::test]
async fn gat_030_a_dry_run_rejection_decides_nothing() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    let before = traces(&g, &db, &number).await;
    let shown = dry_run(&g, "approval.reject", &number, "reject-1").await;
    assert_eq!(traces(&g, &db, &number).await, before, "nothing decided");
    assert_eq!(shown.kind(), ReplyKind::Preview, "a preview: {shown:?}");
    let done = decide(&g, &person("owner"), "approval.reject", &number, "reject-1").await;
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(status(&g, &number).await, "rejected");
}

/// GAT-030 (H4): a dry run of an approval the gate would refuse (the proposer lost its right meanwhile) shows the refusal and
/// closes nothing: no event, the request still pending, no refusal kept under the key; the approval for real, under
/// the same key, meets the same refusal and closes the request.
#[tokio::test]
async fn gat_030_a_dry_run_of_an_approval_the_gate_would_refuse_closes_nothing() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    let grant = ok(
        &g,
        "role.grant",
        json!({"actor": "mgr", "role": "manager", "units": ["ROOT"]}),
        "g1",
    )
    .await;
    ok(&g, "role.revoke", json!({"grant": grant["grant"]}), "rv1").await;
    let before = traces(&g, &db, &number).await;
    let shown = dry_run(&g, "approval.approve", &number, "approve-1").await;
    assert_eq!(
        traces(&g, &db, &number).await,
        before,
        "nothing closed, nothing kept"
    );
    assert_eq!(shown.exit_code(), 5, "the refusal it would meet: {shown:?}");
    let done = decide(
        &g,
        &person("owner"),
        "approval.approve",
        &number,
        "approve-1",
    )
    .await;
    assert_eq!(
        done.error_body().map(|e| e.code),
        shown.error_body().map(|e| e.code),
        "the same refusal: {done:?}"
    );
    assert_eq!(status(&g, &number).await, "refused");
}

#[tokio::test]
async fn gat_019_rejected_then_approved() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    let rejected = decide(&g, &person("owner"), "approval.reject", &number, "rej-1").await;
    assert!(rejected.is_ok(), "{rejected:?}");
    assert_eq!(status(&g, &number).await, "rejected");
    let after = decide(&g, &person("owner"), "approval.approve", &number, "o1").await;
    assert_eq!(after.exit_code(), 2, "{after:?}");
    assert_eq!(
        after.error_body().unwrap().rule.as_ref().unwrap().id,
        "approval.not-pending"
    );
}

#[tokio::test]
async fn two_approvals_at_once_commit_once() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "actor.add",
        json!({"code": "boss", "kind": "person"}),
        "a9",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "boss", "role": "owner"}),
        "g9",
    )
    .await;
    let number = held(&g, &db).await;
    let before = cash_balance(&db).await;
    let (owner, boss) = (person("owner"), person("boss"));
    let (a, b) = tokio::join!(
        decide(&g, &owner, "approval.approve", &number, "o1"),
        decide(&g, &boss, "approval.approve", &number, "b1")
    );
    assert_eq!(
        [a.is_ok(), b.is_ok()].iter().filter(|done| **done).count(),
        1,
        "{a:?} {b:?}"
    );
    assert_eq!(cash_balance(&db).await - before, 60_000, "once");
}

#[tokio::test]
async fn the_chain_covers_who_approved() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "actor.add",
        json!({"code": "boss", "kind": "person"}),
        "a9",
    )
    .await;
    let number = held(&g, &db).await;
    assert!(
        decide(&g, &person("owner"), "approval.approve", &number, "o1")
            .await
            .is_ok()
    );
    assert_eq!(verified(&g).await, json!(true));
    // someone with every key says another person approved: the chain finds it
    let values = db.env(Role::Admin);
    let settings = Settings::from_lookup(Role::Admin, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap();
    let admin = connect(&settings, 1).await.unwrap();
    let mut tx = admin.begin().await.unwrap();
    sqlx::query("set local session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "update kernel.event set approved_by = (select id from foundation.actor where code = 'boss') where idempotency_key = 'o1'",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    admin.close().await;
    assert_eq!(
        verified(&g).await,
        json!(false),
        "a changed approved_by breaks the chain"
    );
}

/// Whether the chain of events holds.
async fn verified(g: &Gate) -> Value {
    g.read("audit.verify", &Map::new())
        .await
        .result_value()
        .unwrap()["ok"]
        .clone()
}

#[tokio::test]
async fn an_agent_cannot_decide_even_with_a_role_that_could() {
    // ACC-007 by itself: an agent for the owner, given a role that decides approvals, is still not a person
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "role.add",
        json!({"code": "approver-agent", "name": "Approver agent", "for_kind": "agent"}),
        "x1",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "approver-agent", "resource": "group:*"}),
        "x2",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "agent-o", "kind": "agent", "for": "owner"}),
        "x3",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "agent-o", "role": "approver-agent"}),
        "x4",
    )
    .await;
    let number = held(&g, &db).await;
    let by_agent = decide(
        &g,
        &agent("agent-o", "owner"),
        "approval.approve",
        &number,
        "x5",
    )
    .await;
    assert_eq!(by_agent.exit_code(), 5, "{by_agent:?}");
    assert_eq!(status(&g, &number).await, "pending");
}

#[tokio::test]
async fn an_approver_must_reach_where_the_command_lands() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "unit.add",
        json!({"code": "RETAIL", "name": "Retail"}),
        "u1",
    )
    .await;
    ok(
        &g,
        "unit.add",
        json!({"code": "WHOLESALE", "name": "Wholesale"}),
        "u2",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "wh", "kind": "person"}),
        "w1",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "wh", "role": "manager", "units": ["WHOLESALE"]}),
        "w2",
    )
    .await;
    let mut in_retail = cash(60_000);
    in_retail["unit"] = json!("RETAIL");
    let reply = g
        .run_as(
            &person("mgr"),
            "journal.post",
            &request(in_retail),
            Some("p1"),
            false,
        )
        .await;
    let number = reply.error_body().unwrap().facts["request"]
        .as_str()
        .unwrap()
        .to_string();
    let approvers = serde_json::to_string(&reply.error_body().unwrap().facts["approvers"]).unwrap();
    assert!(
        !approvers.contains("\"wh\""),
        "wh does not reach RETAIL: {approvers}"
    );
    // it lands where wh does not reach: it is not theirs to find (M8)
    let not_found = decide(&g, &person("wh"), "approval.approve", &number, "w3").await;
    assert_eq!(
        not_found.error_body().map(|e| e.message.clone()),
        Some(format!("there is no request {number}"))
    );
    // one who may decide requests everywhere, but journals at WHOLESALE only, finds it and may not decide it
    ok(
        &g,
        "role.add",
        json!({"code": "decider", "name": "Decider", "for_kind": "person"}),
        "w4",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "decider", "resource": "group:approval", "scope": "all"}),
        "w5",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "wh", "role": "decider"}),
        "w6",
    )
    .await;
    let refused = decide(&g, &person("wh"), "approval.approve", &number, "w7").await;
    assert_eq!(refused.exit_code(), 5);
    // the reach is checked first, by its own words: since M4, task 6 the check of where a permit runs refuses this
    // too, and without the words no test could tell the two apart (found in M5, task 1c)
    let words = refused
        .error_body()
        .map(|e| e.message.clone())
        .unwrap_or_default();
    assert!(
        words.contains("lands outside the units of wh"),
        "refused for its reach: {words}"
    );
}

#[tokio::test]
async fn a_decided_request_does_not_move_again_even_at_the_door() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    assert!(
        decide(&g, &person("owner"), "approval.reject", &number, "rej-1")
            .await
            .is_ok()
    );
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

/// M6, task 5 (found by OPS-006): a held command sent again with its key, as a restarted run would, is held still, by
/// the same request, and nothing new is written. Before the fix it was answered as a conflict (exit 6).
#[tokio::test]
async fn a_held_command_sent_again_with_its_key_is_held_still_by_the_same_request() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    let events: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let again = g
        .run_as(
            &person("mgr"),
            "journal.post",
            &request(cash(60_000)),
            Some("p1"),
            false,
        )
        .await;
    assert_eq!(again.exit_code(), 3, "held, not a conflict: {again:?}");
    assert!(again.is_replayed(), "{again:?}");
    let error = again.error_body().unwrap();
    assert_eq!(error.facts["request"], number.as_str());
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some("journal.limit")
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("select count(*) from kernel.event")
            .fetch_one(&db.owner)
            .await
            .unwrap(),
        events,
        "nothing written"
    );
    // another actor, or other inputs, under the same key: a conflict still (GAT-021)
    let other = g
        .run_as(
            &person("mgr"),
            "journal.post",
            &request(cash(70_000)),
            Some("p1"),
            false,
        )
        .await;
    assert_eq!(other.exit_code(), 6, "{other:?}");
}

/// Two rules that both ask for approval: one request that names both, and one approval that settles both (M8: the
/// second rule stopped the approval, and the request closed as refused, whoever approved).
#[tokio::test]
async fn two_approval_rules_one_approval() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    // the second is an expression, judged apart from the threshold
    ok(
        &g,
        "rule.set",
        json!({"code": "journal.sgd", "applies_to": "command:journal.post", "effect": "approval",
               "condition": "amount > 100.00", "currency": "SGD", "roles": ["manager"], "expires_after": "1 day"}),
        "r2",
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
    let e = reply.error_body().unwrap().clone();
    assert_eq!(e.code, ErrorCode::NeedsApproval, "{e:?}");
    let number = e.facts["request"].as_str().unwrap().to_string();
    let approved = decide(&g, &person("owner"), "approval.approve", &number, "o1").await;
    assert!(approved.is_ok(), "one approval is enough: {approved:?}");
    assert_eq!(status(&g, &number).await, "committed");
    assert_eq!(cash_balance(&db).await, 60_000);
    let codes = |rules: &Value| -> Vec<String> {
        rules
            .as_array()
            .unwrap()
            .iter()
            .map(|rule| rule["code"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        codes(&json!(e.facts["rules"])),
        ["journal.limit", "journal.sgd"]
    );
    assert!(
        e.message.contains("journal.limit") && e.message.contains("journal.sgd"),
        "{e:?}"
    );
    // the shorter of their waits
    let days: f64 = sqlx::query_scalar(
        "select (extract(epoch from expires_at - created_at) / 86400)::float8 from control.pending_command",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!((0.9..1.1).contains(&days), "{days}");
}

/// A rule that begins to hold while a request waits: the approval does not pass it by, and does not close the request.
/// It waits still, the rule added; who looks again and approves records it.
#[tokio::test]
async fn a_rule_that_holds_since_keeps_the_request_waiting() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let number = held(&g, &db).await;
    ok(
        &g,
        "rule.set",
        json!({"code": "every.journal", "applies_to": "group:journal", "effect": "approval",
               "fact": "amount_minor", "currency": "SGD", "over": "100", "roles": ["manager"]}),
        "r2",
    )
    .await;
    let count = async || -> i64 {
        sqlx::query_scalar("select count(*) from kernel.event")
            .fetch_one(&db.owner)
            .await
            .unwrap()
    };
    // previewed: said, and nothing written
    let before = count().await;
    let mut asked = request(json!({"request": number}));
    asked.reason = Some("checked".into());
    let look = g
        .run_as(&person("owner"), "approval.approve", &asked, None, true)
        .await;
    assert_eq!(look.exit_code(), 3, "{look:?}");
    assert_eq!(count().await, before);
    let first = decide(&g, &person("owner"), "approval.approve", &number, "o1").await;
    let e = first.error_body().unwrap();
    assert_eq!(e.code, ErrorCode::NeedsApproval, "{e:?}");
    assert!(
        e.message.contains("every.journal") && e.message.contains("waits still"),
        "{e:?}"
    );
    assert_eq!(status(&g, &number).await, "pending");
    assert_eq!(cash_balance(&db).await, 0);
    let rules: Vec<String> = sqlx::query_scalar("select rules from control.pending_command")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(rules, ["journal.limit", "every.journal"]);
    // the same press again: the same answer, and nothing more written
    let written = count().await;
    let again = decide(&g, &person("owner"), "approval.approve", &number, "o1").await;
    assert!(again.is_replayed(), "{again:?}");
    assert_eq!(again.error_body().unwrap().message, e.message);
    assert_eq!(count().await, written);
    // looked at again, and decided
    let second = decide(&g, &person("owner"), "approval.approve", &number, "o2").await;
    assert!(second.is_ok(), "{second:?}");
    assert_eq!(status(&g, &number).await, "committed");
    assert_eq!(cash_balance(&db).await, 60_000);
    let ok: bool = sqlx::query_scalar(
        "select (kernel.verify_chain((select id from foundation.business)) ->> 'ok')::boolean",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(ok, "the chain verifies");
}

/// An actor who has been disabled is stopped: what they asked for before is not run in their name, whoever approves
/// (M8). The agent, and the person an agent asked for; and the disabling says how many of theirs wait.
#[tokio::test]
async fn a_disabled_agent_s_request_is_not_run() {
    for stopped in ["agent-b", "mgr"] {
        let db = TestDb::fresh().await;
        let g = gate(&db).await;
        shop(&g).await;
        let asked = async |key: &str| {
            let reply = g
                .run_as(
                    &agent("agent-b", "mgr"),
                    "journal.post",
                    &request(cash(60_000)),
                    Some(key),
                    false,
                )
                .await;
            reply.error_body().unwrap().facts["request"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (approved, rejected, looked_at) =
            (asked("a-1").await, asked("a-2").await, asked("a-3").await);
        let done = ok(&g, "actor.disable", json!({"actor": stopped}), "stop").await;
        let reply = decide(&g, &person("owner"), "approval.approve", &approved, "o1").await;
        assert!(
            !reply.is_ok(),
            "{stopped} is stopped, and it ran: {reply:?}"
        );
        let e = reply.error_body().unwrap();
        assert_eq!(e.code, ErrorCode::Refused, "{stopped}: {e:?}");
        assert_eq!(e.rule.as_ref().unwrap().id, "approval.asker-disabled");
        // the one who is gone, and not the other
        assert!(
            e.message
                .contains(&format!("and {stopped} no longer acts here")),
            "{e:?}"
        );
        assert_eq!(status(&g, &approved).await, "refused");
        // to say no is always possible
        assert!(
            decide(&g, &person("owner"), "approval.reject", &rejected, "o2")
                .await
                .is_ok()
        );
        assert_eq!(cash_balance(&db).await, 0, "{stopped}: nothing recorded");
        let look = g
            .run_as(
                &person("owner"),
                "approval.approve",
                &request(json!({"request": looked_at})),
                None,
                true,
            )
            .await;
        assert_eq!(
            look.error_body().unwrap().rule.as_ref().unwrap().id,
            "approval.asker-disabled"
        );
        assert_eq!(done["requests_waiting"], 3, "{done}");
    }
}

/// A key revoked stops the key: its agent is active still, so what it asked for may be decided, and the revoking says
/// how many wait.
#[tokio::test]
async fn a_revoked_key_says_what_still_waits() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let issued = ok(
        &g,
        "credential.issue",
        json!({"actor": "agent-b", "label": "laptop"}),
        "k1",
    )
    .await;
    let reply = g
        .run_as(
            &agent("agent-b", "mgr"),
            "journal.post",
            &request(cash(60_000)),
            Some("a-1"),
            false,
        )
        .await;
    let number = reply.error_body().unwrap().facts["request"]
        .as_str()
        .unwrap()
        .to_string();
    let done = ok(
        &g,
        "credential.revoke",
        json!({"credential": issued["credential_id"]}),
        "rv",
    )
    .await;
    assert_eq!(done["requests_waiting"], 1, "{done}");
    assert!(
        decide(&g, &person("owner"), "approval.approve", &number, "o1")
            .await
            .is_ok()
    );
}

/// A rule of an effect this gate does not know, written by a later version: it holds the command, and is shown as one
/// that does; it is never passed over.
#[tokio::test]
async fn an_unknown_effect_holds() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    sqlx::query("alter table control.rule drop constraint rule_effect_check")
        .execute(&db.owner)
        .await
        .unwrap();
    sqlx::query("update control.rule set effect = 'of-a-later-version'")
        .execute(&db.owner)
        .await
        .unwrap();
    let number = held(&g, &db).await;
    assert_eq!(status(&g, &number).await, "pending");
    let described = g.read("business.describe", &Map::new()).await;
    let held_by = described.result_value().unwrap()["held_by"].to_string();
    assert!(
        held_by.contains("journal.limit") && held_by.contains("needs approval"),
        "{held_by}"
    );
}

/// Whose request it is may take it back (F3): the person an agent asked for, and who asked. Nothing of it is recorded, and
/// the record says that it was withdrawn, not decided. To approve it stays closed to both.
#[tokio::test]
async fn one_s_own_request_is_withdrawn() {
    let (owner, mgr, bot) = (person("owner"), person("mgr"), agent("agent-b", "mgr"));
    // who asked, who takes it back
    for (asker, who) in [(&bot, &mgr), (&bot, &bot), (&mgr, &mgr)] {
        let db = TestDb::fresh().await;
        let g = gate(&db).await;
        shop(&g).await;
        let reply = g
            .run_as(
                asker,
                "journal.post",
                &request(cash(60_000)),
                Some("ask"),
                false,
            )
            .await;
        let number = reply.error_body().unwrap().facts["request"]
            .as_str()
            .unwrap()
            .to_string();
        let approved = decide(&g, who, "approval.approve", &number, "yes").await;
        assert_eq!(
            approved.error_body().unwrap().code,
            ErrorCode::Forbidden,
            "{approved:?}"
        );
        let done = decide(&g, who, "approval.reject", &number, "no").await;
        assert!(done.is_ok(), "{}: {done:?}", who.actor);
        assert_eq!(
            done.result_value().unwrap()["withdrawn_by"],
            who.actor.as_str()
        );
        let inputs = Map::from_iter([("request".to_string(), json!(number))]);
        let seen = g.read_as(&owner, "approval.get", &inputs).await;
        let seen = seen.result_value().unwrap();
        assert_eq!(
            (&seen["status"], &seen["withdrawn_by"]),
            (&json!("rejected"), &json!(who.actor))
        );
        assert_eq!(cash_balance(&db).await, 0);
        let late = decide(&g, &owner, "approval.approve", &number, "late").await;
        assert_eq!(
            late.error_body().unwrap().rule.as_ref().unwrap().id,
            "approval.not-pending"
        );
    }
}

/// Only one's own: an agent does not take back what its person asked, nor what another agent of theirs did; and the
/// owner's rejection is a decision, not a withdrawal.
#[tokio::test]
async fn an_agent_withdraws_only_what_it_asked() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "actor.add",
        json!({"code": "agent-c", "kind": "agent", "for": "mgr"}),
        "c",
    )
    .await;
    let mut numbers = Vec::new();
    for (asker, key) in [(person("mgr"), "m"), (agent("agent-b", "mgr"), "b")] {
        let reply = g
            .run_as(
                &asker,
                "journal.post",
                &request(cash(60_000)),
                Some(key),
                false,
            )
            .await;
        numbers.push(
            reply.error_body().unwrap().facts["request"]
                .as_str()
                .unwrap()
                .to_string(),
        );
    }
    for (who, number) in [
        ("agent-b", &numbers[0]),
        ("agent-c", &numbers[0]),
        ("agent-c", &numbers[1]),
    ] {
        let reply = decide(
            &g,
            &agent(who, "mgr"),
            "approval.reject",
            number,
            &format!("{who}-{number}"),
        )
        .await;
        assert_eq!(
            reply.error_body().unwrap().code,
            ErrorCode::Forbidden,
            "{who}: {reply:?}"
        );
        assert_eq!(status(&g, number).await, "pending");
    }
    let decided = decide(&g, &person("owner"), "approval.reject", &numbers[1], "o").await;
    assert!(
        decided.result_value().unwrap()["withdrawn_by"].is_null(),
        "{decided:?}"
    );
}

/// The upgrade of a business that holds requests: one that waits, one decided and one expired each keep the one rule that
/// held them, the table's guards are back in force, and the one that waits can be decided.
#[tokio::test]
async fn requests_of_before_keep_their_rule() {
    let db = TestDb::at(72).await;
    let business: String = sqlx::query_scalar(
        "insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore') returning id::text",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    sqlx::query("insert into foundation.actor (business_id, code, kind) values ($1::uuid, 'owner', 'person'), ($1::uuid, 'mgr', 'person')")
        .bind(&business)
        .execute(&db.owner)
        .await
        .unwrap();
    for (n, status) in ["pending", "rejected", "expired"].into_iter().enumerate() {
        sqlx::query(
            "insert into control.pending_command (business_id, number, command, inputs, proposed_by, rule_code, status, \
                                                  request_event_id, expires_at) \
             select a.business_id, $2, 'journal.post', '{}', a.id, 'journal.limit', $3, uuidv7(), \
                    clock_timestamp() + interval '7 days' \
               from foundation.actor a where a.business_id = $1::uuid and a.code = 'mgr'",
        )
        .bind(&business)
        .bind(format!("APR-00000{}", n + 1))
        .bind(status)
        .execute(&db.owner)
        .await
        .unwrap();
    }
    ledger_kernel::migrate(&db.owner).await.unwrap();
    let rules: Vec<Vec<String>> =
        sqlx::query_scalar("select rules from control.pending_command order by number")
            .fetch_all(&db.owner)
            .await
            .unwrap();
    assert_eq!(rules, vec![vec!["journal.limit".to_string()]; 3]);
    let guarded =
        sqlx::query("update control.pending_command set reason = 'x' where number = 'APR-000002'")
            .execute(&db.owner)
            .await;
    assert!(guarded.is_err(), "a decided request stays as it is");
    let g = Gate::open(db.app.clone()).await.unwrap();
    let done = decide(&g, &person("owner"), "approval.reject", "APR-000001", "no").await;
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(status(&g, "APR-000001").await, "rejected");
}
