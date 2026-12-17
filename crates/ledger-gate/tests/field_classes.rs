//! Tests of the classes of the business's own fields and of who may set them (milestone M5, task 5: cases DIC-004,
//! DIC-008, ACC-005, and ACC-011's "fields only"), through the gate and straight at the database. Written before the
//! code, from "Task 5 in detail" in `docs/design/m5-dictionary-rules-calculations.md`.
//!
//! As these tests use them:
//!   field.add {..., field_class?, editable_by?}   field_class: public (the default), internal, personal (parties
//!                                                   only), cost, bank; editable_by: role codes of the business
//!   record.get / document.get                      give only the fields whose class the reader holds
//!   A personal value is never in the event, nor in kernel.record_custom: it is in kernel.record_custom_personal,
//!   read through kernel.record_custom_personal_seen, and blanked when its party is redacted.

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

fn agent(code: &str, person: &str) -> Principal {
    Principal {
        actor: code.into(),
        kind: "agent".into(),
        on_behalf_of: Some(person.into()),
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

/// The shop's people with the starter roles (fixtures, section 2.1), and Alice.
async fn shop(g: &Gate) {
    ok(
        g,
        "unit.add",
        json!({"code": "RETAIL", "name": "Retail"}),
        "u1",
    )
    .await;
    for (code, kind, role, for_person) in [
        ("mgr", "person", "manager", None),
        ("staff", "person", "staff", None),
        ("acct", "person", "accountant", None),
        ("agent-a", "agent", "assistant-agent", Some("staff")),
    ] {
        let mut actor = json!({"code": code, "kind": kind});
        if let Some(for_person) = for_person {
            actor["for"] = json!(for_person);
        }
        ok(g, "actor.add", actor, &format!("a-{code}")).await;
        ok(
            g,
            "role.grant",
            json!({"actor": code, "role": role, "units": ["RETAIL"]}),
            &format!("g-{code}"),
        )
        .await;
    }
    ok(
        g,
        "party.add",
        json!({"code": "P-ALICE", "kind": "person", "name": "Alice Tan", "roles": ["customer"]}),
        "p-alice",
    )
    .await;
}

async fn record_as(g: &Gate, who: &Principal, kind: &str, code: &str) -> Value {
    let mut inputs = Map::new();
    inputs.insert("type".into(), json!(kind));
    inputs.insert("code".into(), json!(code));
    let reply = g.read_as(who, "record.get", &inputs).await;
    assert!(reply.is_ok(), "{who:?} reads {code}: {reply:?}");
    reply.result_value().unwrap()["record"].clone()
}

fn field<'a>(record: &'a Value, name: &str) -> Option<&'a Value> {
    record.get("fields").and_then(|fields| fields.get(name))
}

