//! Help for tests that need a database: each test gets one of its own, and drops it at the end.
//!
//! The databases live in the development database server (`scripts/dev-db up`). Its settings are read from the
//! environment, or, when they are not there, from the file that `scripts/dev-db` writes. A test that cannot
//! reach the server fails and says how to start it; it is never skipped.
//!
//! A database with the migrations applied is copied from a template, which is made once and made again when
//! the migrations change. A test database that was left behind by a test that failed is dropped after half an
//! hour by the next test that runs.

use crate::{MIGRATOR, Role, Settings, connect, migrate, migrate_to};
use sqlx::{AssertSqlSafe, PgPool, Row};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The file `scripts/dev-db` writes, seen from this crate.
const SETTINGS_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.dev/db.env");
/// A number that no other program uses as an advisory lock: one maker of the template at a time.
const TEMPLATE_LOCK: i64 = 726_500_118;
/// A test database left behind is dropped after this many seconds.
const STALE_AFTER: u64 = 1_800;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A database for one test.
pub struct TestDb {
    /// Its name in the server.
    pub name: String,
    /// Signed in as the owner of the schema.
    pub owner: PgPool,
    /// Signed in as the service.
    pub app: PgPool,
    values: BTreeMap<String, String>,
}

/// A test's database goes when the test does, also when the test fails and unwinds (30 November 2026: the sweep of
/// databases older than half an hour let 24 GB pile up on a disk other teams share). The drop runs on a thread of
/// its own, with a runtime of its own, because a value cannot wait for anything as it is dropped; the test waits for
/// that thread. The half-hour sweep stays, for a test that is killed outright.
impl Drop for TestDb {
    fn drop(&mut self) {
        let values = self.values.clone();
        let name = self.name.clone();
        let dropping = std::thread::spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async {
                if let Ok(admin) = connect(&settings(Role::Admin, &values, "postgres"), 1).await {
                    let _ = sqlx::query(AssertSqlSafe(format!(
                        "drop database if exists \"{name}\" with (force)"
                    )))
                    .execute(&admin)
                    .await;
                    admin.close().await;
                }
            });
        });
        let _ = dropping.join();
    }
}

fn dev_settings() -> BTreeMap<String, String> {
    let mut values: BTreeMap<String, String> = std::env::vars()
        .filter(|(name, _)| name.starts_with("LEDGER_DB_"))
        .collect();
    if let Ok(text) = std::fs::read_to_string(SETTINGS_FILE) {
        for line in text.lines() {
            if let Some((name, value)) = line.split_once('=')
                && name.starts_with("LEDGER_DB_")
            {
                values
                    .entry(name.to_string())
                    .or_insert_with(|| value.to_string());
            }
        }
    }
    values
}

fn settings(role: Role, values: &BTreeMap<String, String>, database: &str) -> Settings {
    Settings::from_lookup(role, |name| values.get(name).cloned())
        .unwrap_or_else(|problem| {
            panic!("the tests need the development database, and {problem}: run scripts/dev-db up")
        })
        .with_database(database)
}

async fn run(pool: &PgPool, sql: String) {
    sqlx::query(AssertSqlSafe(sql.clone()))
        .execute(pool)
        .await
        .unwrap_or_else(|error| panic!("the test database server refused: {sql}: {error}"));
}

