//! Tests of the state token (milestone M4, task 3: cases GAT-011, GAT-015, GAT-016, and GAT-002 again with a token).
//! Written before the code, from `docs/design/m4-gate-tql.md`, sections 6.1 and 7.1, and decision 0007.
//!
//! As these tests use them:
//!   A preview (a dry run) answers with a state token: the versions of the balances, records and documents the
//!   command's outcome depends on (its handler's read set), bound to the command and a digest of its inputs.
//!   A commit that carries `state_token` is refused with `conflict`, exit 6, rule `gate.state-changed`, before anything
//!   is written, when any of those versions differs now; its facts name what changed. A token of another command, or
//!   of other inputs, is refused the same way, rule `gate.token-mismatch`. A commit without a token is judged on the
//!   state as it is. A token is text, not secret, not signed.

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use sqlx::Row;

fn request(inputs: Value, token: Option<&str>) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: token.map(String::from),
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
    let reply = g
        .run(command, &request(inputs, None), Some(key), false)
        .await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn sale(n: i64) -> Value {
    json!({"kind": "quantity", "lines": [
        {"account": "LOC-BUGIS", "sku": "SHOE-38-BLK", "quantity": (-n).to_string()},
        {"account": "BND-CUSTOMERS", "sku": "SHOE-38-BLK", "quantity": n.to_string()}
    ]})
}

/// The tiny shop: five shoes at Bugis, a customer with a phone, and `staff`, who may sell.
async fn shop(g: &Gate) {
    ok(
        g,
        "account.add",
        json!({"code": "LOC-BUGIS", "name": "Bugis", "kind": "quantity"}),
        "a1",
    )
    .await;
    ok(
        g,
        "account.add",
        json!({"code": "BND-SUPPLIERS", "name": "Suppliers", "kind": "boundary"}),
        "a2",
    )
    .await;
    ok(
        g,
        "account.add",
        json!({"code": "BND-CUSTOMERS", "name": "Customers", "kind": "boundary"}),
        "a3",
    )
    .await;
    ok(
        g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38-BLK"}]}),
        "i1",
    )
    .await;
    ok(
        g,
        "journal.post",
        json!({"kind": "quantity", "lines": [
        {"account": "BND-SUPPLIERS", "sku": "SHOE-38-BLK", "quantity": "-5"},
        {"account": "LOC-BUGIS", "sku": "SHOE-38-BLK", "quantity": "5"}]}),
        "r1",
    )
    .await;
    ok(
        g,
        "party.add",
        json!({"code": "P-ALICE", "kind": "person", "name": "Alice Tan", "roles": ["customer"]}),
        "p1",
    )
    .await;
}

async fn events(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

fn conflict(reply: &Reply, rule: &str) {
    let error = reply
        .error_body()
        .unwrap_or_else(|| panic!("a conflict: {reply:?}"));
    assert_eq!(error.code, ErrorCode::Conflict, "{reply:?}");
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some(rule),
        "{reply:?}"
    );
    assert_eq!(reply.exit_code(), 6);
}

#[tokio::test]
async fn a_preview_gives_a_token_and_a_commit_with_it_on_the_same_state_is_done() {
    // GAT-002 again: the commit with the preview's token is the preview
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let preview = g
        .run("journal.post", &request(sale(2), None), None, true)
        .await;
    let token = preview
        .state_token()
        .expect("a preview has a token")
        .to_string();
    let done = g
        .run(
            "journal.post",
            &request(sale(2), Some(&token)),
            Some("s1"),
            false,
        )
        .await;
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(
        done.result_value().unwrap()["balances"],
        preview.result_value().unwrap()["balances"]
    );
}

#[tokio::test]
async fn gat_011_a_stale_token_is_a_conflict_and_nothing_is_written() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let preview = g
        .run("journal.post", &request(sale(2), None), None, true)
        .await;
    let token = preview.state_token().unwrap().to_string();
    // someone else sells one pair from the same place
    ok(&g, "journal.post", sale(1), "other").await;
    let before = events(&db).await;
    let stale = g
        .run(
            "journal.post",
            &request(sale(2), Some(&token)),
            Some("s1"),
            false,
        )
        .await;
    conflict(&stale, "gate.state-changed");
    let facts = serde_json::to_string(&stale.error_body().unwrap().facts).unwrap();
    assert!(
        facts.contains("LOC-BUGIS"),
        "it names what changed: {facts}"
    );
    assert_eq!(events(&db).await, before, "nothing was written");
}

