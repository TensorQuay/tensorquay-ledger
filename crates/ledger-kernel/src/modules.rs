//! The migrations of the domain modules (M8, task 2c; design `m8-shop-track.md`, section 17.2.5; decision 0018).
//!
//! A module keeps its own folder of migrations, numbered from `0001` on its own, embedded in its crate by
//! `sqlx::migrate!`. They are recorded apart from the core's, in `_ledger_module_migrations` (migration 0060): sqlx
//! refuses a database holding versions its migrator does not know, so two migrators cannot share one table.
//!
//! **The order:** the whole core first (`migrate`), then each module, by name. A core migration never reads a
//! module's schema, so the core can always run first; a module's migration may read anything of the core, which is
//! then complete. Each migration runs in its own transaction, as the owner of the schema, and is recorded in it. A
//! recorded migration whose checksum is not the program's stops the run: a migration is never changed once applied.
//!
//! **Two runs at once** (two `ledgerd migrate`, or a service starting while one runs): each migration's transaction
//! takes one advisory lock, the same for every module, and looks again whether the migration is recorded; one run
//! applies it, the other finds it recorded, compares its checksum and goes on. A migration marked `-- no-transaction`
//! is refused before anything runs: the runner keeps a migration and its record in one transaction, so the mark could
//! not hold.

use crate::{Migrated, OWNER, migrate, plain};
use sqlx::migrate::Migrator;
use sqlx::{PgPool, Row};

/// The advisory lock every module migration's transaction takes: one at a time, whatever the module. A number no other
/// lock of Ledger uses.
const MODULE_MIGRATION_LOCK: i64 = 0x4C65_6467_4D6F_6431;

/// A module's migrations, as the module hands them over: its name and its embedded folder.
#[derive(Clone, Copy)]
pub struct ModuleMigrations {
    pub module: &'static str,
    pub migrator: &'static Migrator,
}

impl ModuleMigrations {
    /// The latest version this program carries for the module; 0 when it has none.
    pub fn latest(&self) -> i64 {
        self.migrator
            .iter()
            .filter(|m| m.migration_type.is_up_migration())
            .map(|m| m.version)
            .max()
            .unwrap_or(0)
    }
}

/// What a run of the modules' migrations did: each applied, as `(module, version)`, in the order applied.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModulesMigrated {
    pub applied: Vec<(String, i64)>,
}

/// The modules sorted by name, as they are applied and checked.
fn by_name(modules: &[ModuleMigrations]) -> Vec<ModuleMigrations> {
    let mut sorted = modules.to_vec();
    sorted.sort_by_key(|m| m.module);
    sorted
}

/// The migrations of each module recorded in the database: `(module, version, checksum)`. None when the table is not
/// there yet (a database the core has not reached 0060 on).
async fn recorded(pool: &PgPool) -> Result<Option<Vec<(String, i64, Vec<u8>)>>, String> {
    let exists: bool =
        sqlx::query_scalar("select to_regclass('public._ledger_module_migrations') is not null")
            .fetch_one(pool)
            .await
            .map_err(|error| plain(&error))?;
    if !exists {
        return Ok(None);
    }
    let rows = sqlx::query(
        "select module, version, checksum from public._ledger_module_migrations order by module, version",
    )
    .fetch_all(pool)
    .await
    .map_err(|error| plain(&error))?;
    Ok(Some(
        rows.iter()
            .map(|row| (row.get(0), row.get(1), row.get(2)))
            .collect(),
    ))
}

