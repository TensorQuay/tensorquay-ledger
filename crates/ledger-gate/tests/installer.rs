//! The installer's gate (milestone M7, task 2; decision 0012). Written before the code, from
//! `docs/design/m7-shared-services.md`, "Task 2 in detail".
//!
//! As these tests use it:
//!   `Gate::open_as_installer(pool)` opens the gate over a connection that may call the installer's functions: the
//!   schema's owner. A principal of the kind `installer` has leave for every command there, and nowhere else. The
//!   installer's commands (`pack.begin`, `pack.finish`, `rule.install`) are refused to anyone else, rule
//!   `installer.only`. A command the installer runs with a source of the kind `pack` records its object.

use ledger_api::{CommandRequest, Reply, Source};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use sqlx::Row;

fn request(inputs: Value, source: Option<&str>) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: source.map(|reference| Source {
            kind: "pack".into(),
            reference: reference.into(),
        }),
        state_token: None,
    }
}

async fn business(db: &TestDb) {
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
}

fn installer() -> Principal {
    Principal::built_in("installer")
}

async fn as_installer(
    g: &Gate,
    command: &str,
    inputs: Value,
    source: Option<&str>,
    key: &str,
) -> Reply {
    g.run_as(
        &installer(),
        command,
        &request(inputs, source),
        Some(key),
        false,
    )
    .await
}

fn begin() -> Value {
    json!({"code": "ref-x", "kind": "domain", "version": "1.0", "digest": "ab".repeat(64)})
}

#[tokio::test]
async fn the_service_s_gate_refuses_the_installer_and_its_commands() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let service = Gate::open(db.app.clone()).await.unwrap();
    // the installer's commands, to the owner
    for (command, inputs) in [
        ("pack.begin", begin()),
        ("pack.finish", json!({"code": "ref-x"})),
        ("pack.retire", json!({"code": "ref-x"})),
        (
            "pack.release",
            json!({"code": "ref-x", "kind": "account", "object": "CASH"}),
        ),
        ("rule.uninstall", json!({"code": "x.rule"})),
        (
            "rule.install",
            json!({"code": "x.rule", "layer": "module", "applies_to": "group:journal", "effect": "warn",
                                "condition": "lines.count() > 1"}),
        ),
    ] {
        let reply = service
            .run(command, &request(inputs, None), Some(command), false)
            .await;
        assert_eq!(reply.exit_code(), 5, "{command}: {reply:?}");
        assert_eq!(
            reply.error_body().unwrap().rule.as_ref().unwrap().id,
            "installer.only"
        );
    }
    // a principal of the kind installer, on the service's gate: no leave for anything
    let reply = as_installer(
        &service,
        "account.add",
        json!({"code": "CASH", "name": "Cash", "kind": "money", "currency": "SGD"}),
        None,
        "a1",
    )
    .await;
    assert_eq!(reply.exit_code(), 5, "{reply:?}");
    let reply = as_installer(&service, "pack.begin", begin(), None, "p1").await;
    assert_eq!(reply.exit_code(), 5, "{reply:?}");
    // and the installer's gate does not open over the service's role
    let refused = Gate::open_as_installer(db.app.clone()).await.err().unwrap();
    assert!(refused.contains("installer"), "{refused}");
    db.drop().await;
}