async fn scalar(db: &TestDb, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

// ---------------------------------------------------------------- DIC-004: personal

#[tokio::test]
async fn dic_004_a_personal_value_is_kept_apart_and_never_in_the_event() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "nric_last4", "data_type": "text", "field_class": "personal"}),
        "f1",
    )
    .await;
    ok(
        &g,
        "party.add",
        json!({"code": "P-BOB", "kind": "person", "name": "Bob Lim", "roles": ["customer"], "nric_last4": "123A"}),
        "p-bob",
    )
    .await;
    // not in the event, which names the field as given
    let inputs: String = sqlx::query_scalar(
        "select inputs::text from kernel.event where command = 'party.add' and inputs ->> 'code' = 'P-BOB'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(
        !inputs.contains("123A"),
        "the value is in the event: {inputs}"
    );
    assert!(
        inputs.contains("nric_last4"),
        "the event names the field given: {inputs}"
    );
    // kept apart, never with the other values
    assert_eq!(
        scalar(
            &db,
            "select count(*) from kernel.record_custom where custom::text like '%123A%'"
        )
        .await,
        0
    );
    assert_eq!(
        scalar(
            &db,
            "select count(*) from kernel.record_custom_personal where custom::text like '%123A%'"
        )
        .await,
        1
    );
    // read by one who holds personal, and logged; not by one who does not
    let seen = record_as(&g, &person("staff"), "party", "P-BOB").await;
    assert_eq!(field(&seen, "nric_last4"), Some(&json!("123A")), "{seen}");
    let logged = scalar(
        &db,
        "select count(*) from control.access_log l join foundation.actor a on a.id = l.actor_id \
          where a.code = 'staff' and l.subject = 'party P-BOB'",
    )
    .await;
    assert!(logged >= 1, "the personal read is logged");
    let hidden = record_as(&g, &person("acct"), "party", "P-BOB").await;
    assert_eq!(field(&hidden, "nric_last4"), None, "{hidden}");
    // redacted with the party
    let mut forget = request(json!({"code": "P-BOB"}));
    forget.reason = Some("the customer asked to be forgotten".into());
    let redacted = g.run("party.redact", &forget, Some("r1"), false).await;
    assert!(redacted.is_ok(), "{redacted:?}");
    assert_eq!(
        scalar(
            &db,
            "select count(*) from kernel.record_custom_personal where custom::text like '%123A%'"
        )
        .await,
        0,
        "blanked by the redaction"
    );
    let after = record_as(&g, &person("owner"), "party", "P-BOB").await;
    assert_eq!(field(&after, "nric_last4"), None, "{after}");
}

#[tokio::test]
async fn personal_is_for_parties_and_editable_by_names_roles_that_exist() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let reply = g
        .run(
            "field.add",
            &request(
                json!({"record_type": "item", "name": "maker_phone", "data_type": "text",
                            "field_class": "personal"}),
            ),
            Some("f1"),
            false,
        )
        .await;
    assert_eq!(reply.exit_code(), 4, "{reply:?}");
    let reply = g
        .run(
            "field.add",
            &request(
                json!({"record_type": "item", "name": "price_band", "data_type": "text",
                            "editable_by": ["boss"]}),
            ),
            Some("f2"),
            false,
        )
        .await;
    assert_eq!(reply.exit_code(), 4, "{reply:?}");
    assert!(
        reply.error_body().unwrap().message.contains("boss"),
        "{reply:?}"
    );
}

// ---------------------------------------------------------------- ACC-005: a hidden field

#[tokio::test]
async fn acc_005_a_cost_field_is_not_in_the_reply_of_one_without_the_class() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "cost_note", "data_type": "text", "field_class": "cost"}),
        "f1",
    )
    .await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "colour_story", "data_type": "text"}),
        "f2",
    )
    .await;
    ok(
        &g,
        "item.add",
        json!({"code": "SHOE", "name": "Black shoe", "variants": [{"sku": "SHOE-38"}],
               "cost_note": "landed SGD 21.40", "colour_story": "midnight"}),
        "i1",
    )
    .await;
    let staff = record_as(&g, &person("staff"), "item", "SHOE").await;
    assert_eq!(
        field(&staff, "cost_note"),
        None,
        "hidden from staff: {staff}"
    );
    assert!(!staff.to_string().contains("21.40"), "{staff}");
    assert_eq!(
        field(&staff, "colour_story"),
        Some(&json!("midnight")),
        "a public field is everyone's: {staff}"
    );
    for who in ["mgr", "acct", "owner"] {
        let seen = record_as(&g, &person(who), "item", "SHOE").await;
        assert_eq!(
            field(&seen, "cost_note"),
            Some(&json!("landed SGD 21.40")),
            "{who}: {seen}"
        );
    }
}

