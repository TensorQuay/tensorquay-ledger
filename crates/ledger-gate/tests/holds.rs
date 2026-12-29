//! Tests of holds in the kernel (milestone M2, task 4: cases KER-013, 014, 015, 019, 020, 021, 026), through the
//! gate. Written before the code, from "Holds, exactly" in `docs/design/m2-kernel.md`, section 6.
//!
//! As these tests use them:
//!   journal.post {..., pending: true, expires_at?}   a hold, named by its own key
//!   hold.post    {hold, quantity? | amount_minor?}    all of it, or that much of each line; the rest released
//!   hold.void    {hold}
//!   balance.list                                     each row: posted, pending_out, available
//!   Gate::expire_due()                               what the job worker runs: voids every hold past its time, as
//!                                                    the actor `job`, reason "expired", key `expire:<hold>`

use ledger_api::{CommandRequest, ErrorCode, ReplyKind};
use ledger_gate::Gate;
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

async fn run(g: &Gate, command: &str, inputs: Value, key: &str) -> ledger_api::Reply {
    g.run(command, &request(inputs), Some(key), false).await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// The shop: a location, customers, suppliers, CASH (may not go below zero, 80.00 in it), two shoes, `n` of the first
/// on the floor and five of the second.
async fn shop(g: &Gate, n: i64) {
    for (code, kind) in [
        ("LOC-BUGIS", "quantity"),
        ("BND-CUSTOMERS", "boundary"),
        ("BND-SUPPLIERS", "boundary"),
    ] {
        ok(
            g,
            "account.add",
            json!({"code": code, "name": code, "kind": kind}),
            code,
        )
        .await;
    }
    ok(
        g,
        "account.add",
        json!({"code": "CASH", "name": "Cash", "kind": "money", "currency": "SGD"}),
        "CASH",
    )
    .await;
    ok(
        g,
        "account.add",
        json!({"code": "BND-OWNER", "name": "Owner", "kind": "boundary"}),
        "BND-OWNER-q",
    )
    .await;
    ok(g, "account.add", json!({"code": "BND-OWNER-SGD", "name": "Owner", "kind": "money", "currency": "SGD", "allow_negative": true}), "BND-OWNER-SGD").await;
    ok(
        g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38-BLK"}, {"sku": "SHOE-39-BLK"}]}),
        "SHOE",
    )
    .await;
    if n > 0 {
        ok(
            g,
            "journal.post",
            shoes("SHOE-38-BLK", "BND-SUPPLIERS", "LOC-BUGIS", n),
            "in-38",
        )
        .await;
    }
    ok(
        g,
        "journal.post",
        shoes("SHOE-39-BLK", "BND-SUPPLIERS", "LOC-BUGIS", 5),
        "in-39",
    )
    .await;
    ok(g, "journal.post", cash(-8000), "cash-in").await;
}

fn shoes(sku: &str, from: &str, to: &str, n: i64) -> Value {
    json!({"kind": "quantity", "lines": [
        {"account": from, "sku": sku, "quantity": (-n).to_string()},
        {"account": to, "sku": sku, "quantity": n.to_string()}
    ]})
}

fn sale(n: i64) -> Value {
    shoes("SHOE-38-BLK", "LOC-BUGIS", "BND-CUSTOMERS", n)
}

fn pending(mut entry: Value) -> Value {
    entry["pending"] = json!(true);
    entry
}

/// Money out of CASH (positive `minor`) or into it (negative).
fn cash(minor: i64) -> Value {
    json!({"kind": "money", "lines": [
        {"account": "CASH", "amount_minor": -minor, "currency": "SGD"},
        {"account": "BND-OWNER-SGD", "amount_minor": minor, "currency": "SGD"}
    ]})
}

/// The balance row of an account for SHOE-38-BLK (or for SGD when `sku` is None).
async fn row(g: &Gate, account: &str, sku: Option<&str>) -> Value {
    let mut inputs = Map::new();
    inputs.insert("account".into(), json!(account));
    let reply = g.read("balance.list", &inputs).await;
    let rows = reply.result_value().unwrap()["balances"]
        .as_array()
        .unwrap()
        .clone();
    rows.into_iter()
        .find(|r| match sku {
            Some(sku) => r["sku"] == sku,
            None => r["currency"] == "SGD",
        })
        .unwrap_or(Value::Null)
}

#[tokio::test]
async fn ker_013_a_hold_reserves_what_it_takes_and_posts_nothing() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    let placed = ok(&g, "journal.post", pending(sale(2)), "h1").await;
    assert_eq!(placed["hold"], "h1", "a hold is named by its key: {placed}");
    let floor = row(&g, "LOC-BUGIS", Some("SHOE-38-BLK")).await;
    assert_eq!(floor["quantity"], "5.0000", "posted is still 5: {floor}");
    assert_eq!(floor["pending_out"], "2.0000");
    assert_eq!(floor["available"], "3.0000");
    let customers = row(&g, "BND-CUSTOMERS", Some("SHOE-38-BLK")).await;
    assert!(
        customers.is_null() || customers["quantity"] == "0.0000",
        "nothing came in: {customers}"
    );
}