/// Apply the modules' migrations not applied yet, by module name, each in its own transaction. The core must be
/// complete: run `migrate` first, or `migrate_all`.
pub async fn migrate_modules(
    pool: &PgPool,
    modules: &[ModuleMigrations],
) -> Result<ModulesMigrated, String> {
    let who: String = sqlx::query_scalar("select current_user::text")
        .fetch_one(pool)
        .await
        .map_err(|error| plain(&error))?;
    if who != OWNER {
        return Err(format!("migrations are applied as {OWNER}, not as {who}"));
    }
    let Some(before) = recorded(pool).await? else {
        return Err(
            "the core is not migrated yet: the modules' migrations come after the whole core"
                .into(),
        );
    };
    // the mark that the runner would not keep: refused before anything runs
    for module in by_name(modules) {
        if let Some(migration) = module.migrator.iter().find(|m| m.no_tx) {
            return Err(format!(
                "migration {} {:04} is marked no-transaction: a module's migration runs in one transaction with its \
                 record, so the mark would not hold; take it out",
                module.module, migration.version
            ));
        }
    }
    let mut done = ModulesMigrated::default();
    for module in by_name(modules) {
        let name = module.module;
        // what the database holds of this module, that this program does not know: a newer release made it
        for (held, version, _) in before.iter().filter(|(held, _, _)| held == name) {
            if !module.migrator.iter().any(|m| m.version == *version) {
                return Err(format!(
                    "the database holds migration {held} {version:04}, which this program does not know: run the \
                     release that made it, or a newer one"
                ));
            }
        }
        for migration in module.migrator.iter() {
            if !migration.migration_type.is_up_migration() {
                continue;
            }
            let changed = || {
                format!(
                    "migration {name} {:04} changed after it was applied: a migration is never changed; write a new \
                     one",
                    migration.version
                )
            };
            if let Some((_, _, checksum)) = before
                .iter()
                .find(|(held, version, _)| held == name && *version == migration.version)
            {
                if checksum.as_slice() != migration.checksum.as_ref() {
                    return Err(changed());
                }
                continue;
            }
            let mut tx = pool.begin().await.map_err(|error| plain(&error))?;
            // one run at a time from here, and a look again: another run may have applied it since `before` was read
            sqlx::query("select pg_advisory_xact_lock($1)")
                .bind(MODULE_MIGRATION_LOCK)
                .execute(&mut *tx)
                .await
                .map_err(|error| plain(&error))?;
            let recorded: Option<Vec<u8>> = sqlx::query_scalar(
                "select checksum from public._ledger_module_migrations where module = $1 and version = $2",
            )
            .bind(name)
            .bind(migration.version)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| plain(&error))?;
            if let Some(held) = recorded {
                tx.rollback().await.map_err(|error| plain(&error))?;
                if held.as_slice() != migration.checksum.as_ref() {
                    return Err(changed());
                }
                continue;
            }
            sqlx::raw_sql(migration.sql.clone())
                .execute(&mut *tx)
                .await
                .map_err(|error| {
                    format!(
                        "migration {name} {:04} failed: {}",
                        migration.version,
                        plain(&error)
                    )
                })?;
            sqlx::query(
                "insert into public._ledger_module_migrations (module, version, description, checksum) \
                 values ($1, $2, $3, $4)",
            )
            .bind(name)
            .bind(migration.version)
            .bind(migration.description.as_ref())
            .bind(migration.checksum.as_ref())
            .execute(&mut *tx)
            .await
            .map_err(|error| plain(&error))?;
            tx.commit().await.map_err(|error| plain(&error))?;
            done.applied.push((name.to_string(), migration.version));
        }
    }
    Ok(done)
}

/// The core, then the modules: what `ledgerd migrate` runs.
pub async fn migrate_all(
    pool: &PgPool,
    modules: &[ModuleMigrations],
) -> Result<(Migrated, ModulesMigrated), String> {
    let core = migrate(pool).await?;
    let modules = migrate_modules(pool, modules).await?;
    Ok((core, modules))
}

/// Whether a program carrying these modules may serve this database (with `schema_fits` for the core): every module
/// the database holds is carried, and every module carried is at the program's latest version. The words say what to
/// do otherwise.
pub async fn modules_fit(pool: &PgPool, carried: &[ModuleMigrations]) -> Result<(), String> {
    let held = recorded(pool).await?.unwrap_or_default();
    let mut names: Vec<&str> = held.iter().map(|(module, _, _)| module.as_str()).collect();
    names.dedup();
    for name in names {
        if !carried.iter().any(|m| m.module == name) {
            return Err(format!(
                "the database holds module {name}, which this program does not carry: run a release that carries it"
            ));
        }
    }
    for module in by_name(carried) {
        let applied = held
            .iter()
            .filter(|(name, _, _)| name == module.module)
            .map(|(_, version, _)| *version)
            .max()
            .unwrap_or(0);
        let known = module.latest();
        if applied < known {
            return Err(format!(
                "module {} is at version {applied}, older than this program needs ({known}): run ledgerd migrate \
                 first",
                module.module
            ));
        }
        if applied > known {
            return Err(format!(
                "module {} is at version {applied}, newer than this program knows ({known}): run the release that \
                 made it, or a newer one",
                module.module
            ));
        }
    }
    Ok(())
}

/// The modules' migrations recorded in the database, in the order they were applied: `(module, version)`.
pub async fn module_migrations_applied(pool: &PgPool) -> Result<Vec<(String, i64)>, String> {
    let exists: bool =
        sqlx::query_scalar("select to_regclass('public._ledger_module_migrations') is not null")
            .fetch_one(pool)
            .await
            .map_err(|error| plain(&error))?;
    if !exists {
        return Ok(Vec::new());
    }
    let rows = sqlx::query(
        "select module, version from public._ledger_module_migrations order by applied_no",
    )
    .fetch_all(pool)
    .await
    .map_err(|error| plain(&error))?;
    Ok(rows.iter().map(|row| (row.get(0), row.get(1))).collect())
}