#[tokio::test]
async fn the_installer_s_gate_runs_every_command_and_records_what_a_pack_made() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open_as_installer(db.owner.clone()).await.unwrap();
    let reference = "ref-x@1.0";
    let begun = as_installer(
        &g,
        "pack.begin",
        begin(),
        Some(reference),
        "pack:ref-x@1.0:begin",
    )
    .await;
    assert!(begun.is_ok(), "{begun:?}");
    let state: String = sqlx::query_scalar("select state from control.pack where code = 'ref-x'")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(state, "installing");
    // an object made with the pack's source, under the step's key: recorded as the pack's
    let made = as_installer(
        &g,
        "account.add",
        json!({"code": "CASH", "name": "Cash", "kind": "money", "currency": "SGD"}),
        Some(reference),
        "pack:ref-x@1.0:account:CASH",
    )
    .await;
    assert!(made.is_ok(), "{made:?}");
    // a code with a colon in it
    let role = as_installer(
        &g,
        "role.add",
        json!({"code": "clerk", "name": "Clerk"}),
        Some(reference),
        "pack:ref-x@1.0:role:clerk",
    )
    .await;
    assert!(role.is_ok(), "{role:?}");
    let permission = as_installer(
        &g,
        "permission.set",
        json!({"role": "clerk", "resource": "group:party"}),
        Some(reference),
        "pack:ref-x@1.0:permission:clerk/group:party",
    )
    .await;
    assert!(permission.is_ok(), "{permission:?}");
    // one made by the installer without a pack's source: not a pack's
    let plain = as_installer(
        &g,
        "account.add",
        json!({"code": "SALES", "name": "Sales", "kind": "money", "currency": "SGD"}),
        None,
        "plain",
    )
    .await;
    assert!(plain.is_ok(), "{plain:?}");
    let objects: Vec<(String, String, String)> = sqlx::query(
        "select object_kind, object_code, made_by_version from control.pack_object where pack_code = 'ref-x' order by object_kind, object_code",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|row| (row.get(0), row.get(1), row.get(2)))
    .collect();
    assert_eq!(
        objects,
        vec![
            ("account".to_string(), "CASH".to_string(), "1.0".to_string()),
            (
                "permission".to_string(),
                "clerk/group:party".to_string(),
                "1.0".to_string()
            ),
            ("role".to_string(), "clerk".to_string(), "1.0".to_string()),
        ]
    );
    // the events are the installer's, and keep the source
    let by: Vec<(String, String, Option<Value>)> = sqlx::query(
        "select e.command, a.code, e.source from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id order by e.seq",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|row| (row.get(0), row.get(1), row.get(2)))
    .collect();
    assert!(
        by.iter().all(|(_, actor, _)| actor == "installer"),
        "{by:?}"
    );
    assert_eq!(
        by[1].2,
        Some(json!({"kind": "pack", "ref": "ref-x@1.0"})),
        "{by:?}"
    );
    assert_eq!(by[4].2, None, "{by:?}");
    // a key that is not a pack's step, with a pack's source, while the install is under way: refused, not guessed
    let odd = as_installer(
        &g,
        "account.add",
        json!({"code": "ODD", "name": "Odd", "kind": "money", "currency": "SGD"}),
        Some(reference),
        "odd-key",
    )
    .await;
    assert_eq!(odd.exit_code(), 4, "{odd:?}");
    assert!(
        odd.error_body().unwrap().message.contains("odd-key"),
        "{odd:?}"
    );
    let none: i64 = sqlx::query_scalar("select count(*) from kernel.account where code = 'ODD'")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(
        none, 0,
        "nothing was written under a key that is not the step's"
    );
    // finish, then the list
    let finished = as_installer(
        &g,
        "pack.finish",
        json!({"code": "ref-x"}),
        Some(reference),
        "pack:ref-x@1.0:finish",
    )
    .await;
    assert!(finished.is_ok(), "{finished:?}");
    let listed = g.read("pack.list", &serde_json::Map::new()).await;
    let packs = listed.result_value().unwrap()["packs"].clone();
    assert_eq!(packs[0]["state"], "installed", "{packs}");
    assert_eq!(packs[0]["digest"], json!("ab".repeat(64)));
    assert_eq!(packs[0]["objects"].as_array().unwrap().len(), 3);
    // once installed: the pack does not begin again at its own version or a lower one (a higher one is an upgrade,
    // task 4b), does not finish again, and takes no other object
    let mut again = begin();
    again["version"] = json!("0.9");
    let reply = as_installer(
        &g,
        "pack.begin",
        again,
        Some("ref-x@0.9"),
        "pack:ref-x@0.9:begin",
    )
    .await;
    assert_eq!(reply.exit_code(), 4, "{reply:?}");
    let reply = as_installer(
        &g,
        "pack.finish",
        json!({"code": "ref-x"}),
        Some(reference),
        "pack:ref-x@1.0:finish-again",
    )
    .await;
    assert_eq!(reply.exit_code(), 4, "{reply:?}");
    let late = as_installer(
        &g,
        "account.add",
        json!({"code": "LATE", "name": "Late", "kind": "money", "currency": "SGD"}),
        Some(reference),
        "pack:ref-x@1.0:account:LATE",
    )
    .await;
    assert_eq!(late.exit_code(), 4, "{late:?}");
    assert!(
        late.error_body()
            .unwrap()
            .message
            .contains("not being installed"),
        "{late:?}"
    );
    // the installer's door for rules takes a pack's layer only, whoever calls it
    let mut tx = db.owner.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', (select id::text from foundation.business limit 1), true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    let refused = sqlx::query("select control.install_pack_rule($1)")
        .bind(json!({"code": "x.rule", "layer": "business", "applies_to": "group:journal", "effect": "warn",
                     "condition": "lines.count() > 1"}))
        .execute(&mut *tx)
        .await
        .unwrap_err()
        .to_string();
    assert!(refused.contains("module, country or trade"), "{refused}");
    tx.rollback().await.unwrap();
    db.drop().await;
}

