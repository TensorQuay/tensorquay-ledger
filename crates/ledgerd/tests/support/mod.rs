//! The test service the end-to-end tests start (M5, task 1): `ledgerd serve` on a port the system chooses, which
//! stops when its test ends, however the test ends.
//!
//! The service is started with `LEDGER_STOP_WITH_STDIN=1` and a pipe to its input that only the test holds. A test
//! that ends or panics stops it in `Drop`; a test process that is killed (a break run's `timeout`, a Ctrl+C) has its
//! pipe closed by the system, and the service stops by itself. Each test file uses part of this module.
#![allow(dead_code)]

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use std::io::{BufRead, BufReader};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::Duration;

pub struct Service {
    child: Child,
    pub url: String,
    /// The owner's credential (M3), for the tests whose every call through tql carries it.
    pub credential: String,
    /// The only pipe to the service's input. Held, never written to.
    _input: ChildStdin,
}

/// The modules this build carries, as `ledgerd migrate` applies them (M8, task 2c): all three by default, each alone or
/// none in DEP-003's builds.
pub fn modules() -> Vec<ledger_kernel::ModuleMigrations> {
    #[allow(unused_imports)]
    use ledger_gate::module::Module;
    #[allow(unused_mut)]
    let mut list = Vec::new();
    #[cfg(feature = "mod-customers")]
    list.extend(ledger_mod_customers::Customers.migrations());
    #[cfg(feature = "mod-sales")]
    list.extend(ledger_mod_sales::Sales.migrations());
    #[cfg(feature = "mod-stock")]
    list.extend(ledger_mod_stock::Stock.migrations());
    list
}

/// The registry this build serves: the core's commands and reads, then its modules' (M8, task 4: stock brings the first
/// module commands, and the service lists them wherever it runs).
// each push is under its own feature, so the list can't be one vec![]
#[allow(clippy::vec_init_then_push)]
pub fn all_modules() -> ledger_gate::module::Modules {
    #[allow(unused_mut)]
    let mut list: Vec<Box<dyn ledger_gate::module::Module>> = Vec::new();
    #[cfg(feature = "mod-customers")]
    list.push(Box::new(ledger_mod_customers::Customers));
    #[cfg(feature = "mod-sales")]
    list.push(Box::new(ledger_mod_sales::Sales));
    #[cfg(feature = "mod-stock")]
    list.push(Box::new(ledger_mod_stock::Stock));
    ledger_gate::module::Modules::new(list).expect("the modules fit together")
}

/// The contract of this build: the core's commands and reads, then its modules'.
pub fn registry() -> ledger_api::Registry {
    all_modules().catalogue().registry()
}

/// The registry version this build serves: the core's, then each module's, by name (M8, task 2c).
pub fn registry_version() -> String {
    #[allow(unused_mut)]
    let mut version = ledger_gate::REGISTRY_VERSION.to_string();
    #[cfg(feature = "mod-customers")]
    version.push_str(&format!("+customers.{}", ledger_mod_customers::VERSION));
    #[cfg(feature = "mod-sales")]
    version.push_str(&format!("+sales.{}", ledger_mod_sales::VERSION));
    #[cfg(feature = "mod-stock")]
    version.push_str(&format!("+stock.{}", ledger_mod_stock::VERSION));
    version
}

/// A database as `ledgerd migrate` leaves it for this build: the core's migrations, then its modules' (M8, task 2c). The
/// service serves no other: a module it carries must be migrated.
pub async fn fresh() -> TestDb {
    TestDb::fresh_with(&modules()).await
}

/// The command every test service starts from: `ledgerd serve` with the database's settings and nothing else of the
/// machine's, on a port the system chooses, stopping with its input, and running the jobs of every tick only. The
/// nightly kinds are due by the hour of the day: a test service that ran them would write a checkpoint into a test's
/// record at night and not by day (M6, the correction of 7 December 2026). A test of them names its own `LEDGER_JOBS`.
pub fn service_command(db: &TestDb) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ledgerd"));
    command
        .arg("serve")
        .env_clear()
        .envs(db.env(Role::App))
        .env("LEDGER_LISTEN", "127.0.0.1:0")
        .env("LEDGER_STOP_WITH_STDIN", "1")
        .env("LEDGER_JOBS", "expire,follow-up");
    command
}

