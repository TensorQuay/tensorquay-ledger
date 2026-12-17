//! The list reads (milestone M7, task 8b: ACC-026, and `record.list` for EXD-004, EXD-005 and EXD-009's fields),
//! through the gate. Written before the code, from `docs/design/m7-shared-services.md`, "Task 8 in detail" and
//! "Task 8b: what reading the code settled".
//!
//! As these tests use them:
//!   account.list {kind?, unit?}: each account within sight: a location when its unit is, the whole business's money
//!     and boundary accounts to every holder of master-data-read; empty ones too. A unit filter takes the locations at
//!     that unit or under it, never widens sight, and refuses a unit the business does not have.
//!   record.list {type: party | item}: each record as it stands, its fields within the caller's classes, and
//!     `withheld`: each field of the type a class kept out, with the class.

use ledger_api::{CommandRequest, ErrorCode};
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

fn shoes(from: &str, to: &str, n: i64) -> Value {
    json!({"kind": "quantity", "lines": [
        {"account": from, "sku": "SHOE-38-BLK", "quantity": (-n).to_string()},
        {"account": to, "sku": "SHOE-38-BLK", "quantity": n.to_string()}
    ]})
}

/// The shop's tree, its locations, a receipt at each (J-000001 at Bugis, J-000002 at the warehouse), and its people:
/// `mgr` Manager at RETAIL, `wh` Manager at WHOLESALE, `staff` Staff at SHOP-BUGIS, `acct` Accountant.
async fn shop(g: &Gate) {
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
    for (code, kind, unit) in [
        ("LOC-BUGIS", "quantity", Some("SHOP-BUGIS")),
        ("LOC-WH", "quantity", Some("WHOLESALE")),
        ("BND-SUPPLIERS", "boundary", None),
        ("BND-CUSTOMERS", "boundary", None),
    ] {
        let mut inputs = json!({"code": code, "name": code, "kind": kind});
        if let Some(unit) = unit {
            inputs["unit"] = json!(unit);
        }
        ok(g, "account.add", inputs, code).await;
    }
    ok(
        g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38-BLK"}]}),
        "SHOE",
    )
    .await;
    ok(
        g,
        "journal.post",
        shoes("BND-SUPPLIERS", "LOC-BUGIS", 5),
        "receive-bugis",
    )
    .await;
    ok(
        g,
        "journal.post",
        shoes("BND-SUPPLIERS", "LOC-WH", 5),
        "receive-wh",
    )
    .await;
    for (code, role, units) in [
        ("mgr", "manager", Some("RETAIL")),
        ("wh", "manager", Some("WHOLESALE")),
        ("staff", "staff", Some("SHOP-BUGIS")),
        ("acct", "accountant", None),
    ] {
        ok(
            g,
            "actor.add",
            json!({"code": code, "kind": "person"}),
            &format!("a-{code}"),
        )
        .await;
        let mut grant = json!({"actor": code, "role": role});
        if let Some(unit) = units {
            grant["units"] = json!([unit]);
        }
        ok(g, "role.grant", grant, &format!("g-{code}")).await;
    }
}

