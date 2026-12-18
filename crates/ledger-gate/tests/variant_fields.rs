//! A variant's attributes as fields of the dictionary (milestone M8, task 8b-2; case FSH-005; design
//! `m8-shop-track.md`, section 8.1: "On a variant: `size` and `colour`, as variant attributes"). Written before the code.
//!
//! One dictionary: `field.add` takes `record_type = variant`. A variant field's values stay in the variant's
//! `attributes`, by name, as they always were. What it takes:
//!   - a text or a choice, nothing else; never `required`, never a default; class public or internal only;
//!   - never the name of a live item field, nor an item field the name of a live variant field: at add, rename and
//!     restore, both ways;
//!   - it keeps its name; its type stays while a variant holds it;
//!   - it is not added while variants already hold values under its name that it would not take.
//!
//! A new variant's attributes: a live variant field's value must fit it; a retired one's is refused; an attribute named
//! like a live item field is refused (FSH-005: "season is a field of the item, not of a variant"); any other is free,
//! as before. The database holds these lines on its own.

use ledger_api::{CommandRequest, ErrorCode, Reply};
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
    let g = Gate::open(db.app.clone()).await.unwrap();
    ok(
        &g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38", "attributes": {"size": "38"}}]}),
        "i-shoe",
    )
    .await;
    g
}

async fn run(g: &Gate, command: &str, inputs: Value, key: &str) -> Reply {
    g.run(command, &request(inputs), Some(key), false).await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// A refusal of `code` whose message names each of `words`.
fn refused(reply: &Reply, code: ErrorCode, words: &[&str]) {
    let error = reply
        .error_body()
        .unwrap_or_else(|| panic!("refused: {reply:?}"));
    assert_eq!(error.code, code, "{reply:?}");
    for word in words {
        assert!(
            error.message.contains(word),
            "the message names {word:?}: {}",
            error.message
        );
    }
}

async fn read(g: &Gate, name: &str, inputs: Value) -> Value {
    let reply = g
        .read(name, inputs.as_object().unwrap_or(&Map::new()))
        .await;
    assert!(reply.is_ok(), "{name}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// The variants there are with this SKU: 0 or 1.
async fn variants(db: &TestDb, sku: &str) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.item_variant where sku = $1")
        .bind(sku)
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

fn size() -> Value {
    json!({"record_type": "variant", "name": "size", "data_type": "choice", "allowed_values": ["38", "39", "40"]})
}

#[tokio::test]
async fn a_variant_field_is_text_or_a_choice_and_nothing_more() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(&g, "field.add", size(), "f-size").await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "variant", "name": "colour", "data_type": "text", "field_class": "public"}),
        "f-colour",
    )
    .await;
    let listed = read(&g, "field.list", json!({"record_type": "variant"})).await;
    let names: Vec<&str> = listed["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["colour", "size"], "{listed}");

    for (n, data_type, extra) in [
        (1, "whole", json!({})),
        (2, "decimal", json!({})),
        (3, "money", json!({"currency": "SGD"})),
        (4, "date", json!({})),
        (5, "yes_no", json!({})),
    ] {
        let mut inputs =
            json!({"record_type": "variant", "name": format!("other{n}"), "data_type": data_type});
        inputs
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        refused(
            &run(&g, "field.add", inputs, &format!("t{n}")).await,
            ErrorCode::Invalid,
            &[&format!("other{n}"), "a text or a choice"],
        );
    }
    for (key, inputs, words) in [
        (
            "required",
            json!({"record_type": "variant", "name": "fit", "data_type": "text", "required": true}),
            ["fit", "required"],
        ),
        (
            "default",
            json!({"record_type": "variant", "name": "fit", "data_type": "text", "default": "regular"}),
            ["fit", "default"],
        ),
        (
            "cost",
            json!({"record_type": "variant", "name": "fit", "data_type": "text", "field_class": "cost"}),
            ["fit", "cost"],
        ),
        (
            "personal",
            json!({"record_type": "variant", "name": "fit", "data_type": "text", "field_class": "personal"}),
            ["fit", "personal"],
        ),
    ] {
        refused(
            &run(&g, "field.add", inputs, key).await,
            ErrorCode::Invalid,
            &words,
        );
    }
    // and none of them came in by a change afterwards
    for (key, inputs, words) in [
        (
            "u-required",
            json!({"record_type": "variant", "name": "colour", "required": true}),
            ["colour", "required"],
        ),
        (
            "u-default",
            json!({"record_type": "variant", "name": "colour", "default": "black"}),
            ["colour", "default"],
        ),
        (
            "u-cost",
            json!({"record_type": "variant", "name": "colour", "field_class": "cost"}),
            ["colour", "cost"],
        ),
    ] {
        refused(
            &run(&g, "field.update", inputs, key).await,
            ErrorCode::Invalid,
            &words,
        );
    }
}