#[tokio::test]
async fn gat_015_a_commit_without_a_token_is_judged_on_the_state_as_it_is() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let _preview = g
        .run("journal.post", &request(sale(5), None), None, true)
        .await;
    ok(&g, "journal.post", sale(1), "other").await;
    // five were there at the preview; four now: refused by the kernel, not by a token
    let now = g
        .run("journal.post", &request(sale(5), None), Some("s1"), false)
        .await;
    assert_eq!(now.exit_code(), 2, "{now:?}");
    // and four, without a token, are sold
    assert!(
        g.run("journal.post", &request(sale(4), None), Some("s2"), false)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn gat_016_the_token_covers_records_too() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let change = json!({"code": "P-ALICE", "phone": "+65 8000 0002"});
    let preview = g
        .run("party.update", &request(change.clone(), None), None, true)
        .await;
    let token = preview.state_token().unwrap().to_string();
    ok(
        &g,
        "party.update",
        json!({"code": "P-ALICE", "email": "alice@example.org"}),
        "other",
    )
    .await;
    let stale = g
        .run(
            "party.update",
            &request(change, Some(&token)),
            Some("u1"),
            false,
        )
        .await;
    conflict(&stale, "gate.state-changed");
}

#[tokio::test]
async fn a_token_belongs_to_its_command_and_its_inputs() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let preview = g
        .run("journal.post", &request(sale(2), None), None, true)
        .await;
    let token = preview.state_token().unwrap().to_string();
    // other inputs: three pairs, with the token of two
    conflict(
        &g.run(
            "journal.post",
            &request(sale(3), Some(&token)),
            Some("s1"),
            false,
        )
        .await,
        "gate.token-mismatch",
    );
    // another command with the same token
    conflict(
        &g.run(
            "party.update",
            &request(json!({"code": "P-ALICE", "phone": "+65 1"}), Some(&token)),
            Some("u1"),
            false,
        )
        .await,
        "gate.token-mismatch",
    );
    // and something that is not a token at all
    let odd = g
        .run(
            "journal.post",
            &request(sale(2), Some("not-a-token")),
            Some("s2"),
            false,
        )
        .await;
    assert_eq!(odd.exit_code(), 4, "{odd:?}");
}

#[tokio::test]
async fn a_token_from_another_actors_preview_is_judged_the_same() {
    // a token is not secret and grants nothing: the commit is authorized as its own actor, the token only compares
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "actor.add",
        json!({"code": "staff", "kind": "person"}),
        "x1",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "staff", "role": "staff"}),
        "x2",
    )
    .await;
    let preview = g
        .run("journal.post", &request(sale(2), None), None, true)
        .await;
    let token = preview.state_token().unwrap().to_string();
    let staff = Principal {
        actor: "staff".into(),
        kind: "person".into(),
        on_behalf_of: None,
    };
    let refused = g
        .run_as(
            &staff,
            "journal.post",
            &request(sale(2), Some(&token)),
            Some("s1"),
            false,
        )
        .await;
    assert_eq!(
        refused.exit_code(),
        5,
        "staff may not post a journal, token or not: {refused:?}"
    );
}

#[tokio::test]
async fn the_versions_are_read_under_the_kernels_locks_until_the_command_ends() {
    // nothing can change between the check of a token and the write: the rows read are locked as the kernel's writers
    // lock them, until the command's transaction ends
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let business: String = sqlx::query_scalar("select id::text from foundation.business")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let mut command = db.app.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(&business)
        .execute(&mut *command)
        .await
        .unwrap();
    let versions: Value = sqlx::query_scalar("select kernel.lock_versions($1)")
        .bind(
            json!({"balances": [{"key": "b", "account": "LOC-BUGIS", "sku": "SHOE-38-BLK"}],
                     "records": [{"key": "p", "kind": "party", "code": "P-ALICE"}]}),
        )
        .fetch_one(&mut *command)
        .await
        .unwrap();
    assert!(
        versions["b"].as_i64() > Some(0),
        "a version of the balance: {versions}"
    );
    assert!(
        versions["p"].as_i64() > Some(0),
        "a version of the record: {versions}"
    );
    let try_lock = |sql: &'static str| {
        let owner = db.owner.clone();
        async move {
            let mut other = owner.begin().await.unwrap();
            let outcome = sqlx::query(sql).execute(&mut *other).await;
            other.rollback().await.ok();
            match outcome {
                Err(sqlx::Error::Database(error)) => error.code().map(|c| c.to_string()),
                _ => None,
            }
        }
    };
    let balance = "select 1 from kernel.balance b join kernel.account a on a.business_id = b.business_id \
                     and a.id = b.account_id where a.code = 'LOC-BUGIS' for update nowait";
    let party = "select 1 from kernel.party where code = 'P-ALICE' for update nowait";
    assert_eq!(
        try_lock(balance).await.as_deref(),
        Some("55P03"),
        "the balance is locked by the command"
    );
    assert_eq!(
        try_lock(party).await.as_deref(),
        Some("55P03"),
        "and the record"
    );
    command.rollback().await.unwrap();
    assert_eq!(try_lock(balance).await, None, "free once the command ends");
}
