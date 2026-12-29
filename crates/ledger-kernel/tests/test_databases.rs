//! Tests of the test databases themselves (`ledger_kernel::testing`). Written before the fix they check.
//!
//! The cleanup of stale test databases (`ledger_t_<time>_...`) must touch nothing else: not the template
//! (`ledger_tpl_<hash>`), which other tests are making or copying at the same moment. In SQL `LIKE`, `_` matches any
//! one character, so `'ledger_t_%'` also matched `ledger_tpl_...`; and a name whose time does not read as a number was
//! taken for one made at time 0, so the template was dropped, with force, by every new test database.

use ledger_kernel::testing::TestDb;
use ledger_kernel::{Role, Settings, connect};
use sqlx::Row;

#[tokio::test]
async fn making_a_test_database_drops_no_template() {
    let first = TestDb::fresh().await;
    let values = first.env(Role::Admin);
    let settings = Settings::from_lookup(Role::Admin, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap()
    .with_database("postgres");
    let admin = connect(&settings, 1).await.unwrap();
    // a template of another set of migrations: its hash has letters, as most do
    sqlx::query("drop database if exists \"ledger_tpl_feedfacecafebeef\"")
        .execute(&admin)
        .await
        .unwrap();
    sqlx::query("create database \"ledger_tpl_feedfacecafebeef\"")
        .execute(&admin)
        .await
        .unwrap();

    let _second = TestDb::fresh().await;

    let still: i64 = sqlx::query(
        "select count(*) from pg_database where datname = 'ledger_tpl_feedfacecafebeef'",
    )
    .fetch_one(&admin)
    .await
    .unwrap()
    .get(0);
    sqlx::query("drop database if exists \"ledger_tpl_feedfacecafebeef\"")
        .execute(&admin)
        .await
        .unwrap();
    assert_eq!(
        still, 1,
        "the cleanup of stale test databases dropped a template"
    );
}

/// Each half of the fix on its own: a template whose hash reads as an old time (only the escaped pattern keeps it),
/// and a name that matches the pattern but carries no time (only the rule "no time, not a test database" keeps it).
#[tokio::test]
async fn each_half_of_the_cleanup_rule_keeps_what_is_not_a_stale_test_database() {
    let first = TestDb::fresh().await;
    let values = first.env(Role::Admin);
    let settings = Settings::from_lookup(Role::Admin, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap()
    .with_database("postgres");
    let admin = connect(&settings, 1).await.unwrap();
    for name in ["ledger_tpl_0000000000000001", "ledger_t_keepme"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "drop database if exists \"{name}\""
        )))
        .execute(&admin)
        .await
        .unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!("create database \"{name}\"")))
            .execute(&admin)
            .await
            .unwrap();
    }

    let _second = TestDb::fresh().await;

    for name in ["ledger_tpl_0000000000000001", "ledger_t_keepme"] {
        let still: i64 = sqlx::query("select count(*) from pg_database where datname = $1")
            .bind(name)
            .fetch_one(&admin)
            .await
            .unwrap()
            .get(0);
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "drop database if exists \"{name}\""
        )))
        .execute(&admin)
        .await
        .unwrap();
        assert_eq!(still, 1, "the cleanup dropped {name}");
    }
}

#[tokio::test]
async fn a_test_database_is_dropped_when_its_test_is_done() {
    // 30 November 2026: the sweep of databases older than half an hour let 2,547 of them (24 GB) pile up during a
    // morning of break runs, on a disk other teams share. A test's database now goes when the test does: when its
    // TestDb is dropped, also when the test fails and unwinds.
    let watcher = TestDb::fresh().await;
    let gone = |name: String| {
        let pool = watcher.owner.clone();
        async move {
            sqlx::query_scalar::<_, i64>("select count(*) from pg_database where datname = $1")
                .bind(name)
                .fetch_one(&pool)
                .await
                .unwrap()
                == 0
        }
    };
    let name = {
        let db = TestDb::fresh().await;
        sqlx::query("create table kept (n int)")
            .execute(&db.owner)
            .await
            .unwrap();
        db.name.clone()
    };
    assert!(gone(name).await, "dropped when the test is done");

    // a test that panics unwinds, and its database goes with it
    let name = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let seen = name.clone();
    let failed = tokio::spawn(async move {
        let db = TestDb::fresh().await;
        *seen.lock().unwrap() = db.name.clone();
        panic!("a failing test");
    })
    .await;
    assert!(failed.is_err(), "the test failed");
    let name = name.lock().unwrap().clone();
    assert!(
        !name.is_empty() && gone(name).await,
        "dropped when the test fails too"
    );
}

/// Whoever signs in for us, the database compiles no statement before it runs it (M8).
#[tokio::test]
async fn no_statement_is_compiled_first() {
    let db = TestDb::fresh().await;
    for pool in [&db.app, &db.owner] {
        let jit: String = sqlx::query_scalar("show jit")
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(jit, "off");
    }
}