/// FSH-005: a season put on a variant, the item having a field `season`.
#[tokio::test]
async fn fsh_005_a_season_put_on_a_variant_is_refused() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    // before the item has a field season, the attribute is free, as it always was
    ok(
        &g,
        "variant.add",
        json!({"item": "SHOE", "sku": "SHOE-37", "attributes": {"season": "SS27"}}),
        "v-37",
    )
    .await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "season", "data_type": "choice", "allowed_values": ["SS27", "AW27"]}),
        "f-season",
    )
    .await;
    refused(
        &run(
            &g,
            "variant.add",
            json!({"item": "SHOE", "sku": "SHOE-39", "attributes": {"season": "SS27"}}),
            "v-39",
        )
        .await,
        ErrorCode::Invalid,
        &["season is a field of the item, not of a variant"],
    );
    assert_eq!(variants(&db, "SHOE-39").await, 0, "nothing written");
    refused(
        &run(
            &g,
            "item.add",
            json!({"code": "BOOT", "name": "Boot", "variants": [
                {"sku": "BOOT-40", "attributes": {"size": "40"}},
                {"sku": "BOOT-41", "attributes": {"season": "AW27"}}
            ]}),
            "i-boot",
        )
        .await,
        ErrorCode::Invalid,
        &["season is a field of the item, not of a variant"],
    );
    assert_eq!(variants(&db, "BOOT-40").await, 0, "nothing written");
    // the season is the item's, where it is taken
    ok(
        &g,
        "item.add",
        json!({"code": "BOOT", "name": "Boot", "season": "AW27", "variants": [{"sku": "BOOT-40"}]}),
        "i-boot-2",
    )
    .await;
    // a party's field of the same name does not stop a variant's attribute: only the item's fields do
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "fit", "data_type": "text"}),
        "f-party-fit",
    )
    .await;
    ok(
        &g,
        "variant.add",
        json!({"item": "SHOE", "sku": "SHOE-40", "attributes": {"fit": "wide"}}),
        "v-40",
    )
    .await;
}

#[tokio::test]
async fn a_declared_attribute_s_value_is_checked() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(&g, "field.add", size(), "f-size").await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "variant", "name": "colour", "data_type": "text"}),
        "f-colour",
    )
    .await;
    refused(
        &run(
            &g,
            "variant.add",
            json!({"item": "SHOE", "sku": "SHOE-41", "attributes": {"size": "41"}}),
            "v-41",
        )
        .await,
        ErrorCode::Invalid,
        &["size", "38 or 39 or 40", "41"],
    );
    refused(
        &run(
            &g,
            "variant.add",
            json!({"item": "SHOE", "sku": "SHOE-39B", "attributes": {"size": "39", "colour": "  "}}),
            "v-blank",
        )
        .await,
        ErrorCode::Invalid,
        &["colour"],
    );
    assert_eq!(
        variants(&db, "SHOE-41").await + variants(&db, "SHOE-39B").await,
        0
    );
    ok(
        &g,
        "variant.add",
        json!({"item": "SHOE", "sku": "SHOE-39", "attributes": {"size": "39", "colour": "black", "fit": "wide"}}),
        "v-39",
    )
    .await;
    // retired, its attribute takes no new value; restored, it does again
    ok(
        &g,
        "field.retire",
        json!({"record_type": "variant", "name": "colour"}),
        "r-colour",
    )
    .await;
    refused(
        &run(
            &g,
            "variant.add",
            json!({"item": "SHOE", "sku": "SHOE-40", "attributes": {"colour": "tan"}}),
            "v-40",
        )
        .await,
        ErrorCode::Invalid,
        &["colour", "retired"],
    );
    ok(
        &g,
        "field.restore",
        json!({"record_type": "variant", "name": "colour"}),
        "s-colour",
    )
    .await;
    ok(
        &g,
        "variant.add",
        json!({"item": "SHOE", "sku": "SHOE-40", "attributes": {"colour": "tan"}}),
        "v-40-2",
    )
    .await;
}

