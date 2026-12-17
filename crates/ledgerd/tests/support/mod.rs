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