impl Service {
    pub fn start(db: &TestDb) -> Self {
        Self::start_from(service_command(db), Stdio::null())
    }

    /// The same, with what the service writes to its error output (its log) kept in `log` (M6, task 4).
    pub fn start_logged(db: &TestDb, log: &std::path::Path) -> Self {
        Self::start_from(
            service_command(db),
            Stdio::from(std::fs::File::create(log).unwrap()),
        )
    }

    /// A service from a command a test changed (a setting more, or one less), its error output to `errors`.
    pub fn start_from(mut command: Command, errors: Stdio) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(errors)
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let mut first = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut first)
            .unwrap();
        let address = first
            .trim()
            .strip_prefix("listening on ")
            .expect("the address")
            .to_string();
        Self {
            child,
            url: format!("http://{address}"),
            credential: String::new(),
            _input: input,
        }
    }
}

impl Service {
    /// Kill the service at once (SIGKILL): no clean stop, as a power cut would (M6, task 5, OPS-006).
    pub fn kill_now(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status()
            .ok();
        for _ in 0..50 {
            if self.child.try_wait().ok().flatten().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        self.child.kill().ok();
    }
}

/// Where words still stand (M8): every column of every table and materialized view of every schema of ours, taken from the
/// catalogue, so that a table that comes later is searched by itself. A word of eight digits or more is a phone number,
/// found however it is written. The answer names each place once, as `schema.table.column`, with the words found there.
///
/// Every type is searched but those that cannot hold a word; a type nobody thought of is searched too.
pub async fn left_of(
    db: &TestDb,
    words: &[&str],
) -> std::collections::BTreeMap<String, Vec<String>> {
    let columns: Vec<(String, String)> = sqlx::query_as(
        "select format('%I.%I', n.nspname, c.relname), a.attname::text \
           from pg_attribute a \
           join pg_class c on c.oid = a.attrelid \
           join pg_namespace n on n.oid = c.relnamespace \
          where c.relkind in ('r', 'p', 'm') and a.attnum > 0 and not a.attisdropped \
            and n.nspname !~ '^pg_' and n.nspname <> 'information_schema' \
            and a.atttypid not in ('uuid'::regtype, 'bytea'::regtype, 'boolean'::regtype, 'smallint'::regtype, \
                                   'integer'::regtype, 'bigint'::regtype, 'numeric'::regtype, 'date'::regtype, \
                                   'time'::regtype, 'interval'::regtype, 'timestamptz'::regtype, 'timestamp'::regtype) \
          order by 1, 2",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert!(
        columns.len() > 100,
        "the catalogue was not read: {columns:?}"
    );
    let mut left = std::collections::BTreeMap::new();
    for (table, column) in &columns {
        for word in words {
            let phone = word.len() >= 8 && word.chars().all(|c| c.is_ascii_digit());
            let pattern = if phone {
                word.chars()
                    .map(String::from)
                    .collect::<Vec<_>>()
                    .join("[ .()-]*")
            } else {
                word.chars()
                    .map(|c| {
                        if c.is_alphanumeric() || c == ' ' {
                            c.to_string()
                        } else {
                            format!("\\{c}")
                        }
                    })
                    .collect()
            };
            let found: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "select exists (select from {table} t where t.\"{column}\"::text ~* $1)"
            )))
            .bind(&pattern)
            .fetch_one(&db.owner)
            .await
            .unwrap();
            if found {
                left.entry(format!("{table}.{column}"))
                    .or_insert_with(Vec::new)
                    .push(word.to_string());
            }
        }
    }
    left
}
