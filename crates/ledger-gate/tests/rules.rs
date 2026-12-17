//! Tests of rules (milestone M4, task 4: GAT-023, and the edges of the threshold kind). Written before the code, from
//! `docs/design/m4-gate-tql.md`, sections 4.2, 5.3 and 6.1, and decision 0007.
//!
//! As these tests use them:
//!   rule.set {code, applies_to, effect, fact?, currency?, over, roles?, unit?, valid_from?, valid_to?,
//!             expires_after?}  (group configuration)
//!     applies_to: a command (`command:journal.post`), a group (`group:journal`) or `*`. effect: refuse, approval or
//!     warn. fact: amount_minor (with a currency) or quantity; `over` is the bound, whole minor units or a quantity.
//!     The bound is a decimal written as a string, as limits are: whole minor units for an amount.
//!     roles: the rule applies only to actors holding one of them. unit: the rule applies to commands landing in it or
//!     under it. Dates are days of the business's calendar.
//!   rule.retire {code}; rule.list (group master-data-read): each live rule with its words.
//!   Every rule that applies is judged after the plan: the strictest effect wins (refuse, then approval, then warn).
//!   refuse: `refused`, exit 2, rule = the rule's code, layer business, facts {fact, value, over}.
//!   approval: `needs_approval`, exit 3 (task 5 keeps the request; here nothing is written).
//!   warn: done, exit 0, with a warning naming the rule.
//!   A preview answers as the commit would.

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

/// Money accounts, the tree (RETAIL > SHOP-BUGIS; WHOLESALE), and `mgr`, Manager at the root.
async fn shop(g: &Gate) {
    for code in ["CASH", "SALES"] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
    }
    ok(
        g,
        "unit.add",
        json!({"code": "RETAIL", "name": "Retail"}),
        "u1",
    )
    .await;
    ok(
        g,
        "unit.add",
        json!({"code": "SHOP-BUGIS", "name": "Bugis", "under": "RETAIL"}),
        "u2",
    )
    .await;
    ok(
        g,
        "unit.add",
        json!({"code": "WHOLESALE", "name": "Wholesale"}),
        "u3",
    )
    .await;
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
}

fn cash(minor: i64, unit: &str) -> Value {
    json!({"kind": "money", "unit": unit, "lines": [
        {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
    ]})
}

async fn post(g: &Gate, who: &Principal, minor: i64, unit: &str, key: &str) -> Reply {
    g.run_as(
        who,
        "journal.post",
        &request(cash(minor, unit)),
        Some(key),
        false,
    )
    .await
}

fn code_of(reply: &Reply) -> Option<ErrorCode> {
    reply.error_body().map(|e| e.code)
}

#[tokio::test]
async fn a_rule_is_set_listed_in_words_and_retired_by_commands() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "rule.set",
        json!({"code": "journal.limit", "applies_to": "group:journal", "effect": "approval",
        "fact": "amount_minor", "currency": "SGD", "over": "50000", "roles": ["manager"]}),
        "r1",
    )
    .await;
    let listed = g.read("rule.list", &Map::new()).await;
    let text = listed.result_value().unwrap().to_string();
    assert!(
        text.contains("journal.limit") && text.contains("SGD 500.00") && text.contains("manager"),
        "{text}"
    );
    ok(&g, "rule.retire", json!({"code": "journal.limit"}), "r2").await;
    let after = g
        .read("rule.list", &Map::new())
        .await
        .result_value()
        .unwrap()
        .to_string();
    assert!(!after.contains("journal.limit"), "retired: {after}");
    // and nothing it would have held is held now
    assert!(
        post(&g, &person("mgr"), 60_000, "SHOP-BUGIS", "j1")
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_refusal_around_its_bound() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "rule.set",
        json!({"code": "cash.cap", "applies_to": "command:journal.post", "effect": "refuse",
        "fact": "amount_minor", "currency": "SGD", "over": "100000"}),
        "r1",
    )
    .await;
    let owner = person("owner");
    assert!(
        post(&g, &owner, 99_999, "SHOP-BUGIS", "a").await.is_ok(),
        "under"
    );
    assert!(
        post(&g, &owner, 100_000, "SHOP-BUGIS", "b").await.is_ok(),
        "on the bound"
    );
    let over = post(&g, &owner, 100_001, "SHOP-BUGIS", "c").await;
    let error = over
        .error_body()
        .unwrap_or_else(|| panic!("refused: {over:?}"));
    assert_eq!(error.code, ErrorCode::Refused);
    assert_eq!(over.exit_code(), 2);
    let rule = error.rule.as_ref().unwrap();
    assert_eq!(
        (rule.id.as_str(), rule.layer.as_str()),
        ("cash.cap", "business")
    );
    assert_eq!(error.facts.get("over"), Some(&json!("100000")), "{error:?}");
    let written: i64 =
        sqlx::query_scalar("select count(*) from kernel.event where idempotency_key = 'c'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(written, 0, "nothing refused was written");
}