fn inputs(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// A read as a person: its answer, or the code of its refusal.
async fn read(g: &Gate, who: &str, name: &str, given: Value) -> Result<Value, ErrorCode> {
    let reply = g.read_as(&person(who), name, &inputs(given)).await;
    match reply.error_body() {
        Some(error) => Err(error.code),
        None => Ok(reply.result_value().unwrap().clone()),
    }
}

/// The codes of the accounts a person's `account.list` gives.
async fn codes(g: &Gate, who: &str, given: Value) -> Vec<String> {
    let listed = read(g, who, "account.list", given.clone())
        .await
        .unwrap_or_else(|code| panic!("{who} account.list {given}: {code:?}"));
    listed["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|account| account["code"].as_str().unwrap().to_string())
        .collect()
}

/// ACC-026: the accounts within sight. `mgr` (RETAIL, over SHOP-BUGIS) sees Bugis's location and the business's two
/// boundaries; `wh` the warehouse's and the boundaries; the customers' boundary holds nothing and is listed all the
/// same. By kind and by unit as the accountant; a unit filter takes the units under it and never widens sight; an
/// unknown unit is refused (exit 4); a person with no grant is refused (exit 5).
#[tokio::test]
async fn acc_026_the_accounts_within_sight() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "actor.add",
        json!({"code": "nobody", "kind": "person"}),
        "a-nobody",
    )
    .await;

    assert_eq!(
        codes(&g, "mgr", json!({})).await,
        ["BND-CUSTOMERS", "BND-SUPPLIERS", "LOC-BUGIS"]
    );
    assert_eq!(
        codes(&g, "wh", json!({})).await,
        ["BND-CUSTOMERS", "BND-SUPPLIERS", "LOC-WH"]
    );
    let all = read(&g, "acct", "account.list", json!({})).await.unwrap();
    assert_eq!(
        all["accounts"],
        json!([
            {"code": "BND-CUSTOMERS", "name": "BND-CUSTOMERS", "kind": "boundary", "currency": null, "unit": null,
             "allow_negative": true},
            {"code": "BND-SUPPLIERS", "name": "BND-SUPPLIERS", "kind": "boundary", "currency": null, "unit": null,
             "allow_negative": true},
            {"code": "LOC-BUGIS", "name": "LOC-BUGIS", "kind": "quantity", "currency": null, "unit": "SHOP-BUGIS",
             "allow_negative": false},
            {"code": "LOC-WH", "name": "LOC-WH", "kind": "quantity", "currency": null, "unit": "WHOLESALE",
             "allow_negative": false},
        ]),
        "the empty boundary is there; each row as the design names it"
    );
    // by kind and by unit, as the accountant
    assert_eq!(
        codes(&g, "acct", json!({"kind": "quantity"})).await,
        ["LOC-BUGIS", "LOC-WH"]
    );
    assert_eq!(
        codes(&g, "acct", json!({"kind": "boundary"})).await,
        ["BND-CUSTOMERS", "BND-SUPPLIERS"]
    );
    assert_eq!(
        codes(&g, "acct", json!({"unit": "RETAIL"})).await,
        ["LOC-BUGIS"],
        "the units under RETAIL; the whole business's accounts have no unit"
    );
    assert_eq!(
        codes(&g, "acct", json!({"unit": "retail", "kind": "boundary"})).await,
        Vec::<String>::new()
    );
    // a unit filter never widens what one sees
    assert_eq!(
        codes(&g, "mgr", json!({"unit": "WHOLESALE"})).await,
        Vec::<String>::new()
    );
    assert_eq!(
        codes(&g, "mgr", json!({"unit": "SHOP-BUGIS"})).await,
        ["LOC-BUGIS"]
    );
    // refusals
    assert_eq!(
        read(&g, "acct", "account.list", json!({"unit": "NOWHERE"})).await,
        Err(ErrorCode::Invalid)
    );
    let said = g
        .read_as(
            &person("acct"),
            "account.list",
            &inputs(json!({"unit": "NOWHERE"})),
        )
        .await;
    assert!(
        said.error_body()
            .unwrap()
            .message
            .contains("there is no unit NOWHERE"),
        "{said:?}"
    );
    assert_eq!(
        read(&g, "nobody", "account.list", json!({})).await,
        Err(ErrorCode::Forbidden)
    );
}

fn because(given: Value, reason: &str) -> CommandRequest {
    CommandRequest {
        reason: Some(reason.into()),
        ..request(given)
    }
}

