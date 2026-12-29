//! Tests of the schema, the two roles and the migrations (milestone M1, task 3): cases KER-004 and BYP-001, and
//! an early look at EXT-001 for the tables that exist. Written before the code.
//!
//! Every test has a database of its own, made by the development database (`scripts/dev-db up`).

use ledger_kernel::testing::TestDb;
use ledger_kernel::{migrate, migrations};
use sqlx::{AssertSqlSafe, PgPool, Row};

/// The tables of the walking skeleton.
const TABLES: [&str; 9] = [
    "foundation.business",
    "foundation.actor",
    "kernel.event",
    "kernel.account",
    "kernel.item",
    "kernel.item_variant",
    "kernel.entry",
    "kernel.entry_line",
    "kernel.balance",
];

/// The code the database gives when a role may not do something.
const NOT_PERMITTED: &str = "42501";

async fn code_of(pool: &PgPool, sql: String) -> Option<String> {
    match sqlx::query(AssertSqlSafe(sql)).execute(pool).await {
        Ok(_) => None,
        Err(sqlx::Error::Database(error)) => error.code().map(|code| code.to_string()),
        Err(other) => Some(format!("not a database error: {other}")),
    }
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query(sql).fetch_one(pool).await.unwrap().get(0)
}

#[tokio::test]
async fn migrations_apply_to_an_empty_database_and_again_without_change() {
    let db = TestDb::empty().await;
    assert_eq!(
        count(
            &db.owner,
            "select count(*) from pg_namespace where nspname in ('foundation', 'kernel')"
        )
        .await,
        0,
        "an empty database has no schema of ours"
    );
    let known: Vec<i64> = migrations().iter().map(|(version, _)| *version).collect();
    assert_eq!(
        known,
        vec![
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
            25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46,
            47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68,
            69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90,
            91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109,
            110, 111, 112, 113, 114
        ]
    );

    let first = migrate(&db.owner).await.unwrap();
    assert_eq!(
        first.applied,
        vec![
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
            25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46,
            47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68,
            69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90,
            91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109,
            110, 111, 112, 113, 114
        ]
    );
    assert_eq!(first.version, 114);
    for table in TABLES {
        let found: bool = sqlx::query("select to_regclass($1) is not null")
            .bind(table)
            .fetch_one(&db.owner)
            .await
            .unwrap()
            .get(0);
        assert!(found, "{table} is missing after the migrations");
    }

    let second = migrate(&db.owner).await.unwrap();
    assert!(second.applied.is_empty(), "a second run applies nothing");
    assert_eq!(second.version, 114);
    db.drop().await;
}

#[tokio::test]
async fn migrations_are_applied_by_the_owner_and_by_no_one_else() {
    let db = TestDb::empty().await;
    let error = migrate(&db.app).await.unwrap_err();
    assert!(error.contains("ledger_owner"), "{error}");
    assert_eq!(
        count(
            &db.owner,
            "select count(*) from pg_namespace where nspname in ('foundation', 'kernel')"
        )
        .await,
        0,
        "a refused migration leaves nothing behind"
    );
    db.drop().await;
}

#[tokio::test]
async fn ker_004_a_direct_write_as_the_service_role_is_refused_by_the_database() {
    let db = TestDb::fresh().await;
    for table in TABLES {
        // the service role may read every table
        assert_eq!(
            code_of(&db.app, format!("select count(*) from {table}")).await,
            None,
            "the service role reads {table}"
        );
        // and may change none: the database says "not permitted" before it looks at the rows
        for statement in [
            format!("insert into {table} default values"),
            format!("update {table} set business_id = business_id"),
            format!("delete from {table}"),
            format!("truncate {table} cascade"),
            format!("alter table {table} disable trigger all"),
            format!("drop table {table} cascade"),
        ] {
            let statement = statement.replace(
                "set business_id = business_id",
                if table == "foundation.business" {
                    "set id = id"
                } else {
                    "set business_id = business_id"
                },
            );
            assert_eq!(
                code_of(&db.app, statement.clone()).await.as_deref(),
                Some(NOT_PERMITTED),
                "as the service role: {statement}"
            );
        }
    }
    // the owner, for contrast, may: the refusals above are about the role, not about the statements
    assert_eq!(
        code_of(&db.owner, String::from("delete from kernel.balance")).await,
        None
    );
    db.drop().await;
}

