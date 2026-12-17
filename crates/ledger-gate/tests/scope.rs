//! Tests of scope (milestone M3, task 5: cases ACC-004, ACC-019, ORG-001, ORG-007), through the gate and straight at
//! the database. Written before the code, from `docs/design/m3-access-structure.md`, sections 5.3 and 6.1.
//!
//! As these tests use them:
//!   Gate::session(principal) -> a transaction of the service role with the session the gate sets for that principal:
//!     its business, its actor, and what it may see (everything, or the units of its grants and all under them; and
//!     its own records, where a role is scoped so). Row-level security reads only that session.
//!   Reads (document.get, balance.list) see what the session sees: a document out of reach is "not found".
//!   A command that lands in a unit no grant of its permission covers is refused: exit 5, access.not-permitted.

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

async fn found(g: &Gate, who: &str, number: &str) -> bool {
    let mut inputs = Map::new();
    inputs.insert("number".into(), json!(number));
    let reply = g.read_as(&person(who), "document.get", &inputs).await;
    assert!(reply.is_ok(), "{who} reads {number}: {reply:?}");
    reply.result_value().unwrap()["found"] == json!(true)
}

#[tokio::test]
async fn org_001_a_grant_at_a_unit_reaches_everything_under_it_and_nothing_else() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    assert!(found(&g, "mgr", "J-000001").await, "Bugis is under RETAIL");
    assert!(!found(&g, "mgr", "J-000002").await, "the warehouse is not");
    assert!(
        found(&g, "acct", "J-000002").await,
        "the accountant sees everything"
    );
    // balances: a location of another unit is not there; what belongs to the whole business is
    let balances = g.read_as(&person("mgr"), "balance.list", &Map::new()).await;
    let text = balances.result_value().unwrap().to_string();
    assert!(
        text.contains("LOC-BUGIS") && !text.contains("LOC-WH") && text.contains("BND-SUPPLIERS"),
        "{text}"
    );
}

#[tokio::test]
async fn org_007_a_grant_follows_the_tree_as_it_is_now() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    assert!(found(&g, "mgr", "J-000001").await);
    ok(
        &g,
        "unit.move",
        json!({"unit": "SHOP-BUGIS", "under": "WHOLESALE"}),
        "move",
    )
    .await;
    assert!(
        !found(&g, "mgr", "J-000001").await,
        "Bugis is no longer under RETAIL"
    );
    assert!(
        found(&g, "wh", "J-000001").await,
        "a grant at WHOLESALE now reaches it"
    );
}

#[tokio::test]
async fn acc_004_a_wrong_query_returns_only_what_the_actor_may_see() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    // the service's own role, with the session the gate sets for staff, asks for everything
    let mut tx = g
        .session(&person("staff"))
        .await
        .expect("a session for staff");
    let numbers: Vec<String> =
        sqlx::query_scalar("select number from kernel.document order by number")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
    assert_eq!(numbers, ["J-000001"], "only the documents of SHOP-BUGIS");
    let lines: i64 = sqlx::query_scalar(
        "select count(*) from kernel.entry_line l join kernel.account a on a.business_id = l.business_id and a.id = l.account_id \
          where a.code = 'LOC-WH'",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(lines, 0, "no line of the warehouse");
    tx.rollback().await.unwrap();
    // no session at all: nothing
    let none: i64 = sqlx::query_scalar("select count(*) from kernel.document")
        .fetch_one(&db.app)
        .await
        .unwrap();
    assert_eq!(
        none, 0,
        "without a session the service role sees no document"
    );
}

#[tokio::test]
async fn acc_019_own_records_only() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "role.add",
        json!({"code": "clerk", "name": "Clerk", "for_kind": "person"}),
        "r1",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "clerk", "resource": "command:journal.post", "scope": "all"}),
        "r2",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "clerk", "resource": "read:document.get", "scope": "own"}),
        "r3",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "clerk", "kind": "person"}),
        "r4",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "clerk", "role": "clerk"}),
        "r5",
    )
    .await;
    let posted = g
        .run_as(
            &person("clerk"),
            "journal.post",
            &request(shoes("LOC-BUGIS", "BND-CUSTOMERS", 1)),
            Some("c1"),
            false,
        )
        .await;
    assert!(posted.is_ok(), "{posted:?}");
    let own = posted.result_value().unwrap()["document"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(found(&g, "clerk", &own).await, "its own document");
    assert!(
        !found(&g, "clerk", "J-000001").await,
        "one the owner made is not found"
    );
}