/// An item field and a variant field never share a live name: at add, rename and restore, either way round.
#[tokio::test]
async fn a_variant_field_and_an_item_field_never_share_a_live_name() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(&g, "field.add", size(), "f-size").await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "season", "data_type": "text"}),
        "f-season",
    )
    .await;
    // at add
    refused(
        &run(
            &g,
            "field.add",
            json!({"record_type": "item", "name": "size", "data_type": "text"}),
            "a-item",
        )
        .await,
        ErrorCode::Refused,
        &["size", "variant"],
    );
    refused(
        &run(
            &g,
            "field.add",
            json!({"record_type": "variant", "name": "season", "data_type": "text"}),
            "a-variant",
        )
        .await,
        ErrorCode::Refused,
        &["season", "item"],
    );
    // at rename: an item field renamed to a live variant field's name
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "grade", "data_type": "text"}),
        "f-grade",
    )
    .await;
    refused(
        &run(
            &g,
            "field.rename",
            json!({"record_type": "item", "name": "grade", "new_name": "size"}),
            "n-item",
        )
        .await,
        ErrorCode::Refused,
        &["size", "variant"],
    );
    // at restore, an item field: retired, a variant field takes its name, the item field is not restored
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "lining", "data_type": "text"}),
        "f-lining",
    )
    .await;
    ok(
        &g,
        "field.retire",
        json!({"record_type": "item", "name": "lining"}),
        "r-lining",
    )
    .await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "variant", "name": "lining", "data_type": "text"}),
        "f-v-lining",
    )
    .await;
    refused(
        &run(
            &g,
            "field.restore",
            json!({"record_type": "item", "name": "lining"}),
            "s-item",
        )
        .await,
        ErrorCode::Refused,
        &["lining", "variant"],
    );
    // at restore, a variant field: retired, an item field takes its name, the variant field is not restored
    ok(
        &g,
        "field.add",
        json!({"record_type": "variant", "name": "heel", "data_type": "text"}),
        "f-heel",
    )
    .await;
    ok(
        &g,
        "field.retire",
        json!({"record_type": "variant", "name": "heel"}),
        "r-heel",
    )
    .await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "heel", "data_type": "text"}),
        "f-i-heel",
    )
    .await;
    refused(
        &run(
            &g,
            "field.restore",
            json!({"record_type": "variant", "name": "heel"}),
            "s-variant",
        )
        .await,
        ErrorCode::Refused,
        &["heel", "item"],
    );
    // a retired field of the other kind is no clash: its name is free
    ok(
        &g,
        "field.retire",
        json!({"record_type": "item", "name": "season"}),
        "r-season",
    )
    .await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "variant", "name": "season", "data_type": "text"}),
        "f-v-season",
    )
    .await;
}

#[tokio::test]
async fn a_variant_field_keeps_its_name_and_its_type_while_held() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(&g, "field.add", size(), "f-size").await;
    refused(
        &run(
            &g,
            "field.rename",
            json!({"record_type": "variant", "name": "size", "new_name": "shoe_size"}),
            "n-size",
        )
        .await,
        ErrorCode::Invalid,
        &["size", "keeps its name"],
    );
    // a variant holds a colour: its type stays
    ok(
        &g,
        "field.add",
        json!({"record_type": "variant", "name": "colour", "data_type": "text"}),
        "f-colour",
    )
    .await;
    ok(
        &g,
        "variant.add",
        json!({"item": "SHOE", "sku": "SHOE-39", "attributes": {"colour": "black"}}),
        "v-39",
    )
    .await;
    refused(
        &run(
            &g,
            "field.update",
            json!({"record_type": "variant", "name": "colour", "data_type": "choice",
                   "allowed_values": ["black", "tan"]}),
            "u-colour",
        )
        .await,
        ErrorCode::Refused,
        &["colour", "stays text"],
    );
    // held by none, it changes
    ok(
        &g,
        "field.add",
        json!({"record_type": "variant", "name": "lining", "data_type": "text"}),
        "f-lining",
    )
    .await;
    ok(
        &g,
        "field.update",
        json!({"record_type": "variant", "name": "lining", "data_type": "choice",
               "allowed_values": ["leather", "textile"]}),
        "u-lining",
    )
    .await;
}

