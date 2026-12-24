//! Tests of rules of the expression kind (milestone M5, task 6: cases RUL-001 to RUL-009, RUL-011 to RUL-013), through
//! the gate. Written before the code, from "Task 6 in detail" in `docs/design/m5-dictionary-rules-calculations.md`.
//!
//! As these tests use them:
//!   rule.set {code, applies_to, effect, condition, currency?, roles?, unit?, valid_from?, valid_to?}
//!     condition: an expression over the facts of what the rule applies to, true or false; currency types `amount`.
//!   rule.check (read) {applies_to, condition, currency?}: {type, words, facts} or the error with its place.
//!   control.install_rule(rule) (the database's owner only): a rule of the module, country or trade layer.
//!   A refusal: exit 2, rule = the first refusing rule (the stricter layer first), message = every refusing rule's
//!   words, facts = {rules: [...], each with code, layer, words, facts (the values read), satisfy}.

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

fn person(code: &str) -> Principal {
    Principal {
        actor: code.into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn run_as(g: &Gate, who: &Principal, command: &str, inputs: Value, key: &str) -> Reply {
    g.run_as(who, command, &request(inputs), Some(key), false)
        .await
}

/// Money accounts, the units of the shop world, and `mgr`, a manager at the root.
async fn shop(g: &Gate) {
    for code in ["CASH", "SALES"] {
        ok(
            g,
            "account.add",
            json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}),
            code,
        )
        .await;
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

/// A cash sale of `minor` cents, in `unit`, on `day` (the business's own day) when given.
fn cash(minor: i64, unit: &str, day: Option<&str>) -> Value {
    let mut journal = json!({"kind": "money", "unit": unit, "lines": [
        {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
    ]});
    if let Some(day) = day {
        journal["effective_at"] = json!(format!("{day}T10:00:00+08:00"));
    }
    journal
}

async fn journal(g: &Gate, minor: i64, unit: &str, day: Option<&str>, key: &str) -> Reply {
    run_as(
        g,
        &person("mgr"),
        "journal.post",
        cash(minor, unit, day),
        key,
    )
    .await
}

fn rule(code: &str, effect: &str, condition: &str) -> Value {
    json!({"code": code, "applies_to": "group:journal", "effect": effect, "condition": condition, "currency": "SGD"})
}

async fn set(g: &Gate, mut inputs: Value, extra: Value, key: &str) {
    for (name, value) in extra.as_object().cloned().unwrap_or_default() {
        inputs[name] = value;
    }
    ok(g, "rule.set", inputs, key).await;
}

/// A rule of another layer, written by the installer at set-up: the database's owner.
async fn install(db: &TestDb, rule: Value) {
    let business: String = sqlx::query_scalar("select id::text from foundation.business limit 1")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let mut tx = db.owner.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(&business)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("select control.install_rule($1)")
        .bind(&rule)
        .execute(&mut *tx)
        .await
        .unwrap_or_else(|error| panic!("install {rule}: {error}"));
    tx.commit().await.unwrap();
}

fn refused(reply: &Reply) -> &ledger_api::ErrorBody {
    let error = reply
        .error_body()
        .unwrap_or_else(|| panic!("refused: {reply:?}"));
    assert_eq!(error.code, ErrorCode::Refused, "{reply:?}");
    error
}

// ---------------------------------------------------------------- RUL-001, 002, 005, 007, 008: amounts, dates, units

#[tokio::test]
async fn rul_001_around_a_limit() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    set(
        &g,
        rule("journal.limit", "approval", "amount > 500.00"),
        json!({"roles": ["manager"]}),
        "r1",
    )
    .await;
    for (minor, exit) in [(49_999, 0), (50_000, 0), (50_001, 3)] {
        let reply = journal(&g, minor, "SHOP-BUGIS", None, &format!("j{minor}")).await;
        assert_eq!(reply.exit_code(), exit, "{minor}: {reply:?}");
    }
}

#[tokio::test]
async fn rul_002_a_rule_changes_on_a_date() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    set(
        &g,
        rule("journal.limit.nov", "approval", "amount > 500.00"),
        json!({"valid_to": "2026-11-30"}),
        "r1",
    )
    .await;
    set(
        &g,
        rule("journal.limit.dec", "approval", "amount > 300.00"),
        json!({"valid_from": "2026-12-01"}),
        "r2",
    )
    .await;
    let before = journal(&g, 40_000, "SHOP-BUGIS", Some("2026-11-30"), "j1").await;
    assert_eq!(before.exit_code(), 0, "{before:?}");
    let after = journal(&g, 40_000, "SHOP-BUGIS", Some("2026-12-01"), "j2").await;
    assert_eq!(after.exit_code(), 3, "{after:?}");
}

#[tokio::test]
async fn rul_005_a_rule_at_a_unit_and_below() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    set(
        &g,
        rule("bugis.limit", "approval", "amount > 100.00"),
        json!({"unit": "SHOP-BUGIS"}),
        "r1",
    )
    .await;
    assert_eq!(
        journal(&g, 20_000, "SHOP-BUGIS", None, "j1")
            .await
            .exit_code(),
        3
    );
    assert_eq!(
        journal(&g, 20_000, "WHOLESALE", None, "j2")
            .await
            .exit_code(),
        0
    );
}

