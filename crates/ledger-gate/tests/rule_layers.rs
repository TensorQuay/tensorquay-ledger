//! A rule belongs to its layer (milestone M7, task 1a). Written before the code, from
//! `docs/design/m7-shared-services.md`, "Task 1a in detail"; cases RUL-015 to RUL-020 of
//! `docs/design/test-cases/phase-1-first-shop.md`. Found on reading the code for the packs: a rule was replaced and
//! retired by its code alone, so a business could switch off a module or country rule by naming its code.
//!
//! As these tests use it:
//!   A code is in one layer at a time. Setting a rule whose code is live in another layer is refused: forbidden
//!   (exit 5) for the business, invalid for the installer. A rule is retired by its own layer: `rule.retire` retires
//!   business rules only; the installer retires the pack layers' with `control.retire_installed_rule` (owner only).

use ledger_api::{CommandRequest, Reply};
use ledger_gate::{Gate, Principal};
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

/// Money accounts and `mgr`, a manager at the root.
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
}

/// The installer, the database's owner, calling one of its functions for the business.
async fn installer(db: &TestDb, sql: &'static str, argument: Value) -> Result<(), String> {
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
    let done = match &argument {
        Value::String(text) => sqlx::query(sql).bind(text.clone()).execute(&mut *tx).await,
        other => sqlx::query(sql).bind(other.clone()).execute(&mut *tx).await,
    };
    match done {
        Ok(_) => tx.commit().await.map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    }
}

async fn install(db: &TestDb, rule: Value) -> Result<(), String> {
    installer(db, "select control.install_rule($1)", rule).await
}

fn lines_rule(layer: &str, effect: &str, over: i64) -> Value {
    json!({"code": "journal.lines", "layer": layer, "applies_to": "group:journal", "effect": effect,
           "condition": format!("lines.count() > {over}")})
}

/// The live rules of a code: (layer, kind, condition).
async fn live(db: &TestDb, code: &str) -> Vec<(String, String, Option<String>)> {
    sqlx::query("select layer, kind, condition ->> 'text' from control.rule where code = $1 and retired_event_id is null")
        .bind(code)
        .fetch_all(&db.owner)
        .await
        .unwrap()
        .iter()
        .map(|row| (row.get(0), row.get(1), row.get(2)))
        .collect()
}

/// A journal of `pairs` pairs of lines, by the manager.
async fn journal(g: &Gate, pairs: usize, key: &str) -> Reply {
    let mut lines = Vec::new();
    for _ in 0..pairs {
        lines.push(json!({"account": "CASH", "amount_minor": 100, "currency": "SGD"}));
        lines.push(json!({"account": "SALES", "amount_minor": -100, "currency": "SGD"}));
    }
    let manager = Principal {
        actor: "mgr".into(),
        kind: "person".into(),
        on_behalf_of: None,
    };
    g.run_as(
        &manager,
        "journal.post",
        &request(json!({"kind": "money", "lines": lines})),
        Some(key),
        false,
    )
    .await
}

fn the_module_rule_holds(rules: &[(String, String, Option<String>)]) {
    assert_eq!(rules.len(), 1, "{rules:?}");
    assert_eq!(rules[0].0, "module", "{rules:?}");
    assert_eq!(
        rules[0].2.as_deref(),
        Some("lines.count() > 100"),
        "{rules:?}"
    );
}

#[tokio::test]
async fn rul_015_a_business_cannot_replace_a_higher_layer_s_rule() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    install(&db, lines_rule("module", "refuse", 100))
        .await
        .unwrap();
    let reply = run(
        &g,
        "rule.set",
        json!({"code": "journal.lines", "applies_to": "group:journal", "effect": "warn",
        "condition": "lines.count() > 1000"}),
        "r1",
    )
    .await;
    assert_eq!(reply.exit_code(), 5, "{reply:?}");
    let message = reply.error_body().unwrap().message.clone();
    assert!(
        message.contains("journal.lines") && message.contains("module"),
        "{message}"
    );
    the_module_rule_holds(&live(&db, "journal.lines").await);
    let refused = journal(&g, 60, "j1").await;
    assert_eq!(
        refused.exit_code(),
        2,
        "120 lines are still refused: {refused:?}"
    );
    assert_eq!(
        refused.error_body().unwrap().rule.as_ref().unwrap().id,
        "journal.lines"
    );
    db.drop().await;
}

#[tokio::test]
async fn rul_016_a_business_cannot_retire_a_higher_layer_s_rule() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    install(&db, lines_rule("module", "refuse", 100))
        .await
        .unwrap();
    let reply = run(&g, "rule.retire", json!({"code": "journal.lines"}), "r1").await;
    assert_eq!(reply.exit_code(), 5, "{reply:?}");
    let message = reply.error_body().unwrap().message.clone();
    assert!(
        message.contains("journal.lines") && message.contains("module"),
        "{message}"
    );
    the_module_rule_holds(&live(&db, "journal.lines").await);
    assert_eq!(journal(&g, 60, "j1").await.exit_code(), 2);
    db.drop().await;
}