#[tokio::test]
async fn ker_019_a_hold_beyond_what_is_available_is_refused() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    ok(&g, "journal.post", pending(sale(3)), "h1").await;
    let refused = run(&g, "journal.post", pending(sale(3)), "h2").await;
    let error = refused.error_body().expect("refused");
    assert_eq!(
        error.rule.as_ref().unwrap().id,
        "account.no-negative",
        "{refused:?}"
    );
    assert_eq!(error.facts["available"], "2.0000");
    assert_eq!(error.facts["asked"], "3.0000");
}

#[tokio::test]
async fn ker_015_a_posted_entry_may_not_take_what_a_hold_reserved() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    ok(&g, "journal.post", pending(sale(4)), "h1").await;
    let refused = run(&g, "journal.post", sale(2), "s1").await;
    assert_eq!(
        refused.error_body().unwrap().facts["available"],
        "1.0000",
        "{refused:?}"
    );
    ok(&g, "journal.post", sale(1), "s2").await;
}

#[tokio::test]
async fn ker_015_two_callers_and_the_last_item() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 1).await;
    let (a, b) = tokio::join!(
        run(&g, "journal.post", sale(1), "a"),
        run(&g, "journal.post", sale(1), "b")
    );
    let codes = {
        let mut codes = vec![a.exit_code(), b.exit_code()];
        codes.sort();
        codes
    };
    assert_eq!(
        codes,
        [0, 2],
        "one sells it, the other is refused: {a:?} {b:?}"
    );
    let refused = if a.is_ok() { b } else { a };
    assert_eq!(
        refused.error_body().unwrap().rule.as_ref().unwrap().id,
        "account.no-negative"
    );
}

#[tokio::test]
async fn ker_014_a_part_post_releases_the_rest_and_a_void_releases_all() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    ok(&g, "journal.post", pending(sale(2)), "h1").await;
    ok(
        &g,
        "hold.post",
        json!({"hold": "h1", "quantity": "1"}),
        "post-h1",
    )
    .await;
    let floor = row(&g, "LOC-BUGIS", Some("SHOE-38-BLK")).await;
    assert_eq!(
        (floor["quantity"].as_str(), floor["pending_out"].as_str()),
        (Some("4.0000"), Some("0.0000")),
        "{floor}"
    );
    assert_eq!(
        row(&g, "BND-CUSTOMERS", Some("SHOE-38-BLK")).await["quantity"],
        "1.0000"
    );

    ok(&g, "journal.post", pending(sale(2)), "h2").await;
    assert_eq!(
        row(&g, "LOC-BUGIS", Some("SHOE-38-BLK")).await["available"],
        "2.0000"
    );
    ok(&g, "hold.void", json!({"hold": "h2"}), "void-h2").await;
    let floor = row(&g, "LOC-BUGIS", Some("SHOE-38-BLK")).await;
    assert_eq!(
        (floor["quantity"].as_str(), floor["available"].as_str()),
        (Some("4.0000"), Some("4.0000")),
        "{floor}"
    );

    // each resolution is a new entry that points to the hold
    let pointers: i64 = sqlx::query(
        "select count(*) from kernel.entry r join kernel.entry h on h.business_id = r.business_id and h.id = r.resolves_entry_id \
          where h.phase = 'pending'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    assert_eq!(
        pointers, 2,
        "the post and the void each point to their hold"
    );
}