#[tokio::test]
async fn rul_007_a_rule_ended_on_a_date() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    set(
        &g,
        rule("journal.limit", "approval", "amount > 500.00"),
        json!({"valid_to": "2026-11-30"}),
        "r1",
    )
    .await;
    assert_eq!(
        journal(&g, 60_000, "SHOP-BUGIS", Some("2026-11-30"), "j1")
            .await
            .exit_code(),
        3
    );
    assert_eq!(
        journal(&g, 60_000, "SHOP-BUGIS", Some("2026-12-01"), "j2")
            .await
            .exit_code(),
        0
    );
}

#[tokio::test]
async fn rul_008_a_rule_not_yet_in_force() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    set(
        &g,
        rule("journal.limit", "approval", "amount > 500.00"),
        json!({"valid_from": "2083-01-01"}),
        "r1",
    )
    .await;
    assert_eq!(
        journal(&g, 60_000, "SHOP-BUGIS", Some("2026-12-10"), "j1")
            .await
            .exit_code(),
        0
    );
    assert_eq!(
        journal(&g, 60_000, "SHOP-BUGIS", Some("2083-01-05"), "j2")
            .await
            .exit_code(),
        3
    );
}

// ---------------------------------------------------------------- RUL-003, 004, 009: the strictest, layers

#[tokio::test]
async fn rul_003_the_strictest_effect_wins() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    set(
        &g,
        rule("j.warn", "warn", "amount > 10.00"),
        json!({}),
        "r1",
    )
    .await;
    set(
        &g,
        rule("j.hold", "approval", "amount > 20.00"),
        json!({}),
        "r2",
    )
    .await;
    set(
        &g,
        rule("j.refuse", "refuse", "amount > 30.00"),
        json!({}),
        "r3",
    )
    .await;
    let reply = journal(&g, 5_000, "SHOP-BUGIS", None, "j1").await;
    assert_eq!(reply.exit_code(), 2, "{reply:?}");
    assert_eq!(
        refused(&reply).rule.as_ref().map(|r| r.id.as_str()),
        Some("j.refuse")
    );
    // and approval over warn
    let reply = journal(&g, 2_500, "SHOP-BUGIS", None, "j2").await;
    assert_eq!(reply.exit_code(), 3, "{reply:?}");
}

#[tokio::test]
async fn rul_004_a_lower_layer_cannot_loosen_a_higher() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    install(
        &db,
        json!({"code": "journal.lines", "layer": "module", "applies_to": "group:journal", "effect": "refuse",
               "condition": "lines.count() > 100"}),
    )
    .await;
    set(
        &g,
        json!({"code": "journal.many-lines", "applies_to": "group:journal", "effect": "warn",
               "condition": "lines.count() > 50"}),
        json!({}),
        "r1",
    )
    .await;
    let mut lines = Vec::new();
    for _ in 0..60 {
        lines.push(json!({"account": "CASH", "amount_minor": 100, "currency": "SGD"}));
        lines.push(json!({"account": "SALES", "amount_minor": -100, "currency": "SGD"}));
    }
    let reply = run_as(
        &g,
        &person("mgr"),
        "journal.post",
        json!({"kind": "money", "unit": "SHOP-BUGIS", "lines": lines}),
        "j1",
    )
    .await;
    assert_eq!(reply.exit_code(), 2, "{reply:?}");
    let error = refused(&reply);
    let named = error.rule.as_ref().unwrap();
    assert_eq!(
        (named.id.as_str(), named.layer.as_str()),
        ("journal.lines", "module")
    );
    // the business writes business rules only
    let reply = g
        .run(
            "rule.set",
            &request(
                json!({"code": "journal.mine", "applies_to": "group:journal", "effect": "refuse",
                            "condition": "lines.count() > 10", "layer": "module"}),
            ),
            Some("r2"),
            false,
        )
        .await;
    assert_eq!(reply.exit_code(), 5, "{reply:?}");
}