#[tokio::test]
async fn approval_around_its_bound_and_only_for_its_roles() {
    // the fixtures' journal.limit: a manager's money journal over SGD 500.00 needs approval
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "rule.set",
        json!({"code": "journal.limit", "applies_to": "group:journal", "effect": "approval",
        "fact": "amount_minor", "currency": "SGD", "over": "50000", "roles": ["manager"]}),
        "r1",
    )
    .await;
    let mgr = person("mgr");
    assert!(post(&g, &mgr, 49_999, "SHOP-BUGIS", "a").await.is_ok());
    assert!(post(&g, &mgr, 50_000, "SHOP-BUGIS", "b").await.is_ok());
    let held = post(&g, &mgr, 50_001, "SHOP-BUGIS", "c").await;
    assert_eq!(code_of(&held), Some(ErrorCode::NeedsApproval), "{held:?}");
    assert_eq!(held.exit_code(), 3);
    // the owner holds no manager role: the rule does not apply
    assert!(
        post(&g, &person("owner"), 60_000, "SHOP-BUGIS", "d")
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn gat_023_a_warning_is_in_the_reply_and_the_command_is_done() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "rule.set",
        json!({"code": "cash.large", "applies_to": "*", "effect": "warn",
        "fact": "amount_minor", "currency": "SGD", "over": "10000"}),
        "r1",
    )
    .await;
    let done = post(&g, &person("owner"), 15_000, "SHOP-BUGIS", "a").await;
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(done.exit_code(), 0);
    let warnings = serde_json::to_string(&done.warnings()).unwrap();
    assert!(warnings.contains("cash.large"), "{warnings}");
    let quiet = post(&g, &person("owner"), 5_000, "SHOP-BUGIS", "b").await;
    assert!(
        quiet.warnings().is_empty(),
        "under its bound, no warning: {quiet:?}"
    );
}

#[tokio::test]
async fn a_rule_has_its_unit_and_its_dates() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "rule.set",
        json!({"code": "bugis.cap", "applies_to": "group:journal", "effect": "refuse",
        "fact": "amount_minor", "currency": "SGD", "over": "10000", "unit": "RETAIL"}),
        "r1",
    )
    .await;
    let owner = person("owner");
    assert_eq!(
        post(&g, &owner, 20_000, "SHOP-BUGIS", "a")
            .await
            .exit_code(),
        2,
        "under RETAIL"
    );
    assert!(
        post(&g, &owner, 20_000, "WHOLESALE", "b").await.is_ok(),
        "not under RETAIL"
    );
    let tomorrow: String =
        sqlx::query_scalar("select ((now() at time zone 'Asia/Singapore')::date + 1)::text")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    ok(
        &g,
        "rule.set",
        json!({"code": "later.cap", "applies_to": "group:journal", "effect": "refuse",
        "fact": "amount_minor", "currency": "SGD", "over": "10000", "valid_from": tomorrow}),
        "r2",
    )
    .await;
    assert!(
        post(&g, &owner, 20_000, "WHOLESALE", "c").await.is_ok(),
        "from tomorrow: not today"
    );
}

