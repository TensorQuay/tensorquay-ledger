//! The kernel of TensorQuay Ledger: the schema of the record, its migrations, and the access to the database.
//!
//! Two roles reach the database. The owner owns the schema and applies the migrations. The service signs in as
//! another role, which may read, and may execute the kernel functions, and may change no table.
//!
//! Settings come from the environment at run time. A password is never shown: not when the settings are
//! printed, and not in an error.

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgPool, Row};
use std::fmt;
use std::time::Duration;

#[cfg(feature = "testing")]
pub mod testing;

/// The migrations of the domain modules, applied after the whole core (M8, task 2c).
mod modules;
pub use modules::{
    ModuleMigrations, ModulesMigrated, migrate_all, migrate_modules, module_migrations_applied,
    modules_fit,
};

/// The migrations, built into the program.
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

/// Who signs in to the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The administrator of the database server. Used only to make and drop the databases of tests.
    Admin,
    /// The owner of the schema: applies the migrations.
    Owner,
    /// The service: reads, and executes the kernel functions.
    App,
}

impl Role {
    fn word(self) -> &'static str {
        match self {
            Role::Admin => "ADMIN",
            Role::Owner => "OWNER",
            Role::App => "APP",
        }
    }
}

/// The role that owns the schema.
const OWNER: &str = "ledger_owner";

/// The name of the database when none is given.
const DEFAULT_DATABASE: &str = "ledger";

/// Where the database is and who signs in.
#[derive(Clone, PartialEq, Eq)]
pub struct Settings {
    host: String,
    port: u16,
    user: String,
    password: String,
    database: String,
}

impl fmt::Debug for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Settings")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("password", &"(hidden)")
            .field("database", &self.database)
            .finish()
    }
}

/// A role's password: the value of `LEDGER_DB_<ROLE>_PASSWORD`, or the one line of the file
/// `LEDGER_DB_<ROLE>_PASSWORD_FILE` names. No error shows a password or a file's text.
fn password(role: Role, lookup: &impl Fn(&str) -> Option<String>) -> Result<String, String> {
    let name = format!("LEDGER_DB_{}_PASSWORD", role.word());
    let file_name = format!("{name}_FILE");
    let value = lookup(&name).filter(|value| !value.is_empty());
    let file = lookup(&file_name).filter(|value| !value.is_empty());
    match (value, file) {
        (Some(_), Some(_)) => Err(format!(
            "the settings {name} and {file_name} are both given: give the password one way"
        )),
        (Some(value), None) => Ok(value),
        (None, None) => Err(format!(
            "the setting {name} is missing (or {file_name}, a file that holds it)"
        )),
        (None, Some(path)) => {
            let text = std::fs::read_to_string(&path).map_err(|problem| {
                format!("the setting {file_name} names {path}, which cannot be read: {problem}")
            })?;
            let line = text
                .strip_suffix('\n')
                .map(|text| text.strip_suffix('\r').unwrap_or(text))
                .unwrap_or(&text);
            if line.is_empty() || line.contains(['\n', '\r']) {
                return Err(format!(
                    "the setting {file_name} names {path}, which must hold the password on one line, and nothing else"
                ));
            }
            Ok(line.to_string())
        }
    }
}

impl Settings {
    /// The settings of a role, from the environment: `LEDGER_DB_HOST`, `LEDGER_DB_PORT`, `LEDGER_DB_NAME`
    /// (which has a default), and the role's own `LEDGER_DB_<ROLE>_USER` and `LEDGER_DB_<ROLE>_PASSWORD`. The password
    /// may be given instead as a file of one line, `LEDGER_DB_<ROLE>_PASSWORD_FILE`, but not both ways (M7, task 7c).
    pub fn from_env(role: Role) -> Result<Self, String> {
        Self::from_lookup(role, |name| std::env::var(name).ok())
    }

    /// The same, from any source of names and values.
    pub fn from_lookup(
        role: Role,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, String> {
        let need = |name: String| {
            lookup(&name)
                .filter(|value| !value.is_empty())
                .ok_or(format!("the setting {name} is missing"))
        };
        let host = need(String::from("LEDGER_DB_HOST"))?;
        let port = need(String::from("LEDGER_DB_PORT")).and_then(|text| {
            text.parse::<u16>()
                .ok()
                .filter(|port| *port > 0)
                .ok_or(String::from(
                    "the setting LEDGER_DB_PORT is not a port number",
                ))
        })?;
        let user = need(format!("LEDGER_DB_{}_USER", role.word()))?;
        let given = password(role, &lookup)?;
        let database = lookup("LEDGER_DB_NAME")
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_DATABASE.to_string());
        Ok(Self {
            host,
            port,
            user,
            password: given,
            database,
        })
    }

    /// The same settings, for another database of the same server.
    pub fn with_database(mut self, database: &str) -> Self {
        self.database = database.to_string();
        self
    }

    /// Who, where and which database, with no secret: `ledger_app@127.0.0.1:55432/ledger`.
    pub fn describe(&self) -> String {
        format!(
            "{}@{}:{}/{}",
            self.user, self.host, self.port, self.database
        )
    }

