//! Tests of the cache of principals (milestone M4, task 2: M3's deferral). Written before the code, from
//! `docs/design/m4-gate-tql.md`, section 6.3.
//!
//! As these tests use them:
//!   Gate::authenticate(bearer) signs in through a cache of principals, keyed by the credential's id: what the
//!     credential belongs to, a digest of its secret, its expiry, and the actor's (and its person's) grants with
//!     their dates, units, limits and classes. Each request reads the business's access epoch and the database's
//!     clock in one query; an entry made under another epoch is rebuilt. Time windows (a credential's expiry, a
//!     grant's dates) are checked against that clock on every request, so they need no change of the epoch.
//!   Gate::principal_cache() -> CacheStats { entries, hits, misses }: how the cache has served, for tests and the
//!     service's own report.
//!   Nothing a cache entry holds outlives a change to access: every case of M3 holds with the cache on.

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::Gate;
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

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// The shop with `staff` (role staff at the root) and a credential for it.
async fn staff(g: &Gate) -> (String, String) {
    ok(
        g,
        "actor.add",
        json!({"code": "staff", "kind": "person"}),
        "a1",
    )
    .await;
    ok(
        g,
        "role.grant",
        json!({"actor": "staff", "role": "staff"}),
        "g1",
    )
    .await;
    let issued = ok(
        g,
        "credential.issue",
        json!({"actor": "staff", "label": "till"}),
        "c1",
    )
    .await;
    (
        issued["credential"].as_str().unwrap().to_string(),
        issued["credential_id"].as_str().unwrap().to_string(),
    )
}

/// A read that staff may do, as whoever the credential signs in.
async fn read_as(g: &Gate, bearer: &str) -> Reply {
    match g.authenticate(Some(bearer)).await {
        Ok(principal) => {
            g.read_as(&principal, "unit.list", &serde_json::Map::new())
                .await
        }
        Err(error) => Reply::error("test", error),
    }
}

fn refused(reply: &Reply) -> bool {
    reply.error_body().map(|e| e.code) == Some(ErrorCode::Forbidden)
}

#[tokio::test]
async fn a_second_request_with_the_same_credential_is_served_from_the_cache() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let (token, _) = staff(&g).await;
    let before = g.principal_cache();
    assert!(read_as(&g, &token).await.is_ok());
    assert!(read_as(&g, &token).await.is_ok());
    let after = g.principal_cache();
    assert_eq!(after.misses - before.misses, 1, "built once: {after:?}");
    assert_eq!(after.hits - before.hits, 1, "then served: {after:?}");
}

#[tokio::test]
async fn a_wrong_secret_is_refused_even_for_a_credential_in_the_cache() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let (token, _) = staff(&g).await;
    assert!(read_as(&g, &token).await.is_ok());
    // the same id, another secret of the same form: built from the real one, never printed
    let (head, secret) = token.rsplit_once('_').unwrap();
    let other: String = secret
        .chars()
        .map(|c| if c == '0' { '1' } else { '0' })
        .collect();
    let forged = format!("{head}_{other}");
    assert!(
        refused(&read_as(&g, &forged).await),
        "the secret is checked, cache or not"
    );
    let logged: i64 =
        sqlx::query_scalar("select count(*) from control.access_log where what = 'sign-in-failed'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(logged, 1, "and the failed sign-in is logged");
}

#[tokio::test]
async fn every_change_to_access_is_seen_on_the_very_next_request() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    // a revoked credential
    let (token, id) = staff(&g).await;
    assert!(read_as(&g, &token).await.is_ok());
    ok(&g, "credential.revoke", json!({"credential": id}), "r1").await;
    assert!(refused(&read_as(&g, &token).await), "revoked");
    // a disabled actor
    let issued = ok(
        &g,
        "credential.issue",
        json!({"actor": "staff", "label": "till 2"}),
        "c2",
    )
    .await;
    let token = issued["credential"].as_str().unwrap().to_string();
    assert!(read_as(&g, &token).await.is_ok());
    ok(&g, "actor.disable", json!({"actor": "staff"}), "d1").await;
    assert!(refused(&read_as(&g, &token).await), "disabled");
}

