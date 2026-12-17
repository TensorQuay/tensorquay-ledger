//! DEP-002, the schema order of the foreign keys (milestone M6, task 9; `docs/design/DEPENDENCIES.md`, section 7).
//! Written before the code, from `docs/design/m6-foundation-exit.md`, "Task 9 in detail". Planned from M2 and never
//! built: found on re-reading the plan.
//!
//! As these tests use it:
//!   `TestDb::foreign_keys_out_of_order()` reads the catalog and names each foreign key that points upward or across
//!   modules (`foundation` < `kernel` < `control` < `mod_<name>`; never from one module's schema to another's), and each
//!   table in `reporting`, which holds views only.

use ledger_kernel::testing::TestDb;

async fn plant(db: &TestDb, sql: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(&db.owner)
        .await
        .unwrap();
}

#[tokio::test]
async fn dep_002_the_migrations_point_no_key_upward_or_across() {
    let db = TestDb::fresh().await;
    let out_of_order = db.foreign_keys_out_of_order().await;
    assert!(out_of_order.is_empty(), "{out_of_order:#?}");
    db.drop().await;
}

#[tokio::test]
async fn dep_002_a_key_from_foundation_to_kernel_is_named() {
    let db = TestDb::fresh().await;
    plant(
        &db,
        "create table foundation.upward (business_id uuid not null, event_id uuid not null, \
           foreign key (business_id, event_id) references kernel.event (business_id, id))",
    )
    .await;
    let out_of_order = db.foreign_keys_out_of_order().await;
    assert_eq!(out_of_order.len(), 1, "{out_of_order:#?}");
    assert!(
        out_of_order[0].contains("foundation.upward") && out_of_order[0].contains("kernel.event"),
        "{out_of_order:#?}"
    );
    db.drop().await;
}

#[tokio::test]
async fn dep_002_a_module_points_down_to_control_but_never_across_to_another_module() {
    let db = TestDb::fresh().await;
    plant(
        &db,
        "create schema mod_shop; create schema mod_people; \
         create table mod_shop.till (business_id uuid not null, id uuid not null, primary key (business_id, id), \
           rule_id uuid, foreign key (business_id) references foundation.business (id)); \
         create table mod_people.shift (business_id uuid not null, till_id uuid not null, \
           foreign key (business_id, till_id) references mod_shop.till (business_id, id))",
    )
    .await;
    let out_of_order = db.foreign_keys_out_of_order().await;
    assert_eq!(
        out_of_order.len(),
        1,
        "only the key across modules: {out_of_order:#?}"
    );
    assert!(
        out_of_order[0].contains("mod_people.shift") && out_of_order[0].contains("mod_shop.till"),
        "{out_of_order:#?}"
    );
    db.drop().await;
}

#[tokio::test]
async fn dep_002_a_table_in_reporting_is_named() {
    let db = TestDb::fresh().await;
    plant(
        &db,
        "create schema if not exists reporting; create table reporting.cached (n integer)",
    )
    .await;
    let out_of_order = db.foreign_keys_out_of_order().await;
    assert!(
        out_of_order
            .iter()
            .any(|line| line.contains("reporting.cached")),
        "{out_of_order:#?}"
    );
    db.drop().await;
}