/// A pack removed (task 4), at the gate: what the database holds of it, step by step.
#[tokio::test]
async fn the_installer_s_gate_removes_a_pack_and_keeps_its_rules() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open_as_installer(db.owner.clone()).await.unwrap();
    let reference = "ref-x@1.0";
    for (command, inputs, key) in [
        ("pack.begin", begin(), "pack:ref-x@1.0:begin"),
        (
            "account.add",
            json!({"code": "CASH", "name": "Cash", "kind": "money", "currency": "SGD"}),
            "pack:ref-x@1.0:account:CASH",
        ),
        (
            "rule.install",
            json!({"code": "x.rule", "layer": "module", "applies_to": "group:journal", "effect": "warn",
                                "condition": "lines.count() > 1"}),
            "pack:ref-x@1.0:rule:x.rule",
        ),
        (
            "pack.finish",
            json!({"code": "ref-x"}),
            "pack:ref-x@1.0:finish",
        ),
    ] {
        let reply = as_installer(&g, command, inputs, Some(reference), key).await;
        assert!(reply.is_ok(), "{command}: {reply:?}");
    }
    let release = |object: &str| json!({"code": "ref-x", "kind": "account", "object": object});
    // an object leaves a pack only while the pack is being removed
    let early = as_installer(
        &g,
        "pack.release",
        release("CASH"),
        Some(reference),
        "pack:ref-x@1.0:remove:account:CASH",
    )
    .await;
    assert_eq!(early.exit_code(), 4, "{early:?}");
    let retiring = as_installer(
        &g,
        "pack.retire",
        json!({"code": "ref-x"}),
        Some(reference),
        "pack:ref-x@1.0:remove:begin",
    )
    .await;
    assert!(retiring.is_ok(), "{retiring:?}");
    // one the pack never made does not leave it
    let never = as_installer(
        &g,
        "pack.release",
        release("NEVER"),
        Some(reference),
        "pack:ref-x@1.0:remove:account:NEVER",
    )
    .await;
    assert_eq!(never.exit_code(), 4, "{never:?}");
    assert!(
        never.error_body().unwrap().message.contains("NEVER"),
        "{never:?}"
    );
    // the rule retired, the account released
    let rule = as_installer(
        &g,
        "rule.uninstall",
        json!({"code": "x.rule"}),
        Some(reference),
        "pack:ref-x@1.0:remove:rule:x.rule",
    )
    .await;
    assert!(rule.is_ok(), "{rule:?}");
    let kept = as_installer(
        &g,
        "pack.release",
        release("CASH"),
        Some(reference),
        "pack:ref-x@1.0:remove:account:CASH-again",
    )
    .await;
    assert_eq!(
        kept.exit_code(),
        4,
        "the key names another object than the release: {kept:?}"
    );
    let kept = as_installer(
        &g,
        "pack.release",
        release("CASH"),
        Some(reference),
        "pack:ref-x@1.0:remove:account:CASH",
    )
    .await;
    assert!(kept.is_ok(), "{kept:?}");
    let live: i64 = sqlx::query_scalar("select count(*) from control.pack_object where pack_code = 'ref-x' and retired_event_id is null")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(live, 0);
    let rules: i64 = sqlx::query_scalar(
        "select count(*) from control.rule where code = 'x.rule' and retired_event_id is null",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(rules, 0, "the rule no longer applies");
    let finished = as_installer(
        &g,
        "pack.finish",
        json!({"code": "ref-x"}),
        Some(reference),
        "pack:ref-x@1.0:remove:finish",
    )
    .await;
    assert_eq!(
        finished.result_value().unwrap()["state"],
        "removed",
        "{finished:?}"
    );
    // removed: it is not removed again, and does not begin again
    let again = as_installer(
        &g,
        "pack.retire",
        json!({"code": "ref-x"}),
        Some(reference),
        "pack:ref-x@1.0:remove:begin-again",
    )
    .await;
    assert_eq!(again.exit_code(), 4, "{again:?}");
    let mut next = begin();
    next["version"] = json!("1.1");
    let begun = as_installer(
        &g,
        "pack.begin",
        next,
        Some("ref-x@1.1"),
        "pack:ref-x@1.1:begin",
    )
    .await;
    assert_eq!(begun.exit_code(), 4, "{begun:?}");
    assert!(
        begun.error_body().unwrap().message.contains("was removed"),
        "{begun:?}"
    );
    // the installer's door for rules does not retire the business's own
    let service = Gate::open(db.app.clone()).await.unwrap();
    let mine = service
        .run(
            "rule.set",
            &request(json!({"code": "mine.cap", "applies_to": "group:journal", "effect": "warn", "condition": "lines.count() > 5"}), None),
            Some("r1"),
            false,
        )
        .await;
    assert!(mine.is_ok(), "{mine:?}");
    let refused = as_installer(
        &g,
        "rule.uninstall",
        json!({"code": "mine.cap"}),
        None,
        "u1",
    )
    .await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    db.drop().await;
}

