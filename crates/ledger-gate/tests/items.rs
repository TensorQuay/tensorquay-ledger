//! Tests of items and variants (milestone M2, task 2: cases KER-032, KER-028), through the gate. Written before the
//! code.
//!
//! The commands, as these tests use them:
//!   item.add        {code, name, kind?, unit?, effective_at?, variants: [{sku, barcode?, attributes?}]}
//!   item.update     {code, name?, unit?, effective_at?}          a new version
//!   variant.add     {item, sku, barcode?, attributes?}
//!   variant.close   {sku}                                        no new entry may name it (exit 4)
//!   externalid.map  {source, external_id, type, code}            an outside id maps to one record, once
//!   record.get      {type: item, code, as_of?}

use ledger_api::{CommandRequest, ErrorCode};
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

/// The shop: a location, the customers, the suppliers, and the shoe in two sizes, five of each on the floor.
async fn shop(g: &Gate) {
    for (code, kind) in [
        ("LOC-BUGIS", "quantity"),
        ("BND-CUSTOMERS", "boundary"),
        ("BND-SUPPLIERS", "boundary"),
    ] {
        let reply = g
            .run(
                "account.add",
                &request(json!({"code": code, "name": code, "kind": kind})),
                Some(code),
                false,
            )
            .await;
        assert!(reply.is_ok(), "{reply:?}");
    }
    let shoe = json!({"code": "SHOE", "name": "Black shoe", "unit": "pair", "effective_at": "2026-12-01T09:00:00+08:00",
                      "variants": [{"sku": "SHOE-38-BLK", "barcode": "4006381333931", "attributes": {"size": "38"}},
                                   {"sku": "SHOE-39-BLK", "attributes": {"size": "39"}}]});
    let reply = g.run("item.add", &request(shoe), Some("shoe"), false).await;
    assert!(reply.is_ok(), "{reply:?}");
    for sku in ["SHOE-38-BLK", "SHOE-39-BLK"] {
        let reply = g
            .run(
                "journal.post",
                &request(move_shoes(sku, "BND-SUPPLIERS", "LOC-BUGIS", 5)),
                Some(&format!("in-{sku}")),
                false,
            )
            .await;
        assert!(reply.is_ok(), "{reply:?}");
    }
}

fn move_shoes(sku: &str, from: &str, to: &str, n: i64) -> Value {
    json!({"kind": "quantity", "lines": [
        {"account": from, "sku": sku, "quantity": (-n).to_string()},
        {"account": to, "sku": sku, "quantity": n.to_string()}
    ]})
}

async fn get_item(g: &Gate, code: &str, as_of: Option<&str>) -> Value {
    let mut inputs = Map::new();
    inputs.insert("type".into(), json!("item"));
    inputs.insert("code".into(), json!(code));
    if let Some(at) = as_of {
        inputs.insert("as_of".into(), json!(at));
    }
    let reply = g.read("record.get", &inputs).await;
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap().clone()
}

#[tokio::test]
async fn an_item_has_versions_read_as_of_a_time() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let renamed = g
        .run(
            "item.update",
            &request(json!({"code": "SHOE", "name": "Black leather shoe", "effective_at": "2026-12-05T09:00:00+08:00"})),
            Some("rename"),
            false,
        )
        .await;
    assert!(renamed.is_ok(), "{renamed:?}");
    let then = get_item(&g, "SHOE", Some("2026-12-02T09:00:00+08:00")).await;
    assert_eq!(then["record"]["name"], "Black shoe");
    assert_eq!(then["record"]["version"], 1);
    let now = get_item(&g, "SHOE", None).await;
    assert_eq!(now["record"]["name"], "Black leather shoe");
    assert_eq!(
        now["record"]["unit"], "pair",
        "what the update does not give is kept"
    );
    let variants = now["record"]["variants"].as_array().unwrap();
    assert_eq!(variants.len(), 2);
    assert_eq!(variants[0]["sku"], "SHOE-38-BLK");
    assert_eq!(variants[0]["barcode"], "4006381333931");
    assert_eq!(variants[0]["attributes"]["size"], "38");
    assert_eq!(variants[0]["status"], "open");
    let before = get_item(&g, "SHOE", Some("2026-11-30T09:00:00+08:00")).await;
    assert_eq!(before["found"], false);
}

#[tokio::test]
async fn ker_032_no_entry_may_name_a_closed_variant() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    // the stock leaves first: a variant is closed when nothing of it is held
    g.run(
        "journal.post",
        &request(move_shoes("SHOE-39-BLK", "LOC-BUGIS", "BND-CUSTOMERS", 5)),
        Some("sell-39"),
        false,
    )
    .await;
    let closed = g
        .run(
            "variant.close",
            &request(json!({"sku": "SHOE-39-BLK"})),
            Some("close"),
            false,
        )
        .await;
    assert!(closed.is_ok(), "{closed:?}");
    let entry = g
        .run(
            "journal.post",
            &request(move_shoes("SHOE-39-BLK", "BND-SUPPLIERS", "LOC-BUGIS", 1)),
            Some("late"),
            false,
        )
        .await;
    let error = entry.error_body().expect("refused");
    assert_eq!(error.code, ErrorCode::Invalid, "{entry:?}");
    assert_eq!(entry.exit_code(), 4);
    assert!(
        error.message.contains("SHOE-39-BLK") && error.message.contains("closed"),
        "{}",
        error.message
    );
    let still = g
        .run(
            "journal.post",
            &request(move_shoes("SHOE-38-BLK", "LOC-BUGIS", "BND-CUSTOMERS", 1)),
            Some("ok"),
            false,
        )
        .await;
    assert!(still.is_ok(), "the other variant is open: {still:?}");
}