/// A name for the template that changes whenever a migration does.
fn template_name() -> String {
    // FNV-1a over the checksums of the migrations
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for migration in MIGRATOR.iter() {
        for byte in migration.checksum.iter() {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    format!("ledger_tpl_{hash:016x}")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0)
}

impl TestDb {
    /// A database with the migrations applied.
    pub async fn fresh() -> Self {
        Self::make(true).await
    }

    /// A credential for `actor` of the database's one business, as `credential.issue` would give it: written
    /// straight to the table by the owner role, which only a test may do. The secret is made by the database.
    pub async fn credential(&self, actor: &str) -> String {
        let row = sqlx::query(
            "with made as (select uuidv7() as id, \
                    encode(sha256(convert_to(gen_random_uuid()::text || clock_timestamp()::text, 'UTF8')), 'hex') as secret) \
             insert into foundation.credential (business_id, id, actor_id, secret_digest, label) \
             select a.business_id, made.id, a.id, sha256(convert_to(made.secret, 'UTF8')), 'test' \
               from foundation.actor a, made where a.code = $1 \
             returning replace(id::text, '-', ''), (select secret from made)",
        )
        .bind(actor)
        .fetch_one(&self.owner)
        .await
        .unwrap_or_else(|problem| panic!("a credential for {actor}: {problem}"));
        format!(
            "tqk1_{}_{}",
            row.get::<String, _>(0),
            row.get::<String, _>(1)
        )
    }

    /// DEP-002 (`DEPENDENCIES.md`, section 7): each foreign key that points upward or across modules, and each table in
    /// `reporting`, as a line naming it. The order is `foundation` < `kernel` < `control` < `mod_<name>`; a module's
    /// schema may point to its own and to the three below it, never to another module's. `reporting` holds views only.
    /// Empty when the database keeps the rule.
    pub async fn foreign_keys_out_of_order(&self) -> Vec<String> {
        let rows = sqlx::query(
            "with k as ( \
               select c.conname::text as name, fs.nspname::text as from_schema, f.relname::text as from_table, \
                      ts.nspname::text as to_schema, tt.relname::text as to_table \
                 from pg_constraint c \
                 join pg_class f on f.oid = c.conrelid join pg_namespace fs on fs.oid = f.relnamespace \
                 join pg_class tt on tt.oid = c.confrelid join pg_namespace ts on ts.oid = tt.relnamespace \
                where c.contype = 'f'), \
             ranked as ( \
               select k.*, \
                      case when from_schema = 'foundation' then 0 when from_schema = 'kernel' then 1 \
                           when from_schema = 'control' then 2 when from_schema like 'mod\\_%' then 3 end as from_rank, \
                      case when to_schema = 'foundation' then 0 when to_schema = 'kernel' then 1 \
                           when to_schema = 'control' then 2 when to_schema like 'mod\\_%' then 3 end as to_rank \
                 from k where from_schema not in ('pg_catalog', 'information_schema')) \
             select format('%s.%s points to %s.%s (key %s)', from_schema, from_table, to_schema, to_table, name) \
               from ranked \
              where from_rank is null or to_rank is null or to_rank > from_rank \
                 or (from_rank = 3 and to_rank = 3 and from_schema <> to_schema) \
             union all \
             select format('reporting.%s is a table; reporting holds views only', c.relname) \
               from pg_class c join pg_namespace n on n.oid = c.relnamespace \
              where n.nspname = 'reporting' and c.relkind in ('r', 'p') \
             order by 1",
        )
        .fetch_all(&self.owner)
        .await
        .unwrap_or_else(|problem| panic!("the catalog cannot be read: {problem}"));
        rows.iter().map(|row| row.get::<String, _>(0)).collect()
    }

    /// A database with the core's migrations and these modules' (M8, task 2c): copied from the core's template, then
    /// the modules' migrations applied to the copy, as `ledgerd migrate` applies them after the core. The template stays
    /// the core's alone: one template is kept at a time, and other tests copy it meanwhile.
    pub async fn fresh_with(modules: &[crate::ModuleMigrations]) -> Self {
        let db = Self::make(true).await;
        crate::migrate_modules(&db.owner, modules)
            .await
            .unwrap_or_else(|problem| panic!("the modules' migrations do not apply: {problem}"));
        db
    }

    /// A database with nothing in it.
    pub async fn empty() -> Self {
        Self::make(false).await
    }

    /// A database with the migrations applied up to a version and no further, as an older release left it. The rest
    /// are applied with `migrate`, as an upgrade would apply them.
    pub async fn at(version: i64) -> Self {
        let db = Self::make(false).await;
        migrate_to(&db.owner, version)
            .await
            .unwrap_or_else(|problem| {
                panic!("the migrations up to {version} do not apply: {problem}")
            });
        db
    }

    async fn make(migrated: bool) -> Self {
        let values = dev_settings();
        let admin = connect(&settings(Role::Admin, &values, "postgres"), 1)
            .await
            .unwrap_or_else(|problem| {
                panic!(
                    "the tests need the development database, and {problem}: run scripts/dev-db up"
                )
            });

        // drop what earlier tests left behind
        let left: Vec<String> =
            // `_` matches any one character in LIKE: escaped, so that the template (ledger_tpl_...) is not taken for a
            // test database
            sqlx::query("select datname::text from pg_database where datname like 'ledger\\_t\\_%'")
                .fetch_all(&admin)
                .await
                .expect("the list of databases")
                .iter()
                .map(|row| row.get(0))
                .collect();
        for name in left {
            // a name whose time does not read as a number is not a test database: it is left alone
            let Some(made) = name.split('_').nth(2).and_then(|n| n.parse::<u64>().ok()) else {
                continue;
            };
            if made + STALE_AFTER < now() {
                let _ = sqlx::query(AssertSqlSafe(format!(
                    "drop database if exists \"{name}\" with (force)"
                )))
                .execute(&admin)
                .await;
            }
        }

        let template = template_name();
        if migrated {
            Self::ensure_template(&admin, &values, &template).await;
        }
        let name = format!(
            "ledger_t_{}_{:x}_{:x}",
            now(),
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let source = if migrated {
            format!(" template \"{template}\"")
        } else {
            String::new()
        };
        run(
            &admin,
            format!("create database \"{name}\" owner ledger_owner{source}"),
        )
        .await;
        admin.close().await;

        let owner = connect(&settings(Role::Owner, &values, &name), 2)
            .await
            .unwrap_or_else(|problem| panic!("{problem}"));
        let app = connect(&settings(Role::App, &values, &name), 2)
            .await
            .unwrap_or_else(|problem| panic!("{problem}"));
        Self {
            name,
            owner,
            app,
            values,
        }
    }

    /// Make the template if it is not there, or was left half made. One maker at a time.
    async fn ensure_template(admin: &PgPool, values: &BTreeMap<String, String>, template: &str) {
        let mut lock = admin.acquire().await.expect("a connection for the lock");
        sqlx::query("select pg_advisory_lock($1)")
            .bind(TEMPLATE_LOCK)
            .execute(&mut *lock)
            .await
            .expect("the lock on the template");
        let ready: bool = sqlx::query(
            "select coalesce((select shobj_description(oid, 'pg_database') = 'ready' from pg_database where datname = $1), false)",
        )
        .bind(template)
        .fetch_one(&mut *lock)
        .await
        .expect("the state of the template")
        .get(0);
        if !ready {
            let old: Vec<String> = sqlx::query(
                "select datname::text from pg_database where datname like 'ledger_tpl_%'",
            )
            .fetch_all(&mut *lock)
            .await
            .expect("the list of templates")
            .iter()
            .map(|row| row.get(0))
            .collect();
            for name in old {
                sqlx::query(AssertSqlSafe(format!(
                    "drop database if exists \"{name}\" with (force)"
                )))
                .execute(&mut *lock)
                .await
                .expect("an old template is dropped");
            }
            sqlx::query(AssertSqlSafe(format!(
                "create database \"{template}\" owner ledger_owner"
            )))
            .execute(&mut *lock)
            .await
            .expect("the template is made");
            let owner = connect(&settings(Role::Owner, values, template), 1)
                .await
                .unwrap_or_else(|problem| panic!("{problem}"));
            migrate(&owner)
                .await
                .unwrap_or_else(|problem| panic!("the migrations do not apply: {problem}"));
            owner.close().await;
            sqlx::query(AssertSqlSafe(format!(
                "comment on database \"{template}\" is 'ready'"
            )))
            .execute(&mut *lock)
            .await
            .expect("the template is marked ready");
        }
        sqlx::query("select pg_advisory_unlock($1)")
            .bind(TEMPLATE_LOCK)
            .execute(&mut *lock)
            .await
            .expect("the lock is given back");
    }

    /// The fixed time zone where the hour is `hour` now, by this database's clock: `Etc/GMT-8` is eight hours ahead of
    /// UTC. A test of what happens "at night" names the zone of its business with it, and so does not depend on the
    /// hour it is run at (M6, the correction of 7 December 2026).
    pub async fn zone_at(&self, hour: i32) -> String {
        let utc: i32 =
            sqlx::query_scalar("select extract(hour from (now() at time zone 'UTC'))::int")
                .fetch_one(&self.owner)
                .await
                .expect("the hour of the database's clock");
        match (hour - utc).rem_euclid(24) {
            0 => "UTC".to_string(),
            ahead @ 1..=14 => format!("Etc/GMT-{ahead}"),
            ahead => format!("Etc/GMT+{}", 24 - ahead),
        }
    }

    /// The settings a program needs to reach this database as a role, as names and values for its environment.
    pub fn env(&self, role: Role) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for name in ["LEDGER_DB_HOST", "LEDGER_DB_PORT"] {
            out.push((name.to_string(), self.values[name].clone()));
        }
        out.push((String::from("LEDGER_DB_NAME"), self.name.clone()));
        for part in ["USER", "PASSWORD"] {
            let name = format!("LEDGER_DB_{}_{part}", role.word());
            out.push((name.clone(), self.values[&name].clone()));
        }
        out
    }

    /// Close the connections and drop the database.
    pub async fn drop(self) {
        self.owner.close().await;
        self.app.close().await;
        let admin = connect(&settings(Role::Admin, &self.values, "postgres"), 1)
            .await
            .unwrap_or_else(|problem| panic!("{problem}"));
        run(
            &admin,
            format!("drop database if exists \"{}\" with (force)", self.name),
        )
        .await;
        admin.close().await;
    }
}