/// A pack upgraded (task 4b), at the gate: a higher version begins it; what it sets again is its own under the new
/// version; what it drops leaves it.
#[tokio::test]
async fn the_installer_s_gate_upgrades_a_pack_to_a_higher_version() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open_as_installer(db.owner.clone()).await.unwrap();
    let rule = |code: &str, over: u32| {
        json!({"code": code, "layer": "module", "applies_to": "group:journal", "effect": "warn",
                                               "condition": format!("lines.count() > {over}")})
    };
    for (command, inputs, key) in [
        ("pack.begin", begin(), "pack:ref-x@1.0:begin"),
        ("rule.install", rule("x.a", 10), "pack:ref-x@1.0:rule:x.a"),
        ("rule.install", rule("x.b", 20), "pack:ref-x@1.0:rule:x.b"),
        (
            "pack.finish",
            json!({"code": "ref-x"}),
            "pack:ref-x@1.0:finish",
        ),
    ] {
        let reply = as_installer(&g, command, inputs, Some("ref-x@1.0"), key).await;
        assert!(reply.is_ok(), "{command}: {reply:?}");
    }
    // another kind at a higher version: not this pack's upgrade
    let mut other = begin();
    other["version"] = json!("1.1");
    other["kind"] = json!("country");
    let refused = as_installer(
        &g,
        "pack.begin",
        other,
        Some("ref-x@1.1"),
        "pack:ref-x@1.1:begin-other",
    )
    .await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    // a higher version: the upgrade begins
    let mut next = begin();
    next["version"] = json!("1.1");
    next["digest"] = json!("cd".repeat(64));
    let begun = as_installer(
        &g,
        "pack.begin",
        next,
        Some("ref-x@1.1"),
        "pack:ref-x@1.1:begin",
    )
    .await;
    assert_eq!(
        begun.result_value().unwrap()["state"],
        "upgrading",
        "{begun:?}"
    );
    // a rule set again is the pack's under the new version; one dropped leaves it
    let changed = as_installer(
        &g,
        "rule.install",
        rule("x.a", 15),
        Some("ref-x@1.1"),
        "pack:ref-x@1.1:rule:x.a",
    )
    .await;
    assert!(changed.is_ok(), "{changed:?}");
    let dropped = as_installer(
        &g,
        "rule.uninstall",
        json!({"code": "x.b"}),
        Some("ref-x@1.1"),
        "pack:ref-x@1.1:remove:rule:x.b",
    )
    .await;
    assert!(dropped.is_ok(), "{dropped:?}");
    let finished = as_installer(
        &g,
        "pack.finish",
        json!({"code": "ref-x"}),
        Some("ref-x@1.1"),
        "pack:ref-x@1.1:finish",
    )
    .await;
    assert_eq!(
        finished.result_value().unwrap()["state"],
        "installed",
        "{finished:?}"
    );
    let pack: (String, String, String) = sqlx::query_as("select version, state, encode(manifest_digest, 'hex') from control.pack where code = 'ref-x'")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(
        pack,
        ("1.1".to_string(), "installed".to_string(), "cd".repeat(64))
    );
    let objects: Vec<(String, String, bool)> = sqlx::query_as(
        "select object_code, made_by_version, retired_event_id is null from control.pack_object where pack_code = 'ref-x' order by object_code",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        objects,
        vec![
            ("x.a".to_string(), "1.1".to_string(), true),
            ("x.b".to_string(), "1.0".to_string(), false)
        ]
    );
    // the list gives each object's inputs as they were last sent
    let listed = g.read("pack.list", &serde_json::Map::new()).await;
    let packs = listed.result_value().unwrap()["packs"].clone();
    assert_eq!(packs[0]["objects"].as_array().unwrap().len(), 1, "{packs}");
    assert_eq!(
        packs[0]["objects"][0]["inputs"]["condition"], "lines.count() > 15",
        "{packs}"
    );
    db.drop().await;
}