/// The people's records: a party field of class public and one of class personal; a person with a phone and an
/// email, an organisation whose name holds quotes, a duplicate merged into the person, and a party erased.
async fn parties(g: &Gate) {
    ok(
        g,
        "field.add",
        json!({"record_type": "party", "name": "tier", "data_type": "text", "field_class": "public"}),
        "f-tier",
    )
    .await;
    ok(
        g,
        "field.add",
        json!({"record_type": "party", "name": "nric_last4", "data_type": "text", "field_class": "personal"}),
        "f-nric",
    )
    .await;
    ok(
        g,
        "party.add",
        json!({"code": "P-MEI", "kind": "person", "name": "Mei, Tan", "phone": "+65 8000 0001",
               "email": "mei@example.com", "roles": ["customer"], "tier": "gold", "nric_last4": "123A"}),
        "p-mei",
    )
    .await;
    ok(
        g,
        "party.add",
        json!({"code": "P-ACME", "kind": "organisation", "name": "Acme \"Shoes\"",
               "roles": ["supplier", "customer"]}),
        "p-acme",
    )
    .await;
    ok(
        g,
        "party.add",
        json!({"code": "P-DUP", "kind": "person", "name": "Mei T", "roles": ["customer"]}),
        "p-dup",
    )
    .await;
    ok(
        g,
        "party.merge",
        json!({"survivor": "P-MEI", "duplicate": "P-DUP"}),
        "merge",
    )
    .await;
    ok(
        g,
        "party.add",
        json!({"code": "P-GONE", "kind": "person", "name": "Gone Away", "phone": "+65 8000 0009",
               "roles": ["customer"]}),
        "p-gone",
    )
    .await;
    let erased = g
        .run(
            "party.redact",
            &because(json!({"code": "P-GONE"}), "asked to be forgotten"),
            Some("erase"),
            false,
        )
        .await;
    assert!(erased.is_ok(), "{erased:?}");
}

async fn logged(db: &TestDb, actor: &str) -> Vec<String> {
    sqlx::query(
        "select coalesce(l.subject, '') from control.access_log l \
           join foundation.actor a on a.business_id = l.business_id and a.id = l.actor_id \
          where l.what = 'read-personal' and a.code = $1 order by l.seq",
    )
    .bind(actor)
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|row| row.get(0))
    .collect()
}

/// `record.list` of parties: as the owner, each party as it stands, by code, with the fields the import takes, its
/// own fields by name, `merged_into` and `redacted`; nothing withheld. Its personal values are logged, one line a
/// party (ACC-021). As the accountant (no class personal): no name, phone or email and no personal field in any row,
/// and `withheld` names each with its class; nothing logged.
#[tokio::test]
async fn record_list_gives_parties_within_the_caller_s_classes() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    parties(&g).await;

    let owner = g
        .read("record.list", &inputs(json!({"type": "party"})))
        .await;
    let owner = owner
        .result_value()
        .unwrap_or_else(|| panic!("{owner:?}"))
        .clone();
    assert_eq!(
        owner,
        json!({"type": "party", "records": [
            {"code": "P-ACME", "kind": "organisation", "name": "Acme \"Shoes\"", "roles": ["customer", "supplier"],
             "phone": null, "email": null, "fields": {}, "merged_into": null, "redacted": false},
            {"code": "P-DUP", "kind": "person", "name": "Mei T", "roles": ["customer"],
             "phone": null, "email": null, "fields": {}, "merged_into": "P-MEI", "redacted": false},
            {"code": "P-GONE", "kind": "person", "name": "[redacted]", "roles": ["customer"],
             "phone": null, "email": null, "fields": {}, "merged_into": null, "redacted": true},
            {"code": "P-MEI", "kind": "person", "name": "Mei, Tan", "roles": ["customer"],
             "phone": "+65 8000 0001", "email": "mei@example.com",
             "fields": {"nric_last4": "123A", "tier": "gold"}, "merged_into": null, "redacted": false},
        ], "withheld": []})
    );
    assert_eq!(
        logged(&db, "owner").await,
        ["party P-ACME", "party P-DUP", "party P-MEI"],
        "each party whose personal value was given, once; the erased one gives none"
    );

    let accountant = read(&g, "acct", "record.list", json!({"type": "party"}))
        .await
        .unwrap();
    let records = accountant["records"].as_array().unwrap();
    assert_eq!(records.len(), 4);
    for record in records {
        for field in ["name", "phone", "email"] {
            assert!(record.get(field).is_none(), "{field} given: {record}");
        }
        assert!(record["fields"].get("nric_last4").is_none(), "{record}");
    }
    assert_eq!(records[3]["fields"], json!({"tier": "gold"}));
    assert_eq!(
        accountant["withheld"],
        json!([
            {"field": "email", "class": "personal"},
            {"field": "name", "class": "personal"},
            {"field": "nric_last4", "class": "personal"},
            {"field": "phone", "class": "personal"},
        ])
    );
    assert!(
        logged(&db, "acct").await.is_empty(),
        "nothing personal was given"
    );
}