#[tokio::test]
async fn a_whole_post_posts_every_line_as_held_and_money_is_held_alike() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    ok(&g, "journal.post", pending(sale(2)), "h1").await;
    ok(&g, "hold.post", json!({"hold": "h1"}), "post-h1").await;
    assert_eq!(
        row(&g, "LOC-BUGIS", Some("SHOE-38-BLK")).await["quantity"],
        "3.0000"
    );

    ok(&g, "journal.post", pending(cash(5000)), "deposit").await;
    let till = row(&g, "CASH", None).await;
    assert_eq!(
        (
            till["amount_minor"].as_i64(),
            till["available_minor"].as_i64()
        ),
        (Some(8000), Some(3000)),
        "{till}"
    );
    let refused = run(&g, "journal.post", cash(4000), "pay").await;
    assert_eq!(
        refused.error_body().unwrap().rule.as_ref().unwrap().id,
        "account.no-negative"
    );
    ok(
        &g,
        "hold.post",
        json!({"hold": "deposit", "amount_minor": 2000}),
        "post-deposit",
    )
    .await;
    let till = row(&g, "CASH", None).await;
    assert_eq!(
        (
            till["amount_minor"].as_i64(),
            till["available_minor"].as_i64()
        ),
        (Some(6000), Some(6000)),
        "{till}"
    );
}

#[tokio::test]
async fn ker_020_posting_more_than_the_hold_is_refused_and_the_hold_is_unchanged() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    ok(&g, "journal.post", pending(sale(2)), "h1").await;
    let refused = run(
        &g,
        "hold.post",
        json!({"hold": "h1", "quantity": "3"}),
        "too-much",
    )
    .await;
    let error = refused.error_body().expect("refused");
    assert_eq!(
        error.rule.as_ref().unwrap().id,
        "hold.exceeded",
        "{refused:?}"
    );
    assert_eq!(error.facts["held"], "2.0000");
    assert_eq!(
        row(&g, "LOC-BUGIS", Some("SHOE-38-BLK")).await["pending_out"],
        "2.0000",
        "still held"
    );
    ok(
        &g,
        "hold.post",
        json!({"hold": "h1", "quantity": "2"}),
        "exact",
    )
    .await;
}

#[tokio::test]
async fn ker_021_a_hold_is_resolved_once() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    ok(&g, "journal.post", pending(sale(2)), "h1").await;
    ok(&g, "hold.post", json!({"hold": "h1"}), "post-h1").await;
    let again = run(&g, "hold.void", json!({"hold": "h1"}), "void-h1").await;
    let error = again.error_body().expect("refused");
    assert_eq!(
        error.rule.as_ref().unwrap().id,
        "hold.resolved-once",
        "{again:?}"
    );
    assert_eq!(error.facts["resolved"], "posted");
    assert_eq!(error.facts["by"], "post-h1");
    assert_eq!(
        row(&g, "LOC-BUGIS", Some("SHOE-38-BLK")).await["quantity"],
        "3.0000",
        "nothing moved twice"
    );
}

#[tokio::test]
async fn a_hold_that_does_not_exist_is_named_and_a_part_of_uneven_lines_is_refused() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    let nowhere = run(&g, "hold.post", json!({"hold": "nope"}), "x1").await;
    assert_eq!(
        nowhere.error_body().unwrap().code,
        ErrorCode::Invalid,
        "{nowhere:?}"
    );
    assert!(nowhere.error_body().unwrap().message.contains("nope"));
    let not_a_hold = run(&g, "hold.void", json!({"hold": "in-38"}), "x2").await;
    assert_eq!(
        not_a_hold.error_body().unwrap().code,
        ErrorCode::Invalid,
        "a posted entry is not a hold: {not_a_hold:?}"
    );

    let split = json!({"kind": "quantity", "pending": true, "lines": [
        {"account": "LOC-BUGIS", "sku": "SHOE-38-BLK", "quantity": "-2"},
        {"account": "BND-CUSTOMERS", "sku": "SHOE-38-BLK", "quantity": "1"},
        {"account": "BND-SUPPLIERS", "sku": "SHOE-38-BLK", "quantity": "1"}
    ]});
    ok(&g, "journal.post", split, "split").await;
    let part = run(
        &g,
        "hold.post",
        json!({"hold": "split", "quantity": "1"}),
        "x3",
    )
    .await;
    assert_eq!(
        part.error_body().unwrap().code,
        ErrorCode::Invalid,
        "{part:?}"
    );
    ok(&g, "hold.post", json!({"hold": "split"}), "x4").await;
}