#[tokio::test]
async fn byp_001_the_service_role_can_make_nothing_and_become_no_one() {
    let db = TestDb::fresh().await;
    for statement in [
        "create table kernel.mine (a integer)",
        "create table foundation.mine (a integer)",
        "create table public.mine (a integer)",
        "create schema mine",
        "create function kernel.mine() returns integer language sql as 'select 1'",
        "set role ledger_owner",
        "set session authorization ledger_owner",
        "alter role ledger_app superuser",
        "create role helper",
        "copy kernel.account from stdin",
    ] {
        let code = code_of(&db.app, statement.to_string()).await;
        assert!(
            matches!(
                code.as_deref(),
                Some("42501") | Some("0LP01") | Some("42939")
            ),
            "as the service role: {statement} gave {code:?}"
        );
    }
    // Granting itself a right on a table it does not own is not an error in PostgreSQL: the server only warns
    // ("no privileges were granted") and grants nothing. So the test is the effect, not the error code: after the
    // attempt the service role still holds no insert right on the table.
    let _ = code_of(
        &db.app,
        String::from("grant insert on kernel.account to ledger_app"),
    )
    .await;
    let can_insert: i64 = count(
        &db.owner,
        "select count(*) from (select 1 where has_table_privilege('ledger_app', 'kernel.account', 'INSERT')) t",
    )
    .await;
    assert_eq!(
        can_insert, 0,
        "the service role gave itself insert on kernel.account"
    );
    // Default privileges likewise: a role may set them for the tables IT will create, and the service role can
    // create none (above). So the attempt may succeed, but it must touch no default of the owner, whose tables
    // are the record.
    let _ = code_of(
        &db.app,
        String::from(
            "alter default privileges in schema kernel grant insert on tables to ledger_app",
        ),
    )
    .await;
    let owner_defaults_for_app: i64 = count(
        &db.owner,
        "select count(*) from pg_default_acl d join pg_roles r on r.oid = d.defaclrole \
         where r.rolname = 'ledger_owner' and d.defaclacl::text like '%ledger_app=%a%'",
    )
    .await;
    assert_eq!(
        owner_defaults_for_app, 0,
        "the service role changed the owner's default privileges"
    );
    // A temporary table is the one thing it may make. It lives in the session alone and is no part of the
    // record; the functions of Ledger name the schema of temporary tables last, so it can stand in for nothing.
    assert_eq!(
        code_of(
            &db.app,
            String::from("create temporary table mine (a integer)")
        )
        .await,
        None
    );
    let pinned: i64 = count(
        &db.owner,
        "select count(*) from pg_proc p join pg_namespace n on n.oid = p.pronamespace \
         where n.nspname in ('foundation', 'kernel') \
         and not coalesce(p.proconfig::text like '%search_path=pg_catalog, pg_temp%', false)",
    )
    .await;
    assert_eq!(
        pinned, 0,
        "every function of ours has the fixed search path"
    );
    // it owns nothing in this database that outlives its session (the temporary table above is its own and
    // goes with the session)
    assert_eq!(
        count(
            &db.owner,
            "select count(*) from pg_class where relowner = 'ledger_app'::regrole and relpersistence <> 't'"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &db.owner,
            "select count(*) from pg_proc where proowner = 'ledger_app'::regrole"
        )
        .await,
        0
    );
    // it has no special rights and belongs to no other role
    assert_eq!(
        count(
            &db.owner,
            "select count(*) from pg_roles where rolname = 'ledger_app' and (rolsuper or rolcreatedb or rolcreaterole or rolbypassrls or rolreplication)"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &db.owner,
            "select count(*) from pg_auth_members where member = 'ledger_app'::regrole"
        )
        .await,
        0
    );
    db.drop().await;
}

#[tokio::test]
async fn no_function_of_ours_is_open_to_everyone() {
    let db = TestDb::fresh().await;
    // a function is open to everyone unless that is taken away; none of ours may be
    let open: i64 = count(
        &db.owner,
        "select count(*) from pg_proc p join pg_namespace n on n.oid = p.pronamespace, \
         aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a \
         where n.nspname in ('foundation', 'kernel') and a.grantee = 0 and a.privilege_type = 'EXECUTE'",
    )
    .await;
    assert_eq!(open, 0);
    assert!(
        count(&db.owner, "select count(*) from pg_proc p join pg_namespace n on n.oid = p.pronamespace where n.nspname in ('foundation', 'kernel')").await >= 1,
        "there is at least one function to look at"
    );
    // so the service role cannot call one it was not given
    assert_eq!(
        code_of(
            &db.app,
            String::from("select foundation.current_business()")
        )
        .await
        .as_deref(),
        Some(NOT_PERMITTED)
    );
    db.drop().await;
}

