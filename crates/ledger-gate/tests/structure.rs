//! Tests of the organisation tree (milestone M3, task 1: cases ORG-002, ORG-004, ORG-005, ORG-006, ORG-012, ORG-013),
//! through the gate. Written before the code, from `docs/design/m3-access-structure.md`.
//!
//! As these tests use them:
//!   unit.add    {code, name, kind?, under?}   a unit under another (the root `ROOT` when `under` is left out)
//!   unit.update {unit, name?, kind?}          the code never changes
//!   unit.move   {unit, under}
//!   unit.close  {unit}
//!   unit.list   (read)                        every unit: code, name, kind, parent, status, depth; root first
//!   account.add {.., unit?}                   a quantity account (a location) belongs to a unit, `ROOT` if none is
//!                                             given; a money or boundary account belongs to the whole business
//!   journal.post {.., unit?, lines[].unit?}   the document's unit: the one given, else the nearest unit holding
//!                                             every location the lines touch, else `ROOT`; its reply names it
//!   document.get {number}                     shows `unit`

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

fn refused_by(reply: &Reply, rule: &str) {
    let error = reply
        .error_body()
        .unwrap_or_else(|| panic!("refused by {rule}: {reply:?}"));
    assert_eq!(error.code, ErrorCode::Refused, "{reply:?}");
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some(rule),
        "{reply:?}"
    );
}

fn invalid(reply: &Reply) {
    let error = reply
        .error_body()
        .unwrap_or_else(|| panic!("invalid: {reply:?}"));
    assert_eq!(error.code, ErrorCode::Invalid, "{reply:?}");
}

