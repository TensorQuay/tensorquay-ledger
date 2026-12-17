//! The service of TensorQuay Ledger.
//!
//! `ledgerd migrate` brings the database up to date, signed in as the owner of the schema; `ledgerd init` then creates
//! its one business. `ledgerd serve` is the
//! service: the HTTP interface, on this machine only, signed in as the service role (see `serve.rs`). `ledgerd job run
//! <kind>` runs one kind of job once, for the operator (M6, task 1), and prints the run as JSON. `ledgerd pack` installs
//! a pack, as the owner of the schema (M7, task 2; see `pack.rs`).
//!
//! Exit codes: 0 done, 1 it failed, 2 an unknown kind of job, 4 a pack is refused, 64 the words on the command line are not known, 78 a setting is missing or
//! wrong.

mod init;
mod mcp;
mod pack;
mod page;
mod serve;

use ledger_kernel::{Role, Settings, connect, migrate, migrations};
use std::process::ExitCode;

const USAGE: &str = "usage: ledgerd migrate | ledgerd init --business <name> --time-zone <zone> [--credential-file <path>] \
     | ledgerd credential reset-owner --credential-file <path> | ledgerd serve | ledgerd job run <kind> \
     | ledgerd pack install <file> [--dry-run] | ledgerd pack upgrade <file> [--dry-run] \
     | ledgerd pack remove <code> | ledgerd pack list";

#[tokio::main]
async fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["migrate"] => run_migrations().await,
        ["serve"] => serve::run().await,
        ["job", "run", kind] => serve::job_run(kind).await,
        ["init", ref rest @ ..] => init::run(rest).await,
        ["credential", "reset-owner", ref rest @ ..] => init::reset_owner(rest).await,
        ["pack", ref rest @ ..] => pack::run(rest).await,
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(64)
        }
    }
}

async fn run_migrations() -> ExitCode {
    let settings = match Settings::from_env(Role::Owner) {
        Ok(settings) => settings,
        Err(problem) => {
            eprintln!("ledgerd: {problem}. Migrations are applied as the owner of the schema.");
            return ExitCode::from(78);
        }
    };
    let pool = match connect(&settings, 1).await {
        Ok(pool) => pool,
        Err(problem) => {
            eprintln!("ledgerd: {problem}");
            return ExitCode::from(1);
        }
    };
    let outcome = migrate(&pool).await;
    pool.close().await;
    match outcome {
        Err(problem) => {
            eprintln!(
                "ledgerd: the migrations were not applied to {}: {problem}",
                settings.describe()
            );
            ExitCode::from(1)
        }
        Ok(done) if done.applied.is_empty() => {
            println!(
                "nothing to apply; the database is at version {}",
                done.version
            );
            ExitCode::SUCCESS
        }
        Ok(done) => {
            let names: Vec<String> = migrations()
                .into_iter()
                .filter(|(version, _)| done.applied.contains(version))
                .map(|(version, description)| format!("{version:04} {description}"))
                .collect();
            println!(
                "applied {} migrations ({}); the database is at version {}",
                names.len(),
                names.join(", "),
                done.version
            );
            ExitCode::SUCCESS
        }
    }
}