#[tokio::test]
async fn a_changed_grant_and_a_moved_unit_are_seen_on_the_very_next_request() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "unit.add",
        json!({"code": "RETAIL", "name": "Retail"}),
        "u1",
    )
    .await;
    ok(
        &g,
        "unit.add",
        json!({"code": "SHOP-BUGIS", "name": "Bugis", "under": "RETAIL"}),
        "u2",
    )
    .await;
    ok(
        &g,
        "unit.add",
        json!({"code": "WHOLESALE", "name": "Wholesale"}),
        "u3",
    )
    .await;
    ok(
        &g,
        "account.add",
        json!({"code": "LOC-BUGIS", "name": "Bugis", "kind": "quantity", "unit": "SHOP-BUGIS"}),
        "l1",
    )
    .await;
    ok(
        &g,
        "account.add",
        json!({"code": "BND-SUPPLIERS", "name": "Suppliers", "kind": "boundary"}),
        "l2",
    )
    .await;
    ok(
        &g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38-BLK"}]}),
        "i1",
    )
    .await;
    ok(
        &g,
        "journal.post",
        json!({"kind": "quantity", "lines": [
        {"account": "BND-SUPPLIERS", "sku": "SHOE-38-BLK", "quantity": "-5"},
        {"account": "LOC-BUGIS", "sku": "SHOE-38-BLK", "quantity": "5"}]}),
        "j1",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "mgr", "kind": "person"}),
        "a1",
    )
    .await;
    let grant = ok(
        &g,
        "role.grant",
        json!({"actor": "mgr", "role": "manager", "units": ["RETAIL"]}),
        "g1",
    )
    .await;
    let issued = ok(
        &g,
        "credential.issue",
        json!({"actor": "mgr", "label": "office"}),
        "c1",
    )
    .await;
    let token = issued["credential"].as_str().unwrap().to_string();
    let found = |reply: Reply| reply.result_value().map(|r| r["found"] == json!(true));
    assert_eq!(
        found(document(&g, &token).await),
        Some(true),
        "Bugis is under RETAIL"
    );
    ok(
        &g,
        "unit.move",
        json!({"unit": "SHOP-BUGIS", "under": "WHOLESALE"}),
        "m1",
    )
    .await;
    assert_eq!(
        found(document(&g, &token).await),
        Some(false),
        "moved: the cached tree is not used"
    );
    ok(
        &g,
        "unit.move",
        json!({"unit": "SHOP-BUGIS", "under": "RETAIL"}),
        "m2",
    )
    .await;
    assert_eq!(found(document(&g, &token).await), Some(true));
    ok(&g, "role.revoke", json!({"grant": grant["grant"]}), "rv").await;
    let after = document(&g, &token).await;
    assert!(
        refused(&after),
        "the grant is gone: the cached grants are not used: {after:?}"
    );
}

/// J-000001 read as whoever the credential signs in.
async fn document(g: &Gate, token: &str) -> Reply {
    let principal = g.authenticate(Some(token)).await.unwrap();
    let mut inputs = serde_json::Map::new();
    inputs.insert("number".into(), json!("J-000001"));
    g.read_as(&principal, "document.get", &inputs).await
}

#[tokio::test]
async fn time_windows_are_checked_on_every_request_without_a_change_of_the_epoch() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "actor.add",
        json!({"code": "staff", "kind": "person"}),
        "a1",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "staff", "role": "staff"}),
        "g1",
    )
    .await;
    // a credential that stops working in two seconds
    let soon: String = sqlx::query_scalar(
        "select to_char((clock_timestamp() + interval '2 seconds') at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
    )
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let issued = ok(
        &g,
        "credential.issue",
        json!({"actor": "staff", "label": "brief", "expires_at": soon}),
        "c1",
    )
    .await;
    let token = issued["credential"].as_str().unwrap().to_string();
    assert!(read_as(&g, &token).await.is_ok(), "within its time");
    let epoch = || async {
        sqlx::query_scalar::<_, i64>("select value from foundation.access_epoch")
            .fetch_one(&db.owner)
            .await
            .unwrap()
    };
    let before = epoch().await;
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
    assert_eq!(epoch().await, before, "nothing changed access");
    assert!(
        refused(&read_as(&g, &token).await),
        "past its time, though in the cache"
    );
}

#[tokio::test]
async fn a_sign_in_from_the_cache_does_not_ask_the_database_until_the_epoch_changes() {
    // Found by a break of this task: the count of hits rose whether or not the cache was used. Here the credential is
    // changed straight in the database, behind the gate's back and without raising the epoch, as no command can: the
    // database would now refuse it. A sign-in from the cache does not ask, so it still works; once access changes
    // (the epoch rises), the database is asked again, and refuses.
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let (token, id) = staff(&g).await;
    assert!(read_as(&g, &token).await.is_ok());
    // a credential issued now is SHA-512 (decision 0009), so the wrong digest is one too: the length follows the label
    sqlx::query("update foundation.credential set secret_digest = sha512('not the secret') where id = $1::uuid")
        .bind(&id)
        .execute(&db.owner)
        .await
        .unwrap();
    assert!(
        read_as(&g, &token).await.is_ok(),
        "served from the cache: the database was not asked"
    );
    ok(
        &g,
        "actor.add",
        json!({"code": "mgr", "kind": "person"}),
        "a2",
    )
    .await;
    assert!(
        refused(&read_as(&g, &token).await),
        "the epoch rose: asked again, and refused"
    );
}