#[tokio::test]
async fn a_dry_run_of_a_hold_post_writes_nothing() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    ok(&g, "journal.post", pending(sale(2)), "h1").await;
    let preview = g
        .run("hold.post", &request(json!({"hold": "h1"})), None, true)
        .await;
    assert_eq!(preview.kind(), ReplyKind::Preview, "{preview:?}");
    assert_eq!(
        row(&g, "LOC-BUGIS", Some("SHOE-38-BLK")).await["pending_out"],
        "2.0000"
    );
    ok(&g, "hold.post", json!({"hold": "h1"}), "post-h1").await;
}

#[tokio::test]
async fn ker_014_expiry_is_an_event_of_the_job_actor_and_the_hold_counts_until_then() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    let soon = sqlx::query_scalar::<_, String>(
        "select to_char(now() + interval '2 seconds', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"+00:00\"')",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    let mut hold = pending(sale(2));
    hold["expires_at"] = json!(soon);
    ok(&g, "journal.post", hold, "h1").await;
    assert_eq!(g.expire_due().await.unwrap(), 0, "not yet");
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
    assert_eq!(
        row(&g, "LOC-BUGIS", Some("SHOE-38-BLK")).await["available"],
        "3.0000",
        "past its time, it still counts"
    );
    assert_eq!(g.expire_due().await.unwrap(), 1);
    assert_eq!(
        row(&g, "LOC-BUGIS", Some("SHOE-38-BLK")).await["available"],
        "5.0000"
    );
    let event = sqlx::query(
        "select a.code, e.reason, e.idempotency_key from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          where e.command = 'hold.void'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(event.get::<String, _>(0), "job");
    assert_eq!(
        event.get::<Option<String>, _>(1).as_deref(),
        Some("expired")
    );
    assert_eq!(event.get::<String, _>(2), "expire:h1");
    assert_eq!(g.expire_due().await.unwrap(), 0, "once");
}

#[tokio::test]
async fn ker_026_two_entries_locking_the_same_balances_in_opposite_order_both_finish() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    let both = |first: &str, second: &str| {
        json!({"kind": "quantity", "lines": [
            {"account": "LOC-BUGIS", "sku": first, "quantity": "-1"},
            {"account": "BND-CUSTOMERS", "sku": first, "quantity": "1"},
            {"account": "LOC-BUGIS", "sku": second, "quantity": "-1"},
            {"account": "BND-CUSTOMERS", "sku": second, "quantity": "1"}
        ]})
    };
    for round in 0..10 {
        let (key_a, key_b) = (format!("a{round}"), format!("b{round}"));
        let (a, b) = tokio::join!(
            run(
                &g,
                "journal.post",
                both("SHOE-38-BLK", "SHOE-39-BLK"),
                &key_a
            ),
            run(
                &g,
                "journal.post",
                both("SHOE-39-BLK", "SHOE-38-BLK"),
                &key_b
            ),
        );
        if round < 2 {
            assert!(a.is_ok() && b.is_ok(), "round {round}: {a:?} {b:?}");
        } else {
            // the shoes run out after two rounds; what is left is refused by the rule, never ended as a deadlock
            for reply in [a, b] {
                if let Some(error) = reply.error_body() {
                    assert_eq!(error.code, ErrorCode::Refused, "round {round}: {reply:?}");
                }
            }
        }
    }
}