/// Variants held attributes freely before: a field is not added over values it would not take.
#[tokio::test]
async fn a_variant_field_is_not_added_over_values_it_would_not_take() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    for (sku, attributes) in [
        ("SHOE-41", json!({"size": "41", "colour": "black"})),
        ("SHOE-42", json!({"size": "42", "colour": " "})),
        ("SHOE-42W", json!({"size": "42"})),
        ("SHOE-43", json!({"size": "43"})),
        ("SHOE-XL", json!({"size": "XL"})),
    ] {
        ok(
            &g,
            "variant.add",
            json!({"item": "SHOE", "sku": sku, "attributes": attributes}),
            sku,
        )
        .await;
    }
    let reply = run(&g, "field.add", size(), "f-size").await;
    refused(
        &reply,
        ErrorCode::Refused,
        &["size", "5 variants", "41", "42", "43"],
    );
    let said = &reply.error_body().unwrap().message;
    assert!(!said.contains("XL"), "up to three of the values: {said}");
    refused(
        &run(
            &g,
            "field.add",
            json!({"record_type": "variant", "name": "colour", "data_type": "text"}),
            "f-colour",
        )
        .await,
        ErrorCode::Refused,
        &["colour", "1 variant"],
    );
    let listed = read(&g, "field.list", json!({"record_type": "variant"})).await;
    assert_eq!(listed["fields"], json!([]), "none added: {listed}");
    // a list that takes every value held is added
    ok(
        &g,
        "field.add",
        json!({"record_type": "variant", "name": "size", "data_type": "choice",
               "allowed_values": ["38", "41", "42", "43", "XL"]}),
        "f-size-2",
    )
    .await;
}

/// Below the gate: a variant written straight into its table is checked the same way.
#[tokio::test]
async fn the_database_keeps_the_attributes_checked() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(&g, "field.add", size(), "f-size").await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "season", "data_type": "text"}),
        "f-season",
    )
    .await;
    for (attributes, words) in [
        (json!({"size": "41"}), "41"),
        (json!({"season": "SS27"}), "season is a field of the item"),
    ] {
        let mut tx = db.owner.begin().await.unwrap();
        let said = sqlx::query(
            "insert into kernel.item_variant (business_id, item_id, sku, attributes, created_event_id) \
             select v.business_id, v.item_id, 'SHOE-X', $1, v.created_event_id \
               from kernel.item_variant v where v.sku = 'SHOE-38'",
        )
        .bind(&attributes)
        .execute(&mut *tx)
        .await
        .unwrap_err()
        .to_string();
        assert!(said.contains(words), "insert {attributes}: {said}");
        tx.rollback().await.unwrap();
        let mut tx = db.owner.begin().await.unwrap();
        let said =
            sqlx::query("update kernel.item_variant set attributes = $1 where sku = 'SHOE-38'")
                .bind(&attributes)
                .execute(&mut *tx)
                .await
                .unwrap_err()
                .to_string();
        assert!(said.contains(words), "update {attributes}: {said}");
        tx.rollback().await.unwrap();
    }
    // and a variant field written straight into the dictionary keeps its limits
    let mut tx = db.owner.begin().await.unwrap();
    let said = sqlx::query(
        "update foundation.field_def set data_type = 'whole', allowed_values = '[]' \
          where record_type = 'variant' and name = 'size'",
    )
    .execute(&mut *tx)
    .await
    .unwrap_err()
    .to_string();
    assert!(said.contains("size"), "{said}");
}