async fn read(g: &Gate, name: &str, inputs: Value) -> Value {
    let reply = g
        .read(name, inputs.as_object().unwrap_or(&Map::new()))
        .await;
    assert!(reply.is_ok(), "{name}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn units(g: &Gate) -> Vec<(String, String, String)> {
    let listed = read(g, "unit.list", json!({})).await;
    listed["units"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| {
            (
                u["code"].as_str().unwrap().to_string(),
                u["parent"].as_str().unwrap_or("-").to_string(),
                u["status"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// The shop world's tree (fixtures, section 2.1): ROOT; RETAIL under it; SHOP-BUGIS under RETAIL; WHOLESALE under
/// ROOT. LOC-BUGIS in SHOP-BUGIS, LOC-WH in WHOLESALE, the boundaries and the money accounts of the whole business.
async fn shop(g: &Gate) {
    ok(
        g,
        "unit.add",
        json!({"code": "RETAIL", "name": "Retail", "kind": "division"}),
        "u1",
    )
    .await;
    ok(
        g,
        "unit.add",
        json!({"code": "SHOP-BUGIS", "name": "Bugis shop", "kind": "shop", "under": "RETAIL"}),
        "u2",
    )
    .await;
    ok(
        g,
        "unit.add",
        json!({"code": "WHOLESALE", "name": "Wholesale", "kind": "division"}),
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
    for code in ["CASH", "SALES"] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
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
}

fn shoes(from: &str, to: &str, n: i64) -> Value {
    json!({"kind": "quantity", "lines": [
        {"account": from, "sku": "SHOE-38-BLK", "quantity": (-n).to_string()},
        {"account": to, "sku": "SHOE-38-BLK", "quantity": n.to_string()}
    ]})
}

async fn unit_of(g: &Gate, number: &str) -> String {
    read(g, "document.get", json!({"number": number})).await["document"]["unit"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn a_business_is_born_with_its_root_and_units_build_a_tree() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    assert_eq!(
        units(&g).await,
        [("ROOT".into(), "-".into(), "open".into())],
        "the root comes with the business"
    );
    shop(&g).await;
    assert_eq!(
        units(&g).await,
        [
            ("ROOT".into(), "-".into(), "open".into()),
            ("RETAIL".into(), "ROOT".into(), "open".into()),
            ("SHOP-BUGIS".into(), "RETAIL".into(), "open".into()),
            ("WHOLESALE".into(), "ROOT".into(), "open".into()),
        ]
    );
    let renamed = ok(
        &g,
        "unit.update",
        json!({"unit": "SHOP-BUGIS", "name": "Bugis Junction shop"}),
        "u4",
    )
    .await;
    assert_eq!(renamed["code"], "SHOP-BUGIS", "{renamed}");
    let listed = read(&g, "unit.list", json!({})).await;
    assert!(
        listed.to_string().contains("Bugis Junction shop"),
        "{listed}"
    );

    refused_by(
        &run(
            &g,
            "unit.add",
            json!({"code": "RETAIL", "name": "Again"}),
            "u5",
        )
        .await,
        "record.code-unique",
    );
    invalid(
        &run(
            &g,
            "unit.add",
            json!({"code": "POPUP", "name": "Pop-up", "under": "NOWHERE"}),
            "u6",
        )
        .await,
    );
    invalid(
        &run(
            &g,
            "unit.add",
            json!({"code": "bad code", "name": "Bad"}),
            "u7",
        )
        .await,
    );
}

#[tokio::test]
async fn a_location_belongs_to_a_unit_and_money_to_the_whole_business() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "account.add",
        json!({"code": "LOC-SPARE", "name": "Spare room", "kind": "quantity"}),
        "a1",
    )
    .await;
    let unit: String = sqlx::query_scalar(
        "select u.code from kernel.account a join foundation.org_unit u on u.business_id = a.business_id and u.id = a.org_unit_id \
          where a.code = 'LOC-SPARE'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(unit, "ROOT", "a location with no unit given is the root's");
    invalid(&run(&g, "account.add", json!({"code": "CASH", "name": "Cash", "kind": "money", "currency": "SGD", "unit": "ROOT"}), "a2").await);
    invalid(
        &run(
            &g,
            "account.add",
            json!({"code": "LOC-X", "name": "X", "kind": "quantity", "unit": "NOWHERE"}),
            "a3",
        )
        .await,
    );
}

#[tokio::test]
async fn org_002_a_document_takes_the_unit_of_its_locations_or_the_root() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    // J-000001 received at LOC-BUGIS, J-000002 at LOC-WH
    assert_eq!(unit_of(&g, "J-000001").await, "SHOP-BUGIS");
    assert_eq!(unit_of(&g, "J-000002").await, "WHOLESALE");
    let sale = ok(
        &g,
        "journal.post",
        json!({"kind": "money", "lines": [
            {"account": "CASH", "amount_minor": 6000, "currency": "SGD"},
            {"account": "SALES", "amount_minor": -6000, "currency": "SGD"}
        ]}),
        "cash",
    )
    .await;
    assert_eq!(sale["unit"], "ROOT", "no location: the root. {sale}");
    let transfer = ok(
        &g,
        "journal.post",
        shoes("LOC-WH", "LOC-BUGIS", 2),
        "transfer",
    )
    .await;
    assert_eq!(
        transfer["unit"], "ROOT",
        "two units: the nearest that holds both. {transfer}"
    );
    let mut given = shoes("LOC-BUGIS", "BND-CUSTOMERS", 1);
    given["unit"] = json!("RETAIL");
    let sold = ok(&g, "journal.post", given, "given").await;
    assert_eq!(
        sold["unit"], "RETAIL",
        "a unit given that holds the location. {sold}"
    );

    // the entries and their lines carry the document's unit
    let off: i64 = sqlx::query_scalar(
        "select count(*) from kernel.entry_line l join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id \
           join kernel.document d on d.business_id = e.business_id and d.id = e.document_id \
          where l.org_unit_id <> d.org_unit_id or e.org_unit_id <> d.org_unit_id",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(off, 0, "every entry and line is in its document's unit");
}

#[tokio::test]
async fn org_012_a_line_belongs_to_its_documents_unit() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let mut named = shoes("LOC-BUGIS", "BND-CUSTOMERS", 1);
    named["unit"] = json!("SHOP-BUGIS");
    named["lines"][0]["unit"] = json!("WHOLESALE");
    invalid(&run(&g, "journal.post", named, "line-unit").await);
    // a unit given that does not hold a location the lines touch
    let mut elsewhere = shoes("LOC-WH", "BND-CUSTOMERS", 1);
    elsewhere["unit"] = json!("SHOP-BUGIS");
    invalid(&run(&g, "journal.post", elsewhere, "elsewhere").await);
    // a line naming its own document's unit is fine
    let mut same = shoes("LOC-BUGIS", "BND-CUSTOMERS", 1);
    same["lines"][0]["unit"] = json!("SHOP-BUGIS");
    ok(&g, "journal.post", same, "same").await;
}

#[tokio::test]
async fn org_004_a_unit_moves_and_its_documents_keep_their_unit() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "unit.move",
        json!({"unit": "SHOP-BUGIS", "under": "WHOLESALE"}),
        "move",
    )
    .await;
    assert!(
        units(&g)
            .await
            .contains(&("SHOP-BUGIS".into(), "WHOLESALE".into(), "open".into()))
    );
    assert_eq!(
        unit_of(&g, "J-000001").await,
        "SHOP-BUGIS",
        "the document keeps its unit"
    );
    let (command, inputs): (String, Value) =
        sqlx::query_as("select command, inputs from kernel.event order by seq desc limit 1")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(command, "unit.move", "the move is an event");
    assert_eq!(inputs["under"], "WHOLESALE", "{inputs}");
    // everything under the moved unit moved with it: its path begins with its new parent's
    let paths_ok: bool = sqlx::query_scalar(
        "select bool_and(starts_with(c.path, p.path)) from foundation.org_unit c join foundation.org_unit p \
            on p.business_id = c.business_id and p.id = c.parent_id",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(paths_ok, "every unit's path begins with its parent's");

    // a unit with units under it moves with all of them: RETAIL, holding SHOP-ORCHARD, moves under WHOLESALE
    ok(
        &g,
        "unit.add",
        json!({"code": "SHOP-ORCHARD", "name": "Orchard", "under": "RETAIL"}),
        "orchard",
    )
    .await;
    ok(
        &g,
        "unit.move",
        json!({"unit": "RETAIL", "under": "WHOLESALE"}),
        "move-retail",
    )
    .await;
    let under_wholesale: bool = sqlx::query_scalar(
        "select starts_with(o.path, w.path) from foundation.org_unit o, foundation.org_unit w \
          where o.code = 'SHOP-ORCHARD' and w.code = 'WHOLESALE'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(under_wholesale, "what is under a moved unit moves with it");
}

#[tokio::test]
async fn org_005_a_unit_with_an_open_document_cannot_close_and_a_closed_one_takes_nothing_new() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let mut hold = shoes("LOC-BUGIS", "BND-CUSTOMERS", 1);
    hold["pending"] = json!(true);
    let held = ok(&g, "journal.post", hold, "hold").await;
    refused_by(
        &run(&g, "unit.close", json!({"unit": "SHOP-BUGIS"}), "close-1").await,
        "unit.open-documents",
    );
    ok(&g, "hold.void", json!({"hold": "hold"}), "void").await;
    // nor one with goods in it, which nothing would get out again (M8)
    refused_by(
        &run(
            &g,
            "unit.close",
            json!({"unit": "SHOP-BUGIS"}),
            "close-full",
        )
        .await,
        "unit.goods",
    );
    ok(
        &g,
        "journal.post",
        shoes("LOC-BUGIS", "BND-SUPPLIERS", 5),
        "emptied",
    )
    .await;
    ok(&g, "unit.close", json!({"unit": "SHOP-BUGIS"}), "close-2").await;
    assert!(
        units(&g)
            .await
            .contains(&("SHOP-BUGIS".into(), "RETAIL".into(), "closed".into()))
    );
    refused_by(
        &run(
            &g,
            "journal.post",
            shoes("LOC-BUGIS", "BND-CUSTOMERS", 1),
            "after",
        )
        .await,
        "unit.closed",
    );
    refused_by(
        &run(
            &g,
            "unit.add",
            json!({"code": "SHOP-POPUP", "name": "Pop-up", "under": "SHOP-BUGIS"}),
            "under-closed",
        )
        .await,
        "unit.closed",
    );
    // each of the two checks on its own: a location of the closed unit under a document of an open unit; and a
    // document in the closed unit that touches no location
    let mut through_parent = shoes("LOC-BUGIS", "BND-CUSTOMERS", 1);
    through_parent["unit"] = json!("RETAIL");
    let reply = run(&g, "journal.post", through_parent, "through-parent").await;
    refused_by(&reply, "unit.closed");
    // said of the paper before it is made, not of its lines after (0088 asks those again)
    assert!(
        reply
            .error_body()
            .unwrap()
            .message
            .contains("takes no new document"),
        "{reply:?}"
    );
    refused_by(
        &run(
            &g,
            "journal.post",
            json!({"kind": "money", "unit": "SHOP-BUGIS", "lines": [
                {"account": "CASH", "amount_minor": 100, "currency": "SGD"},
                {"account": "SALES", "amount_minor": -100, "currency": "SGD"}
            ]}),
            "money-in-closed",
        )
        .await,
        "unit.closed",
    );
    // its history stays
    assert_eq!(
        unit_of(&g, held["document"].as_str().unwrap()).await,
        "SHOP-BUGIS"
    );
    // a unit with an open unit under it cannot close
    ok(
        &g,
        "unit.add",
        json!({"code": "SHOP-ORCHARD", "name": "Orchard", "under": "RETAIL"}),
        "orchard",
    )
    .await;
    refused_by(
        &run(&g, "unit.close", json!({"unit": "RETAIL"}), "close-retail").await,
        "unit.open-children",
    );
}

#[tokio::test]
async fn org_015_a_closed_unit_is_opened_again() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "journal.post",
        shoes("LOC-BUGIS", "BND-SUPPLIERS", 5),
        "emptied",
    )
    .await;
    let still = ok(&g, "unit.open", json!({"unit": "SHOP-BUGIS"}), "open-0").await;
    assert_eq!(still["status"], "open");
    assert!(
        still.get("closed_since").is_none(),
        "it was never closed: {still}"
    );
    ok(&g, "unit.close", json!({"unit": "SHOP-BUGIS"}), "close-1").await;
    ok(&g, "unit.close", json!({"unit": "RETAIL"}), "close-2").await;
    // under a closed one it would be open and take nothing that its division sees
    refused_by(
        &run(&g, "unit.open", json!({"unit": "SHOP-BUGIS"}), "open-1").await,
        "unit.closed",
    );
    let division = ok(&g, "unit.open", json!({"unit": "RETAIL"}), "open-2").await;
    // closed again while it is closed, said and not refused: that isn't since when
    ok(&g, "unit.close", json!({"unit": "SHOP-BUGIS"}), "close-3").await;
    let since = |opened: Value, key: &'static str| {
        let owner = db.owner.clone();
        async move {
            let right: bool = sqlx::query_scalar(
                "select recorded_at = $1::timestamptz from kernel.event where idempotency_key = $2",
            )
            .bind(opened["closed_since"].as_str().unwrap())
            .bind(key)
            .fetch_one(&owner)
            .await
            .unwrap();
            assert!(right, "{key}: {opened}");
        }
    };
    // the division by its own close: its shop was closed before it
    since(division, "close-2").await;
    let opened = ok(&g, "unit.open", json!({"unit": "SHOP-BUGIS"}), "open-3").await;
    since(opened, "close-1").await;
    ok(
        &g,
        "journal.post",
        shoes("BND-SUPPLIERS", "LOC-BUGIS", 2),
        "again",
    )
    .await;
    ok(
        &g,
        "journal.post",
        shoes("LOC-BUGIS", "BND-SUPPLIERS", 2),
        "and-out",
    )
    .await;
    // a second time round: since the second close, not the first
    ok(&g, "unit.close", json!({"unit": "SHOP-BUGIS"}), "close-4").await;
    let opened = ok(&g, "unit.open", json!({"unit": "SHOP-BUGIS"}), "open-5").await;
    since(opened, "close-4").await;
    invalid(&run(&g, "unit.open", json!({"unit": "NOWHERE"}), "open-4").await);
}

#[tokio::test]
async fn org_006_a_unit_cannot_move_under_itself_or_below() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    refused_by(
        &run(
            &g,
            "unit.move",
            json!({"unit": "RETAIL", "under": "SHOP-BUGIS"}),
            "m1",
        )
        .await,
        "unit.no-cycle",
    );
    refused_by(
        &run(
            &g,
            "unit.move",
            json!({"unit": "RETAIL", "under": "RETAIL"}),
            "m2",
        )
        .await,
        "unit.no-cycle",
    );
}

#[tokio::test]
async fn org_013_the_root_stays() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    refused_by(
        &run(&g, "unit.close", json!({"unit": "ROOT"}), "r1").await,
        "unit.root",
    );
    refused_by(
        &run(
            &g,
            "unit.move",
            json!({"unit": "ROOT", "under": "RETAIL"}),
            "r2",
        )
        .await,
        "unit.root",
    );
}

#[tokio::test]
async fn every_change_to_the_tree_raises_the_access_epoch() {
    // the epoch is what keeps cached access fresh (design, section 6.2): a move changes who sees what
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let epoch = || async {
        sqlx::query_scalar::<_, i64>("select value from foundation.access_epoch")
            .fetch_one(&db.owner)
            .await
            .unwrap()
    };
    let before = epoch().await;
    ok(
        &g,
        "unit.add",
        json!({"code": "RETAIL", "name": "Retail"}),
        "e1",
    )
    .await;
    let added = epoch().await;
    ok(
        &g,
        "unit.add",
        json!({"code": "WHOLESALE", "name": "Wholesale"}),
        "e2",
    )
    .await;
    ok(
        &g,
        "unit.move",
        json!({"unit": "WHOLESALE", "under": "RETAIL"}),
        "e3",
    )
    .await;
    let moved = epoch().await;
    ok(&g, "unit.close", json!({"unit": "WHOLESALE"}), "e4").await;
    let closed = epoch().await;
    assert!(
        before < added && added < moved && moved < closed,
        "{before} {added} {moved} {closed}"
    );
}