    fn options(&self) -> PgConnectOptions {
        // built from the parts given, and from nothing else in the environment or in a password file
        PgConnectOptions::new_without_pgpass()
            .host(&self.host)
            .port(self.port)
            .username(&self.user)
            .password(&self.password)
            .database(&self.database)
            .application_name("tensorquay-ledger")
            // the database doesn't compile a statement before it runs it: on two years of a busy shop no question of ours gained
            // by it more than one part in twenty (M8)
            .options([("jit", "off")])
    }
}

/// Sign in. The pool opens connections as they are needed, up to `most`. An error says who could not sign in
/// and where, and never shows a password.
pub async fn connect(settings: &Settings, most: u32) -> Result<PgPool, String> {
    PgPoolOptions::new()
        .max_connections(most)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(settings.options())
        .await
        .map_err(|error| {
            format!(
                "{} could not sign in: {}",
                settings.describe(),
                plain(&error)
            )
        })
}

/// A database error in words, without the statement and without any setting.
fn plain(error: &sqlx::Error) -> String {
    match error {
        sqlx::Error::Database(database) => database.message().to_string(),
        sqlx::Error::PoolTimedOut => String::from("no connection within ten seconds"),
        sqlx::Error::Io(io) => io.to_string(),
        other => other.to_string(),
    }
}

/// Whether a program carrying these migrations may serve a database at `applied` (M6, task 4, OPS-003): only at the
/// same version. The words say what to do otherwise.
pub fn schema_fits(applied: i64) -> Result<(), String> {
    let known = MIGRATOR.iter().map(|m| m.version).max().unwrap_or(0);
    if applied > known {
        return Err(format!(
            "the database is at schema version {applied}, newer than this program knows ({known}): run the release \
             that made it, or a newer one"
        ));
    }
    if applied < known {
        return Err(format!(
            "the database is at schema version {applied}, older than this program needs ({known}): run ledgerd \
             migrate first"
        ));
    }
    Ok(())
}

/// What a run of the migrations did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migrated {
    /// The versions applied by this run, in order. Empty when the database was up to date.
    pub applied: Vec<i64>,
    /// The version the database is at now.
    pub version: i64,
}

/// The migrations built into this program: version and description.
pub fn migrations() -> Vec<(i64, String)> {
    MIGRATOR
        .iter()
        .map(|migration| (migration.version, migration.description.to_string()))
        .collect()
}

async fn applied_versions(pool: &PgPool) -> Result<Vec<i64>, String> {
    let exists: bool = sqlx::query("select to_regclass('_sqlx_migrations') is not null")
        .fetch_one(pool)
        .await
        .map_err(|error| plain(&error))?
        .get(0);
    if !exists {
        return Ok(Vec::new());
    }
    let rows = sqlx::query("select version from _sqlx_migrations where success order by version")
        .fetch_all(pool)
        .await
        .map_err(|error| plain(&error))?;
    Ok(rows.iter().map(|row| row.get(0)).collect())
}

/// Bring the database up to date. It must be run as the owner of the schema; the first migration refuses anyone
/// else, and a refused run leaves nothing behind.
pub async fn migrate(pool: &PgPool) -> Result<Migrated, String> {
    run_migrations(pool, None).await
}

/// Bring the database up to a given version and no further: a database as an older release left it, so that a test
/// can write what that release wrote and then migrate the rest (M5, task 1b: a digest that switches algorithm).
pub async fn migrate_to(pool: &PgPool, version: i64) -> Result<Migrated, String> {
    run_migrations(pool, Some(version)).await
}

async fn run_migrations(pool: &PgPool, target: Option<i64>) -> Result<Migrated, String> {
    let who: String = sqlx::query("select current_user::text")
        .fetch_one(pool)
        .await
        .map_err(|error| plain(&error))?
        .get(0);
    if who != OWNER {
        return Err(format!("migrations are applied as {OWNER}, not as {who}"));
    }
    let before = applied_versions(pool).await?;
    // a database a newer release migrated: its migrations are not ours to apply or undo (M6, task 4, OPS-003)
    let known = MIGRATOR.iter().map(|m| m.version).max().unwrap_or(0);
    if let Some(&applied) = before.iter().max()
        && applied > known
    {
        return Err(format!(
            "the database is at schema version {applied}, newer than this program knows ({known}): \
             run the release that made it, or a newer one"
        ));
    }
    let ran = match target {
        Some(version) => MIGRATOR.run_to(version, pool).await,
        None => MIGRATOR.run(pool).await,
    };
    ran.map_err(|error| match &error {
        sqlx::migrate::MigrateError::Execute(inner) => plain(inner),
        sqlx::migrate::MigrateError::ExecuteMigration(inner, version) => {
            format!("migration {version:04} failed: {}", plain(inner))
        }
        other => other.to_string(),
    })?;
    let after = applied_versions(pool).await?;
    Ok(Migrated {
        applied: after
            .iter()
            .copied()
            .filter(|version| !before.contains(version))
            .collect(),
        version: after.last().copied().unwrap_or(0),
    })
}