#[tokio::test]
async fn rul_017_the_same_for_a_rule_of_the_threshold_kind() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    install(&db, lines_rule("module", "refuse", 100))
        .await
        .unwrap();
    let reply = run(
        &g,
        "rule.set",
        json!({"code": "journal.lines", "applies_to": "group:journal", "effect": "approval",
        "fact": "amount_minor", "currency": "SGD", "over": "99999999"}),
        "r1",
    )
    .await;
    assert_eq!(reply.exit_code(), 5, "{reply:?}");
    the_module_rule_holds(&live(&db, "journal.lines").await);
    assert_eq!(journal(&g, 60, "j1").await.exit_code(), 2);
    db.drop().await;
}

#[tokio::test]
async fn rul_018_a_layer_replaces_its_own_rule() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    // the business, its own rule: a new version, the old one retired
    for (over, key) in [(500, "r1"), (700, "r2")] {
        ok(
            &g,
            "rule.set",
            json!({"code": "mine.cap", "applies_to": "group:journal", "effect": "warn",
            "condition": format!("lines.count() > {over}")}),
            key,
        )
        .await;
    }
    let mine = live(&db, "mine.cap").await;
    assert_eq!(mine.len(), 1, "{mine:?}");
    assert_eq!(
        (mine[0].0.as_str(), mine[0].2.as_deref()),
        ("business", Some("lines.count() > 700"))
    );
    // the installer, its own layer's rule
    install(&db, lines_rule("module", "refuse", 100))
        .await
        .unwrap();
    install(&db, lines_rule("module", "refuse", 80))
        .await
        .unwrap();
    let rules = live(&db, "journal.lines").await;
    assert_eq!(rules.len(), 1, "{rules:?}");
    assert_eq!(
        (rules[0].0.as_str(), rules[0].2.as_deref()),
        ("module", Some("lines.count() > 80"))
    );
    // and the business retires its own
    ok(&g, "rule.retire", json!({"code": "mine.cap"}), "r3").await;
    assert!(live(&db, "mine.cap").await.is_empty());
    db.drop().await;
}

#[tokio::test]
async fn rul_019_a_code_is_in_one_layer_at_a_time() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "rule.set",
        json!({"code": "mine.limit", "applies_to": "group:journal", "effect": "warn",
        "condition": "lines.count() > 500"}),
        "r1",
    )
    .await;
    // the installer cannot take a code the business's layer holds
    let mut taken = lines_rule("module", "refuse", 100);
    taken["code"] = json!("mine.limit");
    let refused = install(&db, taken).await.unwrap_err();
    assert!(
        refused.contains("mine.limit") && refused.contains("business"),
        "{refused}"
    );
    let mine = live(&db, "mine.limit").await;
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].0, "business");
    // nor a trade rule a country rule's code
    install(&db, lines_rule("country", "refuse", 100))
        .await
        .unwrap();
    let refused = install(&db, lines_rule("trade", "warn", 1000))
        .await
        .unwrap_err();
    assert!(
        refused.contains("journal.lines") && refused.contains("country"),
        "{refused}"
    );
    let rules = live(&db, "journal.lines").await;
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].0, "country");
    // a retired rule of another layer does not hold its code
    ok(&g, "rule.retire", json!({"code": "mine.limit"}), "r2").await;
    let mut free = lines_rule("module", "refuse", 100);
    free["code"] = json!("mine.limit");
    install(&db, free).await.unwrap();
    assert_eq!(live(&db, "mine.limit").await[0].0, "module");
    db.drop().await;
}

#[tokio::test]
async fn rul_020_the_installer_retires_a_rule_of_a_pack_s_layer() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    install(&db, lines_rule("module", "refuse", 100))
        .await
        .unwrap();
    assert_eq!(journal(&g, 60, "j1").await.exit_code(), 2);
    // the service's role cannot call the installer's function
    let denied = sqlx::query("select control.retire_installed_rule('journal.lines')")
        .execute(&db.app)
        .await;
    assert!(
        denied.is_err(),
        "the service role cannot retire a pack's rule"
    );
    installer(
        &db,
        "select control.retire_installed_rule($1)",
        json!("journal.lines"),
    )
    .await
    .unwrap();
    assert!(live(&db, "journal.lines").await.is_empty());
    assert!(
        journal(&g, 60, "j2").await.is_ok(),
        "the rule no longer applies"
    );
    let by: (String, String) = sqlx::query_as(
        "select e.command, a.code from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          where e.command = 'rule.uninstall' order by e.seq desc limit 1",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(by, ("rule.uninstall".to_string(), "owner".to_string()));
    // the installer does not retire a business rule that way
    ok(
        &g,
        "rule.set",
        json!({"code": "mine.cap", "applies_to": "group:journal", "effect": "warn",
        "condition": "lines.count() > 500"}),
        "r1",
    )
    .await;
    let refused = installer(
        &db,
        "select control.retire_installed_rule($1)",
        json!("mine.cap"),
    )
    .await
    .unwrap_err();
    assert!(
        refused.contains("mine.cap") && refused.contains("business"),
        "{refused}"
    );
    db.drop().await;
}
