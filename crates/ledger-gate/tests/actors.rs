//! Tests of actors and credentials (milestone M3, task 3: cases ACC-003, ACC-009, ACC-022, ACC-023, ACC-024), through
//! the gate. Written before the code, from `docs/design/m3-access-structure.md`.
//!
//! As these tests use them:
//!   actor.add        {code, kind (person or agent), display_name?, for?}   an agent works for one active person
//!   actor.disable    {actor}                       the built-in owner and job cannot be disabled
//!   credential.issue {actor, label?, expires_at?}   the reply shows the credential `tqk1_<id>_<secret>` once; the event,
//!                                                    a replay and a preview never hold it
//!   credential.revoke {credential}                  by its id
//!   Gate::authenticate(bearer) -> Principal         the actor comes from the credential only; every failure is the
//!                                                    same "not permitted", with no rule and no facts, and is logged
//!   Gate::run_as(principal, command, ..)            the event names the actor who signed in

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::Gate;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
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

async fn run(g: &Gate, command: &str, inputs: Value, key: &str) -> Reply {
    g.run(command, &request(inputs), Some(key), false).await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn code_of(reply: &Reply) -> ErrorCode {
    reply
        .error_body()
        .unwrap_or_else(|| panic!("an error: {reply:?}"))
        .code
}

/// The shop's people: `staff`, a person, and `agent-a`, an agent working for `staff`.
async fn people(g: &Gate) {
    ok(
        g,
        "actor.add",
        json!({"code": "staff", "kind": "person", "display_name": "Shop staff"}),
        "a1",
    )
    .await;
    ok(
        g,
        "actor.add",
        json!({"code": "agent-a", "kind": "agent", "for": "staff"}),
        "a2",
    )
    .await;
}

async fn issue(g: &Gate, actor: &str, key: &str) -> (String, String) {
    let issued = ok(
        g,
        "credential.issue",
        json!({"actor": actor, "label": "test"}),
        key,
    )
    .await;
    let token = issued["credential"]
        .as_str()
        .unwrap_or_else(|| panic!("{issued}"))
        .to_string();
    let id = issued["credential_id"]
        .as_str()
        .unwrap_or_else(|| panic!("{issued}"))
        .to_string();
    (token, id)
}

/// The refusal every failed sign-in gets: the same words, no rule, no facts.
fn denied(outcome: Result<ledger_control::Principal, ledger_api::ErrorBody>) -> String {
    let error = outcome.expect_err("refused");
    assert_eq!(error.code, ErrorCode::Forbidden, "{error:?}");
    assert!(error.rule.is_none(), "no rule: {error:?}");
    assert!(error.facts.is_empty(), "no facts: {error:?}");
    error.message
}

#[tokio::test]
async fn actors_are_added_and_an_agent_works_for_one_person() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    people(&g).await;
    assert_eq!(
        code_of(
            &run(
                &g,
                "actor.add",
                json!({"code": "agent-b", "kind": "agent"}),
                "b1"
            )
            .await
        ),
        ErrorCode::Invalid
    );
    assert_eq!(
        code_of(
            &run(
                &g,
                "actor.add",
                json!({"code": "agent-c", "kind": "agent", "for": "agent-a"}),
                "b2"
            )
            .await
        ),
        ErrorCode::Invalid
    );
    assert_eq!(
        code_of(
            &run(
                &g,
                "actor.add",
                json!({"code": "mei", "kind": "person", "for": "staff"}),
                "b3"
            )
            .await
        ),
        ErrorCode::Invalid
    );
    assert_eq!(
        code_of(
            &run(
                &g,
                "actor.add",
                json!({"code": "robot", "kind": "job"}),
                "b4"
            )
            .await
        ),
        ErrorCode::Invalid
    );
    let again = run(
        &g,
        "actor.add",
        json!({"code": "staff", "kind": "person"}),
        "b5",
    )
    .await;
    assert_eq!(
        again.error_body().unwrap().rule.as_ref().unwrap().id,
        "record.code-unique",
        "{again:?}"
    );
    // the built-in actors stay
    for built_in in ["owner", "job"] {
        let disabled = run(
            &g,
            "actor.disable",
            json!({"actor": built_in}),
            &format!("off-{built_in}"),
        )
        .await;
        assert_eq!(
            disabled.error_body().unwrap().rule.as_ref().unwrap().id,
            "actor.built-in",
            "{disabled:?}"
        );
    }
    assert_eq!(
        code_of(&run(&g, "credential.issue", json!({"actor": "job"}), "job-key").await),
        ErrorCode::Invalid
    );
}

#[tokio::test]
async fn a_credential_is_shown_once_and_never_kept() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    people(&g).await;
    let (token, _) = issue(&g, "staff", "issue").await;
    assert!(
        token.starts_with("tqk1_") && token.len() == 5 + 32 + 1 + 64,
        "{token}"
    );
    let secret = &token[token.len() - 64..];
    let kept: String = sqlx::query_scalar(
        "select inputs::text || result::text from kernel.event where command = 'credential.issue'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(
        !kept.contains(secret),
        "the event never holds the secret: {kept}"
    );
    let replay = run(
        &g,
        "credential.issue",
        json!({"actor": "staff", "label": "test"}),
        "issue",
    )
    .await;
    assert!(replay.is_replayed(), "{replay:?}");
    assert!(
        replay.result_value().unwrap().get("credential").is_none(),
        "a replay shows no credential: {replay:?}"
    );
    let preview = g
        .run(
            "credential.issue",
            &request(json!({"actor": "staff"})),
            None,
            true,
        )
        .await;
    assert!(
        preview.result_value().unwrap().get("credential").is_none(),
        "a preview shows none: {preview:?}"
    );
    // the service role cannot read what a secret becomes
    let digest = sqlx::query("select secret_digest from foundation.credential")
        .fetch_all(&db.app)
        .await;
    assert!(
        digest.is_err(),
        "the digest is not readable by the service role"
    );

    let principal = g
        .authenticate(Some(&token))
        .await
        .expect("the credential signs in");
    assert_eq!(
        (principal.actor.as_str(), principal.kind.as_str()),
        ("staff", "person")
    );
}