#[tokio::test]
async fn the_business_of_a_session_must_be_set() {
    let db = TestDb::fresh().await;
    let error = sqlx::query("select foundation.current_business()")
        .fetch_one(&db.owner)
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("no business is set"), "{error}");

    let mut tx = db.owner.begin().await.unwrap();
    sqlx::query(
        "select set_config('ledger.business_id', '0193a5b0-0000-7000-8000-000000000001', true)",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let business: String = sqlx::query("select foundation.current_business()::text")
        .fetch_one(&mut *tx)
        .await
        .unwrap()
        .get(0);
    assert_eq!(business, "0193a5b0-0000-7000-8000-000000000001");
    tx.rollback().await.unwrap();

    // set for one transaction only: the next one has none
    let error = sqlx::query("select foundation.current_business()")
        .fetch_one(&db.owner)
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("no business is set"), "{error}");
    db.drop().await;
}

#[tokio::test]
async fn every_table_carries_its_business_and_every_key_begins_with_it() {
    let db = TestDb::fresh().await;
    for table in TABLES {
        if table == "foundation.business" {
            continue; // the business itself is the root
        }
        let carried: i64 = sqlx::query(
            "select count(*) from pg_attribute where attrelid = to_regclass($1) and attname = 'business_id' and attnotnull",
        )
        .bind(table)
        .fetch_one(&db.owner)
        .await
        .unwrap()
        .get(0);
        assert_eq!(
            carried, 1,
            "{table} carries business_id, and it is never empty"
        );

        // every unique key and every index begins with the business
        let rows = sqlx::query(
            "select c.relname::text, a.attname::text \
             from pg_index i join pg_class c on c.oid = i.indexrelid \
             left join pg_attribute a on a.attrelid = i.indrelid and a.attnum = i.indkey[0] \
             where i.indrelid = to_regclass($1)",
        )
        .bind(table)
        .fetch_all(&db.owner)
        .await
        .unwrap();
        assert!(!rows.is_empty(), "{table} has a key");
        for row in rows {
            let index: String = row.get(0);
            let first: Option<String> = row.get(1);
            assert_eq!(first.as_deref(), Some("business_id"), "{table}: {index}");
        }

        // and a row points to another only inside the same business
        let foreign = sqlx::query(
            "select conname::text, (select attname::text from pg_attribute where attrelid = conrelid and attnum = conkey[1]) \
             from pg_constraint where conrelid = to_regclass($1) and contype = 'f'",
        )
        .bind(table)
        .fetch_all(&db.owner)
        .await
        .unwrap();
        assert!(
            !foreign.is_empty(),
            "{table} points to its business at least"
        );
        for row in foreign {
            let name: String = row.get(0);
            let first: String = row.get(1);
            assert_eq!(first, "business_id", "{table}: {name}");
        }
    }
    db.drop().await;
}

/// A business, its owner and a first event, written straight to the tables by the owner role, so that the
/// checks of the other tables can be tried. Only a test may do this.
async fn seed(pool: &PgPool) -> (String, String) {
    let business: String = sqlx::query(
        "insert into foundation.business (name, time_zone) values ('Test', 'Asia/Singapore') returning id::text",
    )
    .fetch_one(pool)
    .await
    .unwrap()
    .get(0);
    let event: String = sqlx::query(
        "with actor as (insert into foundation.actor (business_id, code, kind) values ($1::uuid, 'owner', 'person') returning id) \
         insert into kernel.event (business_id, seq, command, inputs, result, actor_id, idempotency_key, correlation_id, hash, \
                                   hash_alg) \
         select $1::uuid, 1, 'business.init', '{}', '{}', actor.id, 'seed', 'seed', '\\x00', 'sha512' from actor returning id::text",
    )
    .bind(&business)
    .fetch_one(pool)
    .await
    .unwrap()
    .get(0);
    (business, event)
}