/// A pack may drop a command and give its group instead: its own steps are not held up as a person's would be (M8).
#[tokio::test]
async fn a_pack_s_step_takes_a_command_away_beside_its_group() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open_as_installer(db.owner.clone()).await.unwrap();
    let mut newer = begin();
    newer["version"] = json!("1.1");
    for (version, command, inputs, key) in [
        ("1.0", "pack.begin", begin(), "begin"),
        (
            "1.0",
            "permission.set",
            json!({"role": "staff", "resource": "command:hold.void", "scope": "unit"}),
            "permission:staff/command:hold.void",
        ),
        ("1.0", "pack.finish", json!({"code": "ref-x"}), "finish"),
        ("1.1", "pack.begin", newer, "begin"),
        (
            "1.1",
            "permission.set",
            json!({"role": "staff", "resource": "group:journal", "scope": "unit"}),
            "permission:staff/group:journal",
        ),
        (
            "1.1",
            "permission.set",
            json!({"role": "staff", "resource": "command:hold.void", "remove": true}),
            "remove:permission:staff/command:hold.void",
        ),
    ] {
        let source = format!("ref-x@{version}");
        let key = format!("pack:{source}:{key}");
        let reply = as_installer(&g, command, inputs, Some(&source), &key).await;
        assert!(reply.is_ok(), "{key}: {reply:?}");
        // nobody reads a way out of the group there, and the pack gives the group on purpose
        let warned = |one: &Value| one["warning"] == "permission.still-by-group";
        assert!(!reply.warnings().iter().any(warned), "{key}: {reply:?}");
    }
}