#[tokio::test]
async fn a_command_cannot_land_outside_its_grants() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let mgr = person("mgr");
    let inside = g
        .run_as(
            &mgr,
            "journal.post",
            &request(shoes("LOC-BUGIS", "BND-CUSTOMERS", 1)),
            Some("m1"),
            false,
        )
        .await;
    assert!(inside.is_ok(), "in RETAIL: {inside:?}");
    let outside = g
        .run_as(
            &mgr,
            "journal.post",
            &request(shoes("LOC-WH", "BND-CUSTOMERS", 1)),
            Some("m2"),
            false,
        )
        .await;
    let error = outside
        .error_body()
        .unwrap_or_else(|| panic!("refused: {outside:?}"));
    assert_eq!(
        (error.code, error.rule.as_ref().map(|r| r.id.as_str())),
        (ErrorCode::Forbidden, Some("access.not-permitted"))
    );
    let written: i64 =
        sqlx::query_scalar("select count(*) from kernel.event where idempotency_key = 'm2'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(written, 0, "nothing was written");
    // a transfer between the two lands at their common unit, the root, which the manager's grant does not cover
    let transfer = g
        .run_as(
            &mgr,
            "journal.post",
            &request(shoes("LOC-BUGIS", "LOC-WH", 1)),
            Some("m3"),
            false,
        )
        .await;
    assert_eq!(transfer.exit_code(), 5, "{transfer:?}");
    // and a preview is refused the same way
    let preview = g
        .run_as(
            &mgr,
            "journal.post",
            &request(shoes("LOC-WH", "BND-CUSTOMERS", 1)),
            None,
            true,
        )
        .await;
    assert_eq!(preview.exit_code(), 5, "{preview:?}");
}

#[tokio::test]
async fn a_command_on_the_tree_lands_in_the_units_it_names() {
    // Found by a break of M4, task 1: a command on the tree writes no entry, so where it lands is the units it names
    // (and the root, for a new unit given no parent), and those must be within reach. No starter role holds the
    // configuration group at one unit, so no test had looked.
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "role.add",
        json!({"code": "branch-admin", "name": "Branch admin", "for_kind": "person"}),
        "r1",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "branch-admin", "resource": "group:configuration", "scope": "unit"}),
        "r2",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "ra", "kind": "person"}),
        "r3",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "ra", "role": "branch-admin", "units": ["RETAIL"]}),
        "r4",
    )
    .await;
    let ra = person("ra");
    let inside = g
        .run_as(
            &ra,
            "unit.add",
            &request(json!({"code": "SHOP-TAMPINES", "name": "Tampines", "under": "RETAIL"})),
            Some("t1"),
            false,
        )
        .await;
    assert!(inside.is_ok(), "under RETAIL: {inside:?}");
    for (key, inputs) in [
        (
            "t2",
            json!({"code": "SHOP-JURONG", "name": "Jurong", "under": "WHOLESALE"}),
        ),
        ("t3", json!({"code": "OUTLET", "name": "Outlet"})),
    ] {
        let outside = g
            .run_as(&ra, "unit.add", &request(inputs.clone()), Some(key), false)
            .await;
        let error = outside
            .error_body()
            .unwrap_or_else(|| panic!("refused: {inputs} {outside:?}"));
        assert_eq!(
            (error.code, error.rule.as_ref().map(|r| r.id.as_str())),
            (ErrorCode::Forbidden, Some("access.not-permitted")),
            "{inputs}"
        );
    }
    let moved = g
        .run_as(
            &ra,
            "unit.move",
            &request(json!({"unit": "SHOP-BUGIS", "under": "WHOLESALE"})),
            Some("t4"),
            false,
        )
        .await;
    assert_eq!(moved.exit_code(), 5, "out of reach: {moved:?}");
    let written: i64 = sqlx::query_scalar(
        "select count(*) from kernel.event where idempotency_key in ('t2', 't3', 't4')",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(written, 0, "nothing refused was written");
}