#[tokio::test]
async fn acc_003_an_expired_or_revoked_credential_is_refused() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    people(&g).await;
    let (expiring, expiring_id) = issue(&g, "staff", "c1").await;
    let (revoked, revoked_id) = issue(&g, "staff", "c2").await;
    assert!(
        g.authenticate(Some(&expiring)).await.is_ok()
            && g.authenticate(Some(&revoked)).await.is_ok()
    );
    sqlx::query("update foundation.credential set expires_at = now() - interval '1 second' where id = $1::uuid")
        .bind(&expiring_id)
        .execute(&db.owner)
        .await
        .unwrap();
    ok(
        &g,
        "credential.revoke",
        json!({"credential": revoked_id}),
        "revoke",
    )
    .await;
    let first = denied(g.authenticate(Some(&expiring)).await);
    let second = denied(g.authenticate(Some(&revoked)).await);
    assert_eq!(first, second, "every refusal says the same");
}

#[tokio::test]
async fn acc_009_no_credential_or_nonsense_is_refused_alike() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    people(&g).await;
    let (token, _) = issue(&g, "staff", "c1").await;
    let forged = format!("{}{}", &token[..token.len() - 64], "0".repeat(64));
    let mut said = Vec::new();
    for bearer in [
        None,
        Some(""),
        Some("nonsense"),
        Some("tqk1_zz_zz"),
        Some(forged.as_str()),
    ] {
        said.push(denied(g.authenticate(bearer).await));
    }
    said.dedup();
    assert_eq!(
        said,
        ["not permitted"],
        "the same words each time, with no hint why"
    );
}

#[tokio::test]
async fn acc_022_failed_sign_ins_are_logged() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    for bearer in [
        "nonsense",
        "tqk1_00000000000000000000000000000000_00",
        "still wrong",
    ] {
        denied(g.authenticate(Some(bearer)).await);
    }
    let logged: i64 =
        sqlx::query_scalar("select count(*) from control.access_log where what = 'sign-in-failed'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(logged, 3);
    // the log keeps no secret: only what the attempt named, and when
    let subjects: Vec<String> =
        sqlx::query_scalar("select coalesce(subject, '') from control.access_log")
            .fetch_all(&db.owner)
            .await
            .unwrap();
    assert!(
        subjects
            .iter()
            .all(|subject| !subject.contains("still wrong")),
        "{subjects:?}"
    );
}

#[tokio::test]
async fn acc_023_a_disabled_actor_is_refused_and_keeps_its_history() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    people(&g).await;
    let (token, _) = issue(&g, "staff", "c1").await;
    // since task 4 an actor does only what a role allows: staff is given one that adds accounts
    ok(
        &g,
        "role.grant",
        json!({"actor": "staff", "role": "manager"}),
        "grant",
    )
    .await;
    let staff = g.authenticate(Some(&token)).await.unwrap();
    let done = g
        .run_as(
            &staff,
            "account.add",
            &request(json!({"code": "CASH", "name": "Cash", "kind": "money", "currency": "SGD"})),
            Some("by-staff"),
            false,
        )
        .await;
    assert!(done.is_ok(), "{done:?}");
    let by: String = sqlx::query_scalar(
        "select a.code from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          where e.idempotency_key = 'by-staff'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(by, "staff", "the event names the actor who signed in");
    ok(&g, "actor.disable", json!({"actor": "staff"}), "disable").await;
    denied(g.authenticate(Some(&token)).await);
    let still: String = sqlx::query_scalar(
        "select a.code from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          where e.idempotency_key = 'by-staff'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(still, "staff", "earlier events still name it");
}

#[tokio::test]
async fn acc_024_an_agent_whose_person_is_disabled_is_refused() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    people(&g).await;
    let (token, _) = issue(&g, "agent-a", "c1").await;
    let agent = g
        .authenticate(Some(&token))
        .await
        .expect("the agent signs in");
    assert_eq!(agent.on_behalf_of.as_deref(), Some("staff"), "{agent:?}");
    ok(&g, "actor.disable", json!({"actor": "staff"}), "disable").await;
    denied(g.authenticate(Some(&token)).await);
}

#[tokio::test]
async fn every_change_to_actors_and_credentials_raises_the_access_epoch() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let epoch = || async {
        sqlx::query_scalar::<_, i64>("select value from foundation.access_epoch")
            .fetch_one(&db.owner)
            .await
            .unwrap()
    };
    let mut seen = vec![epoch().await];
    ok(
        &g,
        "actor.add",
        json!({"code": "staff", "kind": "person"}),
        "e1",
    )
    .await;
    seen.push(epoch().await);
    let (_, id) = issue(&g, "staff", "e2").await;
    seen.push(epoch().await);
    ok(&g, "credential.revoke", json!({"credential": id}), "e3").await;
    seen.push(epoch().await);
    ok(&g, "actor.disable", json!({"actor": "staff"}), "e4").await;
    seen.push(epoch().await);
    assert!(seen.windows(2).all(|pair| pair[0] < pair[1]), "{seen:?}");
}