#[tokio::test]
async fn a_variant_that_still_holds_stock_cannot_be_closed() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let closed = g
        .run(
            "variant.close",
            &request(json!({"sku": "SHOE-38-BLK"})),
            Some("close"),
            false,
        )
        .await;
    let error = closed.error_body().expect("refused");
    assert_eq!(error.code, ErrorCode::Refused, "{closed:?}");
    assert_eq!(error.rule.as_ref().unwrap().id, "variant.close-empty");
    assert_eq!(error.facts["account"], "LOC-BUGIS");
    assert_eq!(error.facts["holds"], "5.0000");
}

#[tokio::test]
async fn a_variant_is_added_to_an_item_and_a_barcode_is_used_once() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let added = g
        .run(
            "variant.add",
            &request(json!({"item": "SHOE", "sku": "SHOE-40-BLK", "barcode": "4006381333948", "attributes": {"size": "40"}})),
            Some("v40"),
            false,
        )
        .await;
    assert!(added.is_ok(), "{added:?}");
    let posted = g
        .run(
            "journal.post",
            &request(move_shoes("SHOE-40-BLK", "BND-SUPPLIERS", "LOC-BUGIS", 2)),
            Some("in-40"),
            false,
        )
        .await;
    assert!(posted.is_ok(), "{posted:?}");
    let twice = g
        .run(
            "variant.add",
            &request(json!({"item": "SHOE", "sku": "SHOE-41-BLK", "barcode": "4006381333931"})),
            Some("v41"),
            false,
        )
        .await;
    let error = twice.error_body().expect("refused");
    assert_eq!(error.code, ErrorCode::Refused, "{twice:?}");
    assert_eq!(error.rule.as_ref().unwrap().id, "record.code-unique");
    assert_eq!(error.facts["barcode"], "4006381333931");
    let nowhere = g
        .run(
            "variant.add",
            &request(json!({"item": "BOOT", "sku": "BOOT-1"})),
            Some("v-boot"),
            false,
        )
        .await;
    assert_eq!(
        nowhere.error_body().unwrap().code,
        ErrorCode::Invalid,
        "{nowhere:?}"
    );
    assert!(
        nowhere.error_body().unwrap().message.contains("BOOT"),
        "{nowhere:?}"
    );
}

#[tokio::test]
async fn ker_028_an_outside_id_maps_to_one_record_once() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let map = |code: &str| {
        request(json!({"source": "shop", "external_id": "A-1", "type": "variant", "code": code}))
    };
    let first = g
        .run("externalid.map", &map("SHOE-38-BLK"), Some("m1"), false)
        .await;
    assert!(first.is_ok(), "{first:?}");
    let same = g
        .run("externalid.map", &map("SHOE-38-BLK"), Some("m2"), false)
        .await;
    assert!(
        same.is_ok(),
        "the same mapping again changes nothing: {same:?}"
    );
    let other = g
        .run("externalid.map", &map("SHOE-39-BLK"), Some("m3"), false)
        .await;
    let error = other.error_body().expect("a conflict");
    assert_eq!(error.code, ErrorCode::Conflict, "{other:?}");
    assert_eq!(other.exit_code(), 6);
    assert_eq!(error.facts["mapped_to"], "SHOE-38-BLK");
    let rows: i64 = sqlx::query("select count(*) from kernel.external_id")
        .fetch_one(&db.owner)
        .await
        .unwrap()
        .get(0);
    assert_eq!(rows, 1);
    let unknown = g
        .run(
            "externalid.map",
            &request(
                json!({"source": "shop", "external_id": "A-2", "type": "variant", "code": "NOPE"}),
            ),
            Some("m4"),
            false,
        )
        .await;
    assert_eq!(
        unknown.error_body().unwrap().code,
        ErrorCode::Invalid,
        "{unknown:?}"
    );
}

#[tokio::test]
async fn the_service_role_cannot_write_the_new_tables() {
    let db = TestDb::fresh().await;
    for table in ["item_version", "external_id"] {
        let sql = format!(
            "select has_table_privilege('kernel.{table}', 'insert') or has_table_privilege('kernel.{table}', 'update') or has_table_privilege('kernel.{table}', 'delete')"
        );
        let can: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&db.app)
            .await
            .unwrap();
        assert!(!can, "the service role may write kernel.{table}");
    }
}

#[tokio::test]
async fn attributes_are_named_texts() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    for attributes in [json!({"size": 38}), json!({"Size!": "38"}), json!(["38"])] {
        let reply = g
            .run(
                "variant.add",
                &request(json!({"item": "SHOE", "sku": "SHOE-42-BLK", "attributes": attributes})),
                Some(&format!("a-{attributes}")),
                false,
            )
            .await;
        let error = reply.error_body().expect("refused");
        assert_eq!(error.code, ErrorCode::Invalid, "{attributes}: {reply:?}");
        assert!(error.message.contains("attributes"), "{}", error.message);
    }
}