#[tokio::test]
async fn a_bank_field_is_hidden_from_a_manager_and_seen_by_the_owner() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "payout_account", "data_type": "text", "field_class": "bank"}),
        "f1",
    )
    .await;
    ok(
        &g,
        "party.update",
        json!({"code": "P-ALICE", "payout_account": "SG-DBS-0001"}),
        "pay1",
    )
    .await;
    let manager = record_as(&g, &person("mgr"), "party", "P-ALICE").await;
    assert_eq!(field(&manager, "payout_account"), None, "{manager}");
    let owner = record_as(&g, &person("owner"), "party", "P-ALICE").await;
    assert_eq!(
        field(&owner, "payout_account"),
        Some(&json!("SG-DBS-0001")),
        "{owner}"
    );
}

#[tokio::test]
async fn the_views_give_only_the_classes_the_session_holds() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    for (name, record_type, class) in [
        ("cost_note", "item", "cost"),
        ("line_cost", "line", "cost"),
        ("line_note", "line", "public"),
    ] {
        ok(
            &g,
            "field.add",
            json!({"record_type": record_type, "name": name, "data_type": "text", "field_class": class}),
            name,
        )
        .await;
    }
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
        "item.add",
        json!({"code": "SHOE", "name": "Black shoe", "variants": [{"sku": "SHOE-38"}], "cost_note": "x"}),
        "i1",
    )
    .await;
    ok(
        &g,
        "journal.post",
        json!({"kind": "money", "lines": [
            {"account": "CASH", "amount_minor": 100, "currency": "SGD", "line_cost": "c", "line_note": "n"},
            {"account": "SALES", "amount_minor": -100, "currency": "SGD"}]}),
        "j1",
    )
    .await;
    let business: String = sqlx::query_scalar("select id::text from foundation.business limit 1")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    // as the service, in a session that holds `public` only, then one that holds `cost` too
    for (classes, sees_cost) in [("", false), ("cost", true)] {
        let mut tx = db.app.begin().await.unwrap();
        sqlx::query(
            "select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true), \
                    set_config('ledger.classes', $2, true)",
        )
        .bind(&business)
        .bind(classes)
        .execute(&mut *tx)
        .await
        .unwrap();
        let record: String = sqlx::query_scalar(
            "select coalesce(string_agg(custom::text, ' '), '') from kernel.record_custom_seen",
        )
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        let lines: String = sqlx::query_scalar(
            "select coalesce(string_agg(custom::text, ' '), '') from kernel.line_custom_seen",
        )
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert_eq!(
            record.contains("\"x\""),
            sees_cost,
            "classes {classes:?}: {record}"
        );
        assert_eq!(
            lines.contains("\"c\""),
            sees_cost,
            "classes {classes:?}: {lines}"
        );
        assert!(lines.contains("\"n\""), "a public line field: {lines}");
    }
}

#[tokio::test]
async fn the_service_role_cannot_read_the_custom_tables() {
    let db = TestDb::fresh().await;
    let _g = gate(&db).await;
    for table in [
        "kernel.record_custom",
        "kernel.line_custom",
        "kernel.record_custom_personal",
    ] {
        let error = sqlx::query(sqlx::AssertSqlSafe(format!("select count(*) from {table}")))
            .fetch_one(&db.app)
            .await
            .unwrap_err();
        assert!(
            error.to_string().contains("permission denied"),
            "{table}: {error}"
        );
    }
}

// ---------------------------------------------------------------- DIC-008: who may set a field