#[tokio::test]
async fn the_service_role_may_call_exactly_the_kernel_doors() {
    // write_entry can write an entry that resolves a hold: only kernel functions may call it. Every function the
    // service role may run is listed here, so that one opened by mistake is seen.
    let db = TestDb::fresh().await;
    let doors: Vec<String> = sqlx::query_scalar(
        "select n.nspname || '.' || p.proname from pg_proc p join pg_namespace n on n.oid = p.pronamespace \
          where n.nspname in ('kernel', 'foundation', 'control') and has_function_privilege('ledger_app', p.oid, 'execute') \
          order by 1",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        doors,
        [
            "control.add_follow_up",
            "control.add_role",
            "control.applied_profile",
            "control.apply_import",
            "control.approvers",
            "control.balances_in_doubt",
            "control.calculation_context",
            "control.calculation_schema",
            "control.cancel_import",
            "control.cannot_be_made",
            "control.clear_job_runs",
            "control.close_follow_up",
            "control.close_import",
            "control.close_request",
            "control.close_task",
            "control.command_context",
            "control.credentials",
            "control.define_calculation",
            "control.define_measure",
            "control.define_named_field",
            "control.define_named_measure",
            "control.define_rate_table",
            "control.due_follow_ups",
            "control.due_requests",
            "control.expire_request",
            "control.explain",
            "control.expression_rules",
            "control.feed_cursor_of",
            "control.find_rate_row",
            "control.flag_value",
            "control.follow_up_done",
            "control.follow_up_held",
            "control.follow_up_of_request",
            "control.grant_role",
            "control.hold_by_more",
            "control.hold_command",
            "control.import_groups",
            "control.import_page",
            "control.install_named_measure",
            "control.install_named_subject",
            "control.job_begin",
            "control.job_end",
            "control.job_runs",
            "control.judge",
            "control.keep_refusal",
            "control.last_job_runs",
            "control.lock_value",
            "control.log_access",
            "control.log_read",
            "control.map_import",
            "control.may_set_field",
            "control.module_pack_held",
            "control.move_feed_cursor",
            "control.moves_of_request",
            "control.nightly_due",
            "control.open_request",
            "control.open_task",
            "control.pack_object_use",
            "control.preview_import",
            "control.profile_of",
            "control.profile_settings",
            "control.recheck_values",
            "control.record_checkpoint",
            "control.record_derivation",
            "control.record_fields_on",
            "control.refusal_of",
            "control.report_differences",
            "control.report_guessing",
            "control.request_end",
            "control.request_moves",
            "control.retire_measure",
            "control.retire_report",
            "control.retire_rule",
            "control.revoke_grant",
            "control.row_tries",
            "control.save_report",
            "control.set_any_rule",
            "control.set_permission",
            "control.set_rate_row",
            "control.set_rule",
            "control.set_setting",
            "control.setting_in_force",
            "control.setting_labels",
            "control.setting_on",
            "control.sign_ins",
            "control.task_in_reach",
            "control.there",
            "control.unfinished_imports",
            "control.unset_setting",
            "control.upload_import",
            "foundation.credential_used",
            "foundation.decide_page_session",
            "foundation.enrolment_waiting",
            "foundation.holds_class",
            "foundation.open_enrolment",
            "foundation.open_page_session",
            "foundation.page_session_of",
            "foundation.record_sign_in",
            "foundation.schema_version",
            "foundation.sees_own_event",
            "foundation.sees_unit",
            "foundation.session_business_is",
            "foundation.sign_in_code_of",
            "foundation.verify_credential",
            "kernel.add_account",
            "kernel.add_actor",
            "kernel.add_dimension_value",
            "kernel.add_field",
            "kernel.add_item",
            "kernel.add_record",
            "kernel.add_unit",
            "kernel.add_variants",
            "kernel.add_version",
            "kernel.answer_external_id",
            "kernel.append_event",
            "kernel.attributes_seen",
            "kernel.bought_from",
            "kernel.change_field",
            "kernel.check_custom",
            "kernel.close_dimension_value",
            "kernel.close_unit",
            "kernel.close_variant",
            "kernel.confirm_sign_in",
            "kernel.custom_seen",
            "kernel.define_dimension",
            "kernel.define_field",
            "kernel.disable_actor",
            "kernel.done_today_at",
            "kernel.enrol_sign_in",
            "kernel.entry_lands",
            "kernel.erase_person",
            "kernel.erasure_says",
            "kernel.event_listed",
            "kernel.issue_credential",
            "kernel.lock_versions",
            "kernel.may_be_reversed",
            "kernel.merge_party",
            "kernel.money_moved",
            "kernel.move_unit",
            "kernel.nearer_now",
            "kernel.never_costed",
            "kernel.open_unit",
            "kernel.post_entry",
            "kernel.reconcile",
            "kernel.rename_field",
            "kernel.resolve_hold",
            "kernel.restore_field",
            "kernel.retire_dimension",
            "kernel.retire_field",
            "kernel.reverse_event",
            "kernel.revoke_credential",
            "kernel.revoke_sign_in",
            "kernel.same_inputs",
            "kernel.set_custom",
            "kernel.set_custom_personal",
            "kernel.set_document_status",
            "kernel.set_line_custom",
            "kernel.take_back_credential",
            "kernel.undo",
            "kernel.units_written",
            "kernel.update_dimension_value",
            "kernel.update_field",
            "kernel.update_record",
            "kernel.update_unit",
            "kernel.verify_chain",
            "kernel.verify_chain_part",
            "kernel.verify_rows",
        ]
    );
    let direct = sqlx::query("select kernel.write_entry('{}'::jsonb, null)")
        .execute(&db.app)
        .await;
    assert!(direct.is_err(), "the service role cannot call write_entry");
}