#[tokio::test]
async fn rul_009_every_refusing_rule_is_named_the_stricter_layer_first() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    set(
        &g,
        rule("journal.cap", "refuse", "amount > 500.00"),
        json!({}),
        "r1",
    )
    .await;
    install(
        &db,
        json!({"code": "trade.cap", "layer": "trade", "applies_to": "group:journal", "effect": "refuse",
               "condition": "amount > 400.00", "currency": "SGD"}),
    )
    .await;
    let reply = journal(&g, 60_000, "SHOP-BUGIS", None, "j1").await;
    let error = refused(&reply);
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some("trade.cap")
    );
    let rules: Vec<&str> = error.facts["rules"]
        .as_array()
        .unwrap_or_else(|| panic!("{error:?}"))
        .iter()
        .map(|r| r["code"].as_str().unwrap())
        .collect();
    assert_eq!(rules, ["trade.cap", "journal.cap"]);
    assert!(
        error.message.contains("trade.cap") && error.message.contains("journal.cap"),
        "{}",
        error.message
    );
}

// ---------------------------------------------------------------- RUL-006: a refusal explains itself

#[tokio::test]
async fn rul_006_a_refusal_explains_itself() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    set(
        &g,
        rule("journal.cap", "refuse", "amount > 500.00"),
        json!({}),
        "r1",
    )
    .await;
    let reply = journal(&g, 60_000, "SHOP-BUGIS", None, "j1").await;
    let error = refused(&reply);
    let named = error.rule.as_ref().unwrap();
    assert_eq!(
        (named.id.as_str(), named.layer.as_str()),
        ("journal.cap", "business")
    );
    assert!(
        error.message.contains("the amount is over SGD 500.00"),
        "{}",
        error.message
    );
    let first = &error.facts["rules"][0];
    assert_eq!(first["facts"]["amount"], json!("SGD 600.00"), "{error:?}");
    assert_eq!(
        first["satisfy"],
        json!("the amount would have to be at most SGD 500.00"),
        "{error:?}"
    );
}

// ---------------------------------------------------------------- RUL-011: a rule that cannot be evaluated

#[tokio::test]
async fn rul_011_a_rule_that_cannot_be_evaluated_never_allows() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    // a money journal has no quantity: a division by it cannot be evaluated
    set(
        &g,
        rule("journal.per-unit", "warn", "amount / quantity > 1.00"),
        json!({}),
        "r1",
    )
    .await;
    let reply = journal(&g, 1_000, "SHOP-BUGIS", None, "j1").await;
    assert_eq!(reply.exit_code(), 2, "{reply:?}");
    let error = refused(&reply);
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some("journal.per-unit")
    );
    assert!(
        error.message.contains("division by zero"),
        "{}",
        error.message
    );
}

// ---------------------------------------------------------------- RUL-012, RUL-013

#[tokio::test]
async fn rul_012_a_change_to_a_bank_field_needs_approval() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "party.add",
        json!({"code": "P-ALICE", "kind": "person", "name": "Alice Tan", "roles": ["customer"]}),
        "p1",
    )
    .await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "bank_account", "data_type": "text", "field_class": "bank"}),
        "f1",
    )
    .await;
    ok(
        &g,
        "rule.set",
        json!({"code": "party.bank-change", "applies_to": "command:party.update", "effect": "approval",
               "condition": "changed.any(f, f.class == \"bank\")", "roles": ["manager"]}),
        "r1",
    )
    .await;
    let held = run_as(
        &g,
        &person("mgr"),
        "party.update",
        json!({"code": "P-ALICE", "bank_account": "SG-DBS-0001"}),
        "pu1",
    )
    .await;
    assert_eq!(held.exit_code(), 3, "{held:?}");
    let done = run_as(
        &g,
        &person("mgr"),
        "party.update",
        json!({"code": "P-ALICE", "phone": "+65 9000 0000"}),
        "pu2",
    )
    .await;
    assert_eq!(done.exit_code(), 0, "{done:?}");
}