#[tokio::test]
async fn dic_008_a_field_only_a_manager_may_set_is_refused_to_staff() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "loyalty_tier", "data_type": "choice",
               "allowed_values": ["GOLD", "SILVER"], "editable_by": ["manager"]}),
        "f1",
    )
    .await;
    let customer = |code: &str, tier: Option<&str>| {
        let mut party =
            json!({"code": code, "kind": "person", "name": "A customer", "roles": ["customer"]});
        if let Some(tier) = tier {
            party["loyalty_tier"] = json!(tier);
        }
        party
    };
    let refused = run_as(
        &g,
        &person("staff"),
        "party.add",
        customer("P-C1", Some("GOLD")),
        "s1",
    )
    .await;
    assert_eq!(refused.exit_code(), 5, "{refused:?}");
    let error = refused.error_body().unwrap();
    assert_eq!(error.code, ErrorCode::Forbidden);
    assert!(
        error.message.contains("loyalty_tier") && error.message.contains("manager"),
        "{}",
        error.message
    );
    // without the field, staff adds the customer
    let added = run_as(
        &g,
        &person("staff"),
        "party.add",
        customer("P-C2", None),
        "s2",
    )
    .await;
    assert!(added.is_ok(), "{added:?}");
    // a manager sets it, and so does the owner
    let set = run_as(
        &g,
        &person("mgr"),
        "party.add",
        customer("P-C3", Some("GOLD")),
        "m1",
    )
    .await;
    assert!(set.is_ok(), "{set:?}");
    let owner = run_as(
        &g,
        &person("owner"),
        "party.update",
        json!({"code": "P-C2", "loyalty_tier": "SILVER"}),
        "o1",
    )
    .await;
    assert!(owner.is_ok(), "{owner:?}");
}

#[tokio::test]
async fn an_agent_sets_a_field_only_if_its_person_may_too() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "referral", "data_type": "text",
               "editable_by": ["assistant-agent"]}),
        "f1",
    )
    .await;
    // agent-a holds assistant-agent, but its person, staff, holds no role of the list
    let refused = run_as(
        &g,
        &agent("agent-a", "staff"),
        "party.add",
        json!({"code": "P-C9", "kind": "person", "name": "A customer", "roles": ["customer"], "referral": "IG"}),
        "a1",
    )
    .await;
    assert_eq!(refused.exit_code(), 5, "{refused:?}");
    assert!(
        refused.error_body().unwrap().message.contains("referral"),
        "{refused:?}"
    );
}

// ---------------------------------------------------------------- ACC-011: "fields only"

#[tokio::test]
async fn acc_011_a_manager_changes_fields_and_no_other_configuration() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let mgr = person("mgr");
    let added = run_as(
        &g,
        &mgr,
        "field.add",
        json!({"record_type": "item", "name": "season", "data_type": "text"}),
        "m1",
    )
    .await;
    assert!(added.is_ok(), "{added:?}");
    let renamed = run_as(
        &g,
        &mgr,
        "field.rename",
        json!({"record_type": "item", "name": "season", "new_name": "collection"}),
        "m2",
    )
    .await;
    assert!(renamed.is_ok(), "{renamed:?}");
    for (command, inputs) in [
        (
            "unit.add",
            json!({"code": "WAREHOUSE", "name": "Warehouse"}),
        ),
        (
            "dimension.define",
            json!({"code": "channel", "name": "Channel"}),
        ),
        (
            "role.add",
            json!({"code": "cashier", "name": "Cashier", "for_kind": "person"}),
        ),
    ] {
        let refused = run_as(&g, &mgr, command, inputs, &format!("m-{command}")).await;
        assert_eq!(refused.exit_code(), 5, "{command}: {refused:?}");
    }
    let staff = run_as(
        &g,
        &person("staff"),
        "field.add",
        json!({"record_type": "item", "name": "drop", "data_type": "text"}),
        "s1",
    )
    .await;
    assert_eq!(staff.exit_code(), 5, "{staff:?}");
}

#[tokio::test]
async fn a_personal_value_is_refused_by_the_table_of_the_others_whoever_writes_it() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "nric_last4", "data_type": "text", "field_class": "personal"}),
        "f1",
    )
    .await;
    // straight at the table, past the gate and the kernel's functions: the table itself refuses it
    let error = sqlx::query(
        "insert into kernel.record_custom (business_id, kind, record_id, version, custom, created_event_id) \
         select p.business_id, 'party', p.id, 1, '{\"f1\": \"123A\"}'::jsonb, p.created_event_id \
           from kernel.party p where p.code = 'P-ALICE'",
    )
    .execute(&db.owner)
    .await
    .unwrap_err();
    assert!(error.to_string().contains("kept apart"), "{error}");
}