#[tokio::test]
async fn the_strictest_effect_wins_and_a_preview_answers_as_the_commit_would() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "rule.set",
        json!({"code": "w", "applies_to": "*", "effect": "warn", "fact": "amount_minor",
        "currency": "SGD", "over": "100"}),
        "r1",
    )
    .await;
    ok(
        &g,
        "rule.set",
        json!({"code": "a", "applies_to": "*", "effect": "approval", "fact": "amount_minor",
        "currency": "SGD", "over": "1000"}),
        "r2",
    )
    .await;
    ok(
        &g,
        "rule.set",
        json!({"code": "r", "applies_to": "*", "effect": "refuse", "fact": "amount_minor",
        "currency": "SGD", "over": "10000"}),
        "r3",
    )
    .await;
    let owner = person("owner");
    assert_eq!(
        post(&g, &owner, 500, "SHOP-BUGIS", "x1").await.exit_code(),
        0,
        "warn only"
    );
    assert_eq!(
        post(&g, &owner, 5_000, "SHOP-BUGIS", "x2")
            .await
            .exit_code(),
        3,
        "approval over warn"
    );
    assert_eq!(
        post(&g, &owner, 50_000, "SHOP-BUGIS", "x3")
            .await
            .exit_code(),
        2,
        "refuse over all"
    );
    let preview = g
        .run_as(
            &owner,
            "journal.post",
            &request(cash(50_000, "SHOP-BUGIS")),
            None,
            true,
        )
        .await;
    assert_eq!(
        preview.exit_code(),
        2,
        "a preview answers as the commit would: {preview:?}"
    );
}

#[tokio::test]
async fn setting_a_rule_is_configuration_and_its_inputs_are_checked() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "actor.add",
        json!({"code": "staff", "kind": "person"}),
        "s1",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "staff", "role": "staff", "units": ["ROOT"]}),
        "s2",
    )
    .await;
    let by_staff = g
        .run_as(
            &person("staff"),
            "rule.set",
            &request(json!({"code": "x", "applies_to": "*", "effect": "warn",
            "fact": "quantity", "over": "1"})),
            Some("s3"),
            false,
        )
        .await;
    assert_eq!(by_staff.exit_code(), 5, "{by_staff:?}");
    for (key, bad) in [
        (
            "b1",
            json!({"code": "x", "applies_to": "*", "effect": "explode", "fact": "quantity", "over": "1"}),
        ),
        (
            "b2",
            json!({"code": "x", "applies_to": "*", "effect": "warn", "fact": "colour", "over": "1"}),
        ),
        (
            "b3",
            json!({"code": "x", "applies_to": "*", "effect": "warn", "fact": "amount_minor", "over": "1"}),
        ),
        (
            "b4",
            json!({"code": "x", "applies_to": "command:no.such", "effect": "warn", "fact": "quantity", "over": "1"}),
        ),
    ] {
        let refused = g
            .run("rule.set", &request(bad.clone()), Some(key), false)
            .await;
        assert_eq!(refused.exit_code(), 4, "{bad}: {refused:?}");
    }
}

#[tokio::test]
async fn a_rule_in_one_currency_does_not_judge_another() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "rule.set",
        json!({"code": "usd.cap", "applies_to": "*", "effect": "refuse",
        "fact": "amount_minor", "currency": "USD", "over": "100"}),
        "r1",
    )
    .await;
    assert!(
        post(&g, &person("owner"), 50_000, "SHOP-BUGIS", "a")
            .await
            .is_ok(),
        "SGD 500.00 is not over USD 1.00: other money"
    );
}