#[tokio::test]
async fn rul_013_an_agent_that_may_only_propose_has_its_rule_held() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "actor.add",
        json!({"code": "agent-b", "kind": "agent", "for": "mgr"}),
        "a2",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "agent-b", "role": "back-office-agent", "units": ["ROOT"]}),
        "g2",
    )
    .await;
    for (role, key) in [("manager", "s1"), ("back-office-agent", "s2")] {
        ok(
            &g,
            "permission.set",
            json!({"role": role, "resource": "group:configuration", "scope": "unit", "propose": true}),
            key,
        )
        .await;
    }
    let agent = Principal {
        actor: "agent-b".into(),
        kind: "agent".into(),
        on_behalf_of: Some("mgr".into()),
    };
    let proposed = run_as(
        &g,
        &agent,
        "rule.set",
        rule("journal.limit", "approval", "amount > 500.00"),
        "p1",
    )
    .await;
    assert_eq!(proposed.exit_code(), 3, "{proposed:?}");
}

// ---------------------------------------------------------------- saving a condition

#[tokio::test]
async fn a_condition_that_does_not_check_is_refused_when_saved_with_its_place() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    for (condition, words) in [
        (r#"amount > "500""#, vec!["line 1, column 1", "text"]),
        ("amout > 5", vec!["`amout`", "amount"]),
        ("amount", vec!["true or false"]),
        ("amount > 500.00 &&", vec!["line 1, column"]),
    ] {
        let reply = g
            .run(
                "rule.set",
                &request(rule("journal.x", "warn", condition)),
                Some(condition),
                false,
            )
            .await;
        assert_eq!(reply.exit_code(), 4, "{condition}: {reply:?}");
        let message = &reply.error_body().unwrap().message;
        for word in words {
            assert!(
                message.contains(word),
                "{condition}: {message} lacks {word:?}"
            );
        }
    }
}

#[tokio::test]
async fn a_rule_for_a_group_or_every_command_reads_only_what_each_gives() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    for (applies_to, condition) in [
        ("group:master-data", "changed.any(f, f.class == \"bank\")"),
        ("*", "amount > 1.00"),
    ] {
        let reply = g
            .run(
                "rule.set",
                &request(
                    json!({"code": "x.y", "applies_to": applies_to, "effect": "warn",
                                "condition": condition, "currency": "SGD"}),
                ),
                Some(applies_to),
                false,
            )
            .await;
        assert_eq!(reply.exit_code(), 4, "{applies_to}: {reply:?}");
    }
    // the facts every command gives are there for every command
    ok(
        &g,
        "rule.set",
        json!({"code": "everything.by-agents", "applies_to": "*", "effect": "warn",
               "condition": "actor.kind == \"agent\""}),
        "ok",
    )
    .await;
}

#[tokio::test]
async fn rule_check_words_a_condition_without_saving_it() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let mut inputs = Map::new();
    inputs.insert("applies_to".into(), json!("group:journal"));
    inputs.insert("condition".into(), json!("amount > 500.00"));
    inputs.insert("currency".into(), json!("SGD"));
    let reply = g.read("rule.check", &inputs).await;
    assert!(reply.is_ok(), "{reply:?}");
    let checked = reply.result_value().unwrap().clone();
    assert_eq!(
        checked["words"],
        json!("the amount is over SGD 500.00"),
        "{checked}"
    );
    assert_eq!(checked["type"], json!("true or false"), "{checked}");
    assert_eq!(checked["facts"], json!(["amount"]), "{checked}");
    let listed = g.read("rule.list", &Map::new()).await;
    assert!(
        !listed
            .result_value()
            .unwrap()
            .to_string()
            .contains("500.00"),
        "nothing saved"
    );
    inputs.insert("condition".into(), json!("amount >"));
    let reply = g.read("rule.check", &inputs).await;
    assert_eq!(reply.exit_code(), 4, "{reply:?}");
    assert!(
        reply.error_body().unwrap().message.contains("column"),
        "{reply:?}"
    );
}

/// What a rule does, worked out from its condition, is English where a pack or a business gave no sentence (M8).
#[tokio::test]
async fn a_condition_about_today_and_one_that_always_holds_read_as_english() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    for (condition, words) in [
        ("date < today", "the day is before today"),
        ("true", "always"),
    ] {
        let mut inputs = Map::new();
        inputs.insert("applies_to".into(), json!("group:journal"));
        inputs.insert("condition".into(), json!(condition));
        let reply = g.read("rule.check", &inputs).await;
        assert_eq!(reply.result_value().unwrap()["words"], words, "{reply:?}");
    }
}
