//! Tests of the module seam in the database (milestone M8, task 2c; design `m8-shop-track.md`, section 17.2.3 and
//! 17.2.5; decision 0018), at the level of the database and the kernel's migration runner. Written before the code.
//!
//! As these tests use them (migration 0060 and `ledger_kernel`):
//!   control.task_kind, control.job_kind, control.import_kind (business, kind, owner): the kinds, shipped to every
//!     business; control.task.kind, control.job_run.kind and control.import_batch.kind are foreign keys to them;
//!   control.open_task(kind, subject, subject_key, sentence) returns {"task", "opened"};
//!   control.feed_cursor_of(consumer) returns bigint; control.move_feed_cursor(consumer, from, to) returns bigint,
//!     refused `feed.cursor-moved` when the cursor is not at `from`;
//!   ledger_kernel::{ModuleMigrations, migrate_modules, migrate_all, modules_fit, module_migrations_applied} and
//!     TestDb::fresh_with, with two test modules whose folders are under tests/modules.

use ledger_kernel::testing::TestDb;
use ledger_kernel::{
    ModuleMigrations, Role, Settings, migrate_all, migrate_modules, module_migrations_applied,
    modules_fit,
};
use serde_json::{Value, json};
use sqlx::migrate::Migrator;
use sqlx::{PgPool, Postgres, Row, Transaction};

const REFUSED: &str = "LG002";
const INVALID: &str = "LG004";
const DENIED: &str = "42501";
const FOREIGN_KEY: &str = "23503";

static ALPHA: Migrator = sqlx::migrate!("tests/modules/alpha");
static BETA: Migrator = sqlx::migrate!("tests/modules/beta");
static GAMMA: Migrator = sqlx::migrate!("tests/modules/gamma");

fn alpha() -> ModuleMigrations {
    ModuleMigrations {
        module: "alpha",
        migrator: &ALPHA,
    }
}

fn beta() -> ModuleMigrations {
    ModuleMigrations {
        module: "beta",
        migrator: &BETA,
    }
}

async fn business(pool: &PgPool) -> String {
    let id: String = sqlx::query(
        "insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore') returning id::text",
    )
    .fetch_one(pool)
    .await
    .unwrap()
    .get(0);
    sqlx::query("insert into foundation.actor (business_id, code, kind) values ($1::uuid, 'owner', 'person')")
        .bind(&id)
        .execute(pool)
        .await
        .unwrap();
    id
}

/// `what` done within 30 s, or the test fails, naming what it waited for.
async fn within<T>(what: &str, done: impl std::future::Future<Output = T>) -> T {
    match tokio::time::timeout(std::time::Duration::from_secs(30), done).await {
        Ok(value) => value,
        Err(_) => panic!("waited 30s for {what}"),
    }
}

async fn tx<'a>(pool: &'a PgPool, business: &str) -> Transaction<'a, Postgres> {
    let mut tx = pool.begin().await.unwrap();
    // a lock never waited for longer than 30 s, advisory ones too: a break makes a test fail, not hang
    sqlx::query(
        "select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true), \
                set_config('lock_timeout', '30s', true)",
    )
        .bind(business)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx
}

async fn owners(db: &TestDb, most: u32) -> PgPool {
    let env = db.env(Role::Owner);
    let settings = Settings::from_lookup(Role::Owner, |name| {
        env.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    })
    .unwrap();
    ledger_kernel::connect(&settings, most).await.unwrap()
}

#[derive(Debug)]
enum Outcome {
    Value(Value),
    Error {
        code: String,
        detail: Value,
        message: String,
    },
}

fn outcome_of(result: Result<sqlx::postgres::PgRow, sqlx::Error>) -> Outcome {
    match result {
        Ok(row) => Outcome::Value(row.try_get::<Value, _>(0).unwrap_or(Value::Null)),
        Err(sqlx::Error::Database(error)) => {
            let pg = error.try_downcast_ref::<sqlx::postgres::PgDatabaseError>();
            let detail = pg
                .and_then(|e| e.detail())
                .and_then(|d| serde_json::from_str(d).ok())
                .unwrap_or(Value::Null);
            Outcome::Error {
                code: error.code().map(|c| c.to_string()).unwrap_or_default(),
                detail,
                message: error.message().to_string(),
            }
        }
        Err(other) => panic!("not a database error: {other}"),
    }
}