/// `record.list` of items: each item as it stands, by code, with its variants by SKU (barcode, attributes, status)
/// and its own fields; a field of a class the caller lacks is withheld. A type that is not a record is refused.
#[tokio::test]
async fn record_list_gives_items_with_their_variants() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "season", "data_type": "text", "field_class": "public"}),
        "f-season",
    )
    .await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "shelf_note", "data_type": "text", "field_class": "internal"}),
        "f-shelf",
    )
    .await;
    ok(
        &g,
        "item.add",
        json!({"code": "BOOT", "name": "Boot, \"Ranger\"", "unit": "pair", "season": "AW26",
               "shelf_note": "back room", "variants": [
                   {"sku": "BOOT-41-BRN", "attributes": {"size": "41"}},
                   {"sku": "BOOT-40-BRN", "barcode": "888001", "attributes": {"size": "40", "colour": "brown"}}]}),
        "boot",
    )
    .await;

    let owner = g
        .read("record.list", &inputs(json!({"type": "item"})))
        .await;
    let owner = owner
        .result_value()
        .unwrap_or_else(|| panic!("{owner:?}"))
        .clone();
    assert_eq!(
        owner,
        json!({"type": "item", "records": [
            {"code": "BOOT", "name": "Boot, \"Ranger\"", "kind": "good", "unit": "pair",
             "fields": {"season": "AW26", "shelf_note": "back room"}, "variants": [
                {"sku": "BOOT-40-BRN", "barcode": "888001", "attributes": {"colour": "brown", "size": "40"},
                 "status": "open"},
                {"sku": "BOOT-41-BRN", "barcode": null, "attributes": {"size": "41"}, "status": "open"}]},
            {"code": "SHOE", "name": "Shoe", "kind": "good", "unit": null, "fields": {}, "variants": [
                {"sku": "SHOE-38-BLK", "barcode": null, "attributes": {}, "status": "open"}]},
        ], "withheld": []})
    );
    let accountant = read(&g, "acct", "record.list", json!({"type": "item"}))
        .await
        .unwrap();
    assert_eq!(
        accountant["records"][0]["fields"],
        json!({"season": "AW26"})
    );
    assert_eq!(
        accountant["withheld"],
        json!([{"field": "shelf_note", "class": "internal"}])
    );
    assert_eq!(
        read(&g, "acct", "record.list", json!({"type": "account"})).await,
        Err(ErrorCode::Invalid)
    );
}

/// A list is never cut: more records than the limit a file holds (`LEDGER_EXPORT_MAX_ROWS`, here 3) is refused,
/// naming the limit; at the limit, the list is whole.
#[tokio::test]
async fn a_list_longer_than_the_limit_is_refused_never_cut() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    parties(&g).await;
    let limited = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_export_max_rows(3);
    let said = limited
        .read("record.list", &inputs(json!({"type": "party"})))
        .await;
    let error = said.error_body().unwrap_or_else(|| panic!("{said:?}"));
    assert_eq!(error.code, ErrorCode::Invalid);
    assert!(error.message.contains("more than 3"), "{}", error.message);
    let accounts = limited.read("account.list", &Map::new()).await;
    assert!(
        accounts
            .error_body()
            .unwrap()
            .message
            .contains("more than 3"),
        "four accounts: {accounts:?}"
    );
    let whole = limited
        .read("account.list", &inputs(json!({"kind": "boundary"})))
        .await;
    assert_eq!(
        whole.result_value().unwrap()["accounts"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}