#[tokio::test]
async fn the_tables_refuse_rows_that_make_no_sense() {
    let db = TestDb::fresh().await;
    let (business, event) = seed(&db.owner).await;
    // a location (a quantity account) belongs to a unit, the root here; money and boundary accounts to no unit (M3)
    let root = format!(
        "(select u.id from foundation.org_unit u where u.business_id = '{business}' and u.parent_id is null)"
    );
    let account_in = |kind: &str, code: &str, currency: &str, unit: &str| {
        format!(
            "insert into kernel.account (business_id, kind, code, name, currency, allow_negative, created_event_id, org_unit_id) \
             values ('{business}', '{kind}', '{code}', 'x', {currency}, true, '{event}', {unit})"
        )
    };
    let account = |kind: &str, code: &str, currency: &str| {
        let unit = if kind == "quantity" {
            root.as_str()
        } else {
            "null"
        };
        account_in(kind, code, currency, unit)
    };
    let refused = "23514"; // a check of the table
    let taken = "23505"; // a unique key
    assert_eq!(
        code_of(
            &db.owner,
            account_in("quantity", "LOC-NOWHERE", "null", "null")
        )
        .await,
        Some(refused.into()),
        "a location belongs to a unit"
    );
    assert_eq!(
        code_of(&db.owner, account_in("money", "CASH-UNIT", "'SGD'", &root)).await,
        Some(refused.into()),
        "money belongs to the whole business"
    );

    assert_eq!(
        code_of(&db.owner, account("money", "CASH", "'SGD'")).await,
        None
    );
    assert_eq!(
        code_of(&db.owner, account("quantity", "LOC-BUGIS", "null")).await,
        None
    );
    assert_eq!(
        code_of(&db.owner, account("boundary", "BND-ADJUST", "null")).await,
        None
    );
    // a money account has a currency, the others have none
    assert_eq!(
        code_of(&db.owner, account("money", "BANK", "null"))
            .await
            .as_deref(),
        Some(refused)
    );
    assert_eq!(
        code_of(&db.owner, account("quantity", "LOC-WH", "'SGD'"))
            .await
            .as_deref(),
        Some(refused)
    );
    assert_eq!(
        code_of(&db.owner, account("money", "BANK", "'sgd'"))
            .await
            .as_deref(),
        Some(refused)
    );
    assert_eq!(
        code_of(&db.owner, account("savings", "BANK", "'SGD'"))
            .await
            .as_deref(),
        Some(refused)
    );
    // a code is unique whatever its case, and has no space in it
    assert_eq!(
        code_of(&db.owner, account("money", "cash", "'SGD'"))
            .await
            .as_deref(),
        Some(taken)
    );
    assert_eq!(
        code_of(&db.owner, account("money", "PETTY CASH", "'SGD'"))
            .await
            .as_deref(),
        Some(refused)
    );
    assert_eq!(
        code_of(&db.owner, account("money", "", "'SGD'"))
            .await
            .as_deref(),
        Some(refused)
    );

    // an item, a variant, an entry, to hang lines on
    let ids: (String, String, String) = {
        let row = sqlx::query(AssertSqlSafe(format!(
            "with item as (insert into kernel.item (business_id, code, kind, created_event_id) values ('{business}', 'SHOE', 'good', '{event}') returning id), \
             variant as (insert into kernel.item_variant (business_id, item_id, sku, created_event_id) select '{business}', id, 'SHOE-38-BLK', '{event}' from item returning id), \
             entry as (insert into kernel.entry (business_id, event_id, kind, phase, effective_at) values ('{business}', '{event}', 'quantity', 'posted', now()) returning id) \
             select variant.id::text, entry.id::text, (select id::text from kernel.account where code = 'LOC-BUGIS') from variant, entry"
        )))
        .fetch_one(&db.owner)
        .await
        .unwrap();
        (row.get(0), row.get(1), row.get(2))
    };
    let (variant, entry, shelf) = ids;
    let line = |no: i32, values: &str| {
        format!(
            "insert into kernel.entry_line (business_id, entry_id, line_no, account_id, variant_id, quantity, amount_minor, currency) \
             values ('{business}', '{entry}', {no}, '{shelf}', {values})"
        )
    };
    assert_eq!(
        code_of(&db.owner, line(1, &format!("'{variant}', -2, null, null"))).await,
        None
    );
    assert_eq!(
        code_of(&db.owner, line(2, "null, null, 12000, 'SGD'")).await,
        None
    );
    // a line is a count or an amount: not both, not neither, not zero
    assert_eq!(
        code_of(
            &db.owner,
            line(3, &format!("'{variant}', -2, 12000, 'SGD'"))
        )
        .await
        .as_deref(),
        Some(refused)
    );
    assert_eq!(
        code_of(&db.owner, line(3, "null, null, null, null"))
            .await
            .as_deref(),
        Some(refused)
    );
    assert_eq!(
        code_of(&db.owner, line(3, &format!("'{variant}', 0, null, null")))
            .await
            .as_deref(),
        Some(refused)
    );
    assert_eq!(
        code_of(&db.owner, line(3, "null, null, 0, 'SGD'"))
            .await
            .as_deref(),
        Some(refused)
    );
    assert_eq!(
        code_of(&db.owner, line(3, "null, null, 100, null"))
            .await
            .as_deref(),
        Some(refused)
    );
    assert_eq!(
        code_of(&db.owner, line(0, "null, null, 100, 'SGD'"))
            .await
            .as_deref(),
        Some(refused)
    );
    // a quantity keeps four places, exactly
    assert_eq!(
        code_of(
            &db.owner,
            line(3, &format!("'{variant}', 0.0001, null, null"))
        )
        .await,
        None
    );
    let kept: String =
        sqlx::query("select quantity::text from kernel.entry_line where line_no = 3")
            .fetch_one(&db.owner)
            .await
            .unwrap()
            .get(0);
    assert_eq!(kept, "0.0001");

    // a balance is of a variant or in a currency, and there is one for each
    let balance = |values: &str| {
        format!(
            "insert into kernel.balance (business_id, account_id, variant_id, currency, quantity_posted, amount_posted_minor, updated_event_id) \
             values ('{business}', '{shelf}', {values}, '{event}')"
        )
    };
    assert_eq!(
        code_of(&db.owner, balance(&format!("'{variant}', null, 5, 0"))).await,
        None
    );
    assert_eq!(
        code_of(&db.owner, balance(&format!("'{variant}', null, 1, 0")))
            .await
            .as_deref(),
        Some(taken)
    );
    assert_eq!(
        code_of(&db.owner, balance("null, 'SGD', 0, 100")).await,
        None
    );
    assert_eq!(
        code_of(&db.owner, balance("null, 'SGD', 0, 100"))
            .await
            .as_deref(),
        Some(taken)
    );
    assert_eq!(
        code_of(&db.owner, balance(&format!("'{variant}', 'SGD', 5, 100")))
            .await
            .as_deref(),
        Some(refused)
    );
    assert_eq!(
        code_of(&db.owner, balance("null, null, 0, 0"))
            .await
            .as_deref(),
        Some(refused)
    );
    assert_eq!(
        code_of(&db.owner, balance("null, 'USD', 5, 100"))
            .await
            .as_deref(),
        Some(refused)
    );

    // the first event of a business has nothing before it, and a second one must
    let event_row = |seq: i32, prev: &str| {
        format!(
            "insert into kernel.event (business_id, seq, command, inputs, result, actor_id, idempotency_key, correlation_id, prev_hash, hash, \
                                       hash_alg) \
             select '{business}', {seq}, 'journal.post', '{{}}', '{{}}', id, 'k{seq}', 'c', {prev}, '\\x01', 'sha512' from foundation.actor where code = 'owner'"
        )
    };
    assert_eq!(
        code_of(&db.owner, event_row(2, "null")).await.as_deref(),
        Some(refused)
    );
    assert_eq!(code_of(&db.owner, event_row(2, "'\\x00'")).await, None);
    assert_eq!(
        code_of(&db.owner, event_row(2, "'\\x00'")).await.as_deref(),
        Some(taken)
    );
    db.drop().await;
}

#[tokio::test]
async fn each_test_has_a_database_of_its_own() {
    let a = TestDb::fresh().await;
    let b = TestDb::fresh().await;
    assert_ne!(a.name, b.name);
    seed(&a.owner).await;
    assert_eq!(
        count(&a.owner, "select count(*) from foundation.business").await,
        1
    );
    assert_eq!(
        count(&b.owner, "select count(*) from foundation.business").await,
        0
    );
    let (name_a, name_b) = (a.name.clone(), b.name.clone());
    a.drop().await;
    // dropped means gone
    let gone: i64 = sqlx::query("select count(*) from pg_database where datname = $1")
        .bind(&name_a)
        .fetch_one(&b.owner)
        .await
        .unwrap()
        .get(0);
    assert_eq!(gone, 0);
    let there: i64 = sqlx::query("select count(*) from pg_database where datname = $1")
        .bind(&name_b)
        .fetch_one(&b.owner)
        .await
        .unwrap()
        .get(0);
    assert_eq!(there, 1);
    b.drop().await;
}