async fn call(tx: &mut Transaction<'_, Postgres>, sql: &'static str, args: &[Value]) -> Outcome {
    let mut query = sqlx::query(sql);
    for arg in args {
        query = match arg {
            Value::String(text) => query.bind(text.clone()),
            Value::Number(n) if n.is_i64() => query.bind(n.as_i64()),
            // a SQL null, not JSON's: bound as text, as the functions' optional text inputs are
            Value::Null => query.bind(None::<String>),
            other => query.bind(other.clone()),
        };
    }
    outcome_of(query.fetch_one(&mut **tx).await)
}

fn ok(outcome: Outcome) -> Value {
    match outcome {
        Outcome::Value(value) => value,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn message_of(outcome: &Outcome) -> &str {
    match outcome {
        Outcome::Error { message, .. } => message,
        Outcome::Value(value) => panic!("expected an error, got {value}"),
    }
}

fn code_of(outcome: &Outcome) -> &str {
    match outcome {
        Outcome::Error { code, .. } => code,
        Outcome::Value(value) => panic!("expected an error, got {value}"),
    }
}

async fn event(tx: &mut Transaction<'_, Postgres>, key: &str) {
    ok(call(
        tx,
        "select kernel.append_event($1)",
        &[json!({
            "command": "task.test", "inputs": {}, "result": {"ok": true}, "actor": "owner",
            "idempotency_key": key, "correlation_id": format!("c-{key}")
        })],
    )
    .await);
}

/// Inside a command, as the gate's transaction is: the gate names the command before its handler runs.
async fn in_command(tx: &mut Transaction<'_, Postgres>) {
    sqlx::query("select set_config('ledger.command', 'task.test', true)")
        .execute(&mut **tx)
        .await
        .unwrap();
}

async fn open(tx: &mut Transaction<'_, Postgres>, kind: &str, key: Option<&str>) -> Outcome {
    in_command(tx).await;
    call(
        tx,
        "select control.open_task($1, $2, $3, $4)",
        &[
            json!(kind),
            json!({"sku": "SHOE-43", "location": "LOC-BUGIS"}),
            key.map_or(Value::Null, |k| json!(k)),
            json!("SHOE-43 is below its minimum at LOC-BUGIS"),
        ],
    )
    .await
}

async fn kinds(db: &TestDb, table: &str, business: &str) -> Vec<String> {
    let sql =
        format!("select kind from control.{table} where business_id = $1::uuid order by kind");
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(business)
        .fetch_all(&db.owner)
        .await
        .unwrap()
}

/// The core's kinds come with every business, as the party roles do: one made before the migration (the template's
/// none, so one made now) and one made after it.
#[tokio::test]
async fn the_core_s_kinds_are_shipped_to_every_business() {
    let db = TestDb::fresh().await;
    let b = business(&db.owner).await;
    assert_eq!(
        kinds(&db, "task_kind", &b).await,
        ["chain", "flag", "follow-up", "reconcile"]
    );
    assert_eq!(
        kinds(&db, "job_kind", &b).await,
        [
            "clear-imports",
            "expire",
            "follow-up",
            "reconcile",
            "verify"
        ]
    );
    assert_eq!(
        kinds(&db, "import_kind", &b).await,
        ["items", "opening_balances", "parties"]
    );
    let owners: Vec<String> = sqlx::query_scalar(
        "select distinct owner from control.task_kind where business_id = $1::uuid",
    )
    .bind(&b)
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(owners, ["core"]);
}

/// A module's kinds come with its migration, for a business made before it and one made after.
#[tokio::test]
async fn a_module_s_kinds_come_with_its_migration() {
    let db = TestDb::empty().await;
    ledger_kernel::migrate(&db.owner).await.unwrap();
    let before = business(&db.owner).await;
    migrate_modules(&db.owner, &[alpha(), beta()])
        .await
        .unwrap();
    let after: String = sqlx::query_scalar(
        "insert into foundation.business (name, time_zone) values ('Later', 'Asia/Singapore') returning id::text",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    for b in [&before, &after] {
        assert!(
            kinds(&db, "task_kind", b)
                .await
                .contains(&"alpha.check".to_string()),
            "{b}"
        );
    }
    assert!(
        kinds(&db, "job_kind", &before)
            .await
            .contains(&"beta.watch".to_string())
    );
}

/// The closed checks gave way to the registries: a task or a run of a kind nobody registered is refused by the
/// foreign key, and a module's kind is taken.
#[tokio::test]
async fn a_task_or_a_run_of_an_unregistered_kind_is_refused() {
    let db = TestDb::fresh_with(&[alpha()]).await;
    let b = business(&db.owner).await;
    let mut t = tx(&db.owner, &b).await;
    let refused = call(
        &mut t,
        "insert into control.task (business_id, kind, subject, sentence, created_event_id) \
         values (current_setting('ledger.business_id')::uuid, $1, '{}', 'x', kernel.current_event_id()) returning '{}'::jsonb",
        &[json!("nonesuch")],
    )
    .await;
    assert_eq!(code_of(&refused), FOREIGN_KEY, "{refused:?}");
    drop(t);
    let mut t = tx(&db.owner, &b).await;
    ok(call(
        &mut t,
        "insert into control.task (business_id, kind, subject, sentence, created_event_id) \
         values (current_setting('ledger.business_id')::uuid, $1, '{}', 'x', kernel.current_event_id()) returning '{}'::jsonb",
        &[json!("alpha.check")],
    )
    .await);
    event(&mut t, "k1").await;
    t.commit().await.unwrap();
    let mut t = tx(&db.owner, &b).await;
    let run = call(
        &mut t,
        "select to_jsonb(control.job_begin($1, 'w'))",
        &[json!("nonesuch")],
    )
    .await;
    assert_eq!(code_of(&run), FOREIGN_KEY, "{run:?}");
}

/// One open task per kind and subject key: the second opening answers the first; a task with no key is always new;
/// once the first is closed, the subject opens a new one.
#[tokio::test]
async fn open_task_opens_one_per_kind_and_subject() {
    let db = TestDb::fresh().await;
    let b = business(&db.owner).await;
    let mut t = tx(&db.app, &b).await;
    let first = ok(open(&mut t, "flag", Some("v1/l1")).await);
    assert_eq!(first["opened"], true, "{first}");
    let again = ok(open(&mut t, "flag", Some("v1/l1")).await);
    assert_eq!(again, json!({"task": first["task"], "opened": false}));
    let other = ok(open(&mut t, "flag", Some("v2/l1")).await);
    assert_ne!(other["task"], first["task"]);
    let a = ok(open(&mut t, "flag", None).await);
    let b2 = ok(open(&mut t, "flag", None).await);
    assert_ne!(
        a["task"], b2["task"],
        "a task with no subject key is always new"
    );
    event(&mut t, "o1").await;
    t.commit().await.unwrap();

    sqlx::query("update control.task set status = 'closed' where id = $1::uuid")
        .bind(first["task"].as_str().unwrap())
        .execute(&db.owner)
        .await
        .unwrap();
    let mut t = tx(&db.app, &b).await;
    let reopened = ok(open(&mut t, "flag", Some("v1/l1")).await);
    assert_eq!(reopened["opened"], true);
    assert_ne!(reopened["task"], first["task"]);

    // a kind nobody registered, and a task with nothing to say, are invalid input
    drop(t); // done with: its connection back to the pool
    let mut t = tx(&db.app, &b).await;
    let unknown = open(&mut t, "nonesuch", Some("x")).await;
    assert_eq!(code_of(&unknown), INVALID, "{unknown:?}");
    drop(t); // done with: its connection back to the pool
    let mut t = tx(&db.app, &b).await;
    in_command(&mut t).await;
    let blank = call(
        &mut t,
        "select control.open_task('flag', '{}', 'k', ' ')",
        &[],
    )
    .await;
    assert_eq!(code_of(&blank), INVALID, "{blank:?}");
    assert!(message_of(&blank).contains("in a sentence"), "{blank:?}");
    // outside a command no event will be written, so no task: refused in words before anything is written (its
    // deferred foreign key would otherwise fail only at commit, in the database's words)
    drop(t); // done with: its connection back to the pool
    let mut t = tx(&db.app, &b).await;
    let outside = call(
        &mut t,
        "select control.open_task('flag', '{}', 'k', 'A task with no command')",
        &[],
    )
    .await;
    assert_eq!(code_of(&outside), INVALID, "{outside:?}");
    assert!(
        message_of(&outside).contains("a task is opened by a command, inside its event"),
        "{outside:?}"
    );
}

/// Two openings of one subject at once, on two connections: one task. The second waits on the first's row, finds the
/// unique key taken when the first commits, and answers the open one.
#[tokio::test]
async fn open_task_two_at_once_opens_one() {
    let db = TestDb::fresh().await;
    let b = business(&db.owner).await;
    let pool = owners(&db, 3).await;
    for round in 0..20 {
        let key = format!("v/{round}");
        let mut first = tx(&pool, &b).await;
        let opened = ok(open(&mut first, "flag", Some(&key)).await);
        assert_eq!(opened["opened"], true);
        let (pool2, b2, key2) = (pool.clone(), b.clone(), key.clone());
        let second = tokio::spawn(async move {
            let mut t = tx(&pool2, &b2).await;
            let answer = ok(open(&mut t, "flag", Some(&key2)).await);
            event(&mut t, &format!("second-{key2}")).await;
            t.commit().await.unwrap();
            answer
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        event(&mut first, &format!("first-{key}")).await;
        first.commit().await.unwrap();
        let answer = within("the second open_task", second).await.unwrap();
        assert_eq!(
            answer,
            json!({"task": opened["task"], "opened": false}),
            "round {round}"
        );
        let open_now: i64 = sqlx::query_scalar(
            "select count(*) from control.task where subject_key = $1 and status = 'open'",
        )
        .bind(&key)
        .fetch_one(&db.owner)
        .await
        .unwrap();
        assert_eq!(open_now, 1, "round {round}");
    }
}

/// The feed cursor moves forward from where it was read, and from nowhere else: a second worker that read the same
/// place is refused, named where the cursor is. It never passes the newest event, and only a kind of job has one; both
/// refused in words.
#[tokio::test]
async fn the_feed_cursor_moves_only_from_where_it_was_read() {
    // beta ships its job kind to the businesses there are when it is migrated
    let db = TestDb::fresh().await;
    let b = business(&db.owner).await;
    migrate_modules(&db.owner, &[beta()]).await.unwrap();
    // ten events to read: one a transaction
    for n in 1..=10 {
        let mut t = tx(&db.app, &b).await;
        event(&mut t, &format!("e{n}")).await;
        t.commit().await.unwrap();
    }
    let mut t = tx(&db.app, &b).await;
    let at = |n: i64| json!(n);
    assert_eq!(
        ok(call(
            &mut t,
            "select to_jsonb(control.feed_cursor_of('beta.watch'))",
            &[]
        )
        .await),
        at(0)
    );
    assert_eq!(
        ok(call(
            &mut t,
            "select to_jsonb(control.move_feed_cursor('beta.watch', $1, $2))",
            &[at(0), at(5)]
        )
        .await),
        at(5)
    );
    t.commit().await.unwrap();
    let mut t = tx(&db.app, &b).await;
    let moved = call(
        &mut t,
        "select to_jsonb(control.move_feed_cursor('beta.watch', $1, $2))",
        &[at(0), at(7)],
    )
    .await;
    match &moved {
        Outcome::Error {
            code,
            detail,
            message,
        } => {
            assert_eq!(code, REFUSED, "{moved:?}");
            assert_eq!(detail["rule"], "feed.cursor-moved");
            assert!(message.contains("is at 5"), "{message}");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    drop(t); // a refused transaction: its connection back to the pool
    let mut t = tx(&db.app, &b).await;
    let back = call(
        &mut t,
        "select to_jsonb(control.move_feed_cursor('beta.watch', $1, $2))",
        &[at(5), at(3)],
    )
    .await;
    assert_eq!(code_of(&back), INVALID, "{back:?}");
    drop(t); // a refused transaction: its connection back to the pool
    let mut t = tx(&db.app, &b).await;
    assert_eq!(
        ok(call(
            &mut t,
            "select to_jsonb(control.move_feed_cursor('beta.watch', $1, $2))",
            &[at(5), at(9)]
        )
        .await),
        at(9)
    );
    t.commit().await.unwrap();
    // never past the newest event: every event up to there would be skipped for ever
    let mut t = tx(&db.app, &b).await;
    let past = call(
        &mut t,
        "select to_jsonb(control.move_feed_cursor('beta.watch', $1, $2))",
        &[at(9), at(11)],
    )
    .await;
    assert_eq!(code_of(&past), INVALID, "{past:?}");
    assert!(
        message_of(&past).contains("cannot move to 11: the newest event is 10"),
        "{past:?}"
    );
    drop(t); // a refused transaction: its connection back to the pool
    let mut t = tx(&db.app, &b).await;
    assert_eq!(
        ok(call(
            &mut t,
            "select to_jsonb(control.move_feed_cursor('beta.watch', $1, $2))",
            &[at(9), at(10)]
        )
        .await),
        at(10),
        "up to the newest is fine"
    );
    t.commit().await.unwrap();
    // a consumer is a kind of job: another name is refused in words, not by the foreign key
    let mut t = tx(&db.app, &b).await;
    let stranger = call(
        &mut t,
        "select to_jsonb(control.move_feed_cursor('nonesuch', $1, $2))",
        &[at(0), at(1)],
    )
    .await;
    assert_eq!(code_of(&stranger), INVALID, "{stranger:?}");
    assert!(
        message_of(&stranger).contains("nonesuch is not a kind of job here"),
        "{stranger:?}"
    );
}

/// The service reads the registries, the cursor and the modules' migrations, and writes none of them except through
/// open_task and move_feed_cursor.
#[tokio::test]
async fn the_service_writes_no_registry() {
    let db = TestDb::fresh_with(&[alpha()]).await;
    let b = business(&db.owner).await;
    for sql in [
        "insert into control.task_kind (business_id, kind, owner) values (current_setting('ledger.business_id')::uuid, 'x', 'core') returning '{}'::jsonb",
        "insert into control.job_kind (business_id, kind, owner) values (current_setting('ledger.business_id')::uuid, 'x', 'core') returning '{}'::jsonb",
        "insert into control.import_kind (business_id, kind, owner) values (current_setting('ledger.business_id')::uuid, 'x', 'core') returning '{}'::jsonb",
        "insert into control.feed_cursor (business_id, consumer) values (current_setting('ledger.business_id')::uuid, 'verify') returning '{}'::jsonb",
        "insert into public._ledger_module_migrations (module, version, description, checksum) values ('x', 1, 'x', '\\x00') returning '{}'::jsonb",
    ] {
        let mut t = tx(&db.app, &b).await;
        let outcome = outcome_of(sqlx::query(sql).fetch_one(&mut *t).await);
        assert_eq!(code_of(&outcome), DENIED, "{sql}: {outcome:?}");
    }
    let mut t = tx(&db.app, &b).await;
    let seen: i64 = sqlx::query_scalar("select count(*) from control.task_kind")
        .fetch_one(&mut *t)
        .await
        .unwrap();
    assert_eq!(seen, 5, "the core's four and alpha's");
    let applied: i64 = sqlx::query_scalar("select count(*) from public._ledger_module_migrations")
        .fetch_one(&mut *t)
        .await
        .unwrap();
    assert_eq!(applied, 1);
}

/// MOD-004: the kernel, control and the foundation never read a module's schema (the ring rule), so the core can be
/// migrated first and a module left out.
#[tokio::test]
async fn mod_004_no_core_function_names_a_module_schema() {
    let db = TestDb::fresh_with(&[alpha(), beta()]).await;
    let named: Vec<String> = sqlx::query_scalar(
        "select n.nspname || '.' || p.proname from pg_proc p join pg_namespace n on n.oid = p.pronamespace \
          where n.nspname in ('kernel', 'control', 'foundation') and p.prosrc ~ '\\mmod_[a-z]' order by 1",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert!(
        named.is_empty(),
        "these core functions name a module's schema: {named:?}"
    );
}

/// DEP-002 with modules: a module's tables point to its own schema or below, never to another module's.
#[tokio::test]
async fn dep_002_holds_with_modules() {
    let db = TestDb::fresh_with(&[alpha(), beta()]).await;
    assert_eq!(db.foreign_keys_out_of_order().await, Vec::<String>::new());
}

/// The whole core, then each module by name, each migration recorded in the order applied; a second run applies
/// nothing. Alpha's first migration reads 0060's registry, so it applies only after the core.
#[tokio::test]
async fn module_migrations_apply_after_the_core_by_name() {
    let db = TestDb::empty().await;
    let (core, modules) = migrate_all(&db.owner, &[beta(), alpha()]).await.unwrap();
    assert!(core.version >= 60, "{core:?}");
    assert_eq!(
        modules.applied,
        [
            ("alpha".to_string(), 1),
            ("beta".to_string(), 1),
            ("beta".to_string(), 2)
        ]
    );
    assert_eq!(
        module_migrations_applied(&db.owner).await.unwrap(),
        modules.applied
    );
    let schemas: Vec<String> = sqlx::query_scalar(
        "select nspname::text from pg_namespace where nspname like 'mod\\_%' order by 1",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(schemas, ["mod_alpha", "mod_beta"]);
    let (core, again) = migrate_all(&db.owner, &[alpha(), beta()]).await.unwrap();
    assert!(
        core.applied.is_empty() && again.applied.is_empty(),
        "{again:?}"
    );
}

/// The modules' migrations come after the whole core: alone on an empty database they are refused, and the service's
/// role may not apply them.
#[tokio::test]
async fn module_migrations_need_the_core_and_the_owner() {
    let db = TestDb::empty().await;
    let problem = migrate_modules(&db.owner, &[alpha()]).await.unwrap_err();
    assert!(
        problem.contains("the core is not migrated yet"),
        "{problem}"
    );
    let db = TestDb::fresh().await;
    let problem = migrate_modules(&db.app, &[alpha()]).await.unwrap_err();
    assert!(problem.contains("ledger_owner"), "{problem}");
}

/// A module's migration is never changed once applied: a checksum that differs stops the run, naming the module and
/// the version. A version the program doesn't know stops it too.
#[tokio::test]
async fn a_changed_or_unknown_module_migration_stops_the_run() {
    let db = TestDb::fresh_with(&[alpha(), beta()]).await;
    sqlx::query(
        "update public._ledger_module_migrations set checksum = '\\x00' where module = 'alpha'",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let problem = migrate_modules(&db.owner, &[alpha(), beta()])
        .await
        .unwrap_err();
    assert!(
        problem.contains("migration alpha 0001 changed after it was applied"),
        "{problem}"
    );

    let db = TestDb::fresh_with(&[beta()]).await;
    sqlx::query(
        "insert into public._ledger_module_migrations (module, version, description, checksum) values ('beta', 3, 'later', '\\x00')",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let problem = migrate_modules(&db.owner, &[beta()]).await.unwrap_err();
    assert!(
        problem.contains("beta 0003") && problem.contains("does not know"),
        "{problem}"
    );
}

/// Whether a program may serve the database, for its modules: every module the database holds is carried, and every
/// module carried is migrated to the program's latest.
#[tokio::test]
async fn modules_fit_says_what_to_do() {
    let db = TestDb::fresh_with(&[alpha()]).await;
    modules_fit(&db.app, &[alpha()]).await.unwrap();
    let held = modules_fit(&db.app, &[]).await.unwrap_err();
    assert!(
        held.contains("the database holds module alpha, which this program does not carry"),
        "{held}"
    );
    let behind = modules_fit(&db.app, &[alpha(), beta()]).await.unwrap_err();
    assert!(
        behind.contains("module beta") && behind.contains("run ledgerd migrate first"),
        "{behind}"
    );
    let core_only = TestDb::fresh().await;
    modules_fit(&core_only.app, &[]).await.unwrap();
}

/// Two runs of the modules' migrations at once (two `ledgerd migrate`, or one and a service's start): both end well,
/// and each migration is applied and recorded once. Each migration's transaction takes one lock and looks again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_runs_at_once_apply_each_migration_once() {
    for round in 0..5 {
        let db = TestDb::fresh().await;
        let pool = owners(&db, 4).await;
        let both = [alpha(), beta()];
        let (first, second) = within("two migrate runs", async {
            tokio::join!(migrate_modules(&pool, &both), migrate_modules(&pool, &both))
        })
        .await;
        let (first, second) = (
            first.unwrap_or_else(|problem| panic!("round {round}, the first run: {problem}")),
            second.unwrap_or_else(|problem| panic!("round {round}, the second run: {problem}")),
        );
        assert_eq!(
            first.applied.len() + second.applied.len(),
            3,
            "round {round}: alpha 0001, beta 0001 and 0002, each by one run: {first:?} {second:?}"
        );
        let recorded: Vec<(String, i64, i64)> = sqlx::query_as(
            "select module, version, count(*) from public._ledger_module_migrations group by module, version \
              order by module, version",
        )
        .fetch_all(&db.owner)
        .await
        .unwrap();
        assert_eq!(
            recorded,
            [
                ("alpha".to_string(), 1, 1),
                ("beta".to_string(), 1, 1),
                ("beta".to_string(), 2, 1)
            ],
            "round {round}"
        );
    }
}

/// A module migration marked `-- no-transaction` is refused before anything runs, in words: the runner keeps every
/// migration and its record in one transaction, so the mark would not hold.
#[tokio::test]
async fn a_no_transaction_module_migration_is_refused() {
    let db = TestDb::fresh().await;
    let gamma = ModuleMigrations {
        module: "gamma",
        migrator: &GAMMA,
    };
    let refused = migrate_modules(&db.owner, &[alpha(), gamma])
        .await
        .expect_err("refused");
    assert!(
        refused.contains("migration gamma 0001 is marked no-transaction"),
        "{refused}"
    );
    let recorded: i64 = sqlx::query_scalar("select count(*) from public._ledger_module_migrations")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(recorded, 0, "nothing ran, alpha's neither");
}
