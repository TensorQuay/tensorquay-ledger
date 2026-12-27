//! `ledgerd pack`: packs installed by the installer (M7, task 2; decision 0012). It signs in as the owner of the schema,
//! as `migrate` and `init` do, and opens the gate as the installer's: the running service cannot install a pack.
//!
//!   ledgerd pack install <file> [--dry-run]    the plan, its preview, and the install; one JSON object
//!   ledgerd pack upgrade <file> [--dry-run]    a higher version: what is new made, what changed set again
//!   ledgerd pack remove <code>                 its objects retired, or kept and released; one JSON object
//!   ledgerd pack list                          the packs, their state, and what each made
//!
//! Exit codes: 0 done (or already installed), 4 the manifest has a fault or the install is refused, 1 it failed,
//! 64 the words are not known, 78 a setting is missing or wrong.

use ledger_gate::Gate;
use ledger_kernel::{Role, Settings, connect};
use ledger_services::packs::{Manifest, Outcome, install, remove, upgrade};
use serde_json::{Map, Value, json};
use std::io::{BufRead, IsTerminal};
use std::process::ExitCode;

const USAGE: &str = "usage: ledgerd pack install <file> [--dry-run] | ledgerd pack upgrade <file> [--dry-run] \
     | ledgerd pack remove <code> | ledgerd pack list";

pub async fn run(arguments: &[&str]) -> ExitCode {
    match arguments {
        ["install", file] => installing(file, false).await,
        ["install", file, "--dry-run"] | ["install", "--dry-run", file] => {
            installing(file, true).await
        }
        ["upgrade", file] => upgrading(file, false).await,
        ["upgrade", file, "--dry-run"] | ["upgrade", "--dry-run", file] => {
            upgrading(file, true).await
        }
        ["remove", code] => removing(code).await,
        ["list"] => listing().await,
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(64)
        }
    }
}

/// The gate as the installer's: signed in as the owner of the schema.
async fn gate() -> Result<Gate, ExitCode> {
    let settings = Settings::from_env(Role::Owner).map_err(|problem| {
        eprintln!("ledgerd: {problem}. A pack is installed as the owner of the schema.");
        ExitCode::from(78)
    })?;
    let pool = connect(&settings, 4).await.map_err(|problem| {
        eprintln!("ledgerd: {problem}");
        ExitCode::from(1)
    })?;
    Gate::open_as_installer(pool)
        .await
        .and_then(crate::modules::wire)
        .map_err(|problem| {
            eprintln!("ledgerd: {problem}");
            ExitCode::from(1)
        })
}

/// A manifest read from its file: the file as it is now, each time. Its faults are said, each on a line.
fn read(file: &str) -> Result<Manifest, ExitCode> {
    let text = std::fs::read_to_string(file).map_err(|problem| {
        eprintln!("ledgerd: the file {file} cannot be read: {problem}");
        ExitCode::from(4)
    })?;
    Manifest::parse(&text).map_err(|faults| {
        for fault in faults {
            eprintln!("ledgerd: {fault}");
        }
        ExitCode::from(4)
    })
}

/// Said before a pack for tests makes anything.
const FOR_TESTS: &str = "a pack for tests. A real shop takes its country's pack: what this one makes can't be handed over later";

/// Asked on a terminal only: a script that installs one has read what was said, or its writer has.
fn agreed(answer: &mut impl BufRead) -> bool {
    eprint!("Install it in this business? Type yes: ");
    let mut said = String::new();
    answer.read_line(&mut said).is_ok() && said.trim() == "yes"
}

async fn installing(file: &str, dry_run: bool) -> ExitCode {
    let manifest = match read(file) {
        Ok(manifest) => manifest,
        Err(exit) => return exit,
    };
    if manifest.header.for_tests {
        eprintln!("ledgerd: {} is {FOR_TESTS}", manifest.header.code);
        let stdin = std::io::stdin();
        if !dry_run && stdin.is_terminal() && !agreed(&mut stdin.lock()) {
            eprintln!("ledgerd: nothing was installed");
            return ExitCode::from(4);
        }
    }
    let gate = match gate().await {
        Ok(gate) => gate,
        Err(code) => return code,
    };
    said(install(&gate, &manifest, dry_run, fault_point()).await)
}

async fn upgrading(file: &str, dry_run: bool) -> ExitCode {
    let manifest = match read(file) {
        Ok(manifest) => manifest,
        Err(exit) => return exit,
    };
    let gate = match gate().await {
        Ok(gate) => gate,
        Err(exit) => return exit,
    };
    said(upgrade(&gate, &manifest, dry_run, fault_point()).await)
}

async fn removing(code: &str) -> ExitCode {
    let gate = match gate().await {
        Ok(gate) => gate,
        Err(exit) => return exit,
    };
    said(remove(&gate, code, fault_point()).await)
}

/// How it ended, said: one JSON object when something was done; each reason, when it was refused.
fn said(outcome: Outcome) -> ExitCode {
    match outcome {
        Outcome::AlreadyInstalled { pack, version } => {
            println!("{pack} {version} is already installed: nothing to do");
            ExitCode::SUCCESS
        }
        Outcome::Planned(plan) => {
            let steps: Vec<Value> = plan
                .steps
                .iter()
                .map(|step| {
                    json!({"object": format!("{} {}", step.kind, step.code), "command": step.command,
                           "key": step.key})
                })
                .collect();
            let mut said = json!({"pack": plan.pack, "version": plan.version, "dry_run": true, "steps": steps});
            if !plan.skipped.is_empty() {
                said["skipped"] = json!(plan.skipped);
            }
            if !plan.warnings.is_empty() {
                said["warnings"] = json!(plan.warnings);
            }
            if !plan.kept.is_empty() {
                said["kept"] = json!(plan.kept);
            }
            println!("{said}");
            ExitCode::SUCCESS
        }
        Outcome::Installed {
            pack,
            version,
            made,
            already,
            skipped,
            kept,
        } => {
            let mut said = json!({"pack": pack, "version": version, "state": "installed", "made": made, "already": already});
            if !skipped.is_empty() {
                said["skipped"] = json!(skipped);
            }
            if !kept.is_empty() {
                said["kept"] = json!(kept);
            }
            // a business set up before: its answers come to more now
            if matches!(pack.as_str(), "stock" | "sales") {
                said["next"] = json!(
                    "if this business was set up with tql setup, apply the same answers once more (tql setup --answers \
                     <file>): it makes what this pack adds, and nothing twice"
                );
            }
            println!("{said}");
            ExitCode::SUCCESS
        }
        Outcome::Upgraded {
            pack,
            from,
            version,
            made,
            retired,
            skipped,
            kept,
        } => {
            let mut said = json!({"pack": pack, "from": from, "version": version, "state": "installed", "made": made, "retired": retired});
            if !skipped.is_empty() {
                said["skipped"] = json!(skipped);
            }
            if !kept.is_empty() {
                said["kept"] = json!(kept);
            }
            println!("{said}");
            ExitCode::SUCCESS
        }
        Outcome::Removed {
            pack,
            version,
            retired,
            kept,
        } => {
            println!(
                "{}",
                json!({"pack": pack, "version": version, "state": "removed", "retired": retired, "kept": kept})
            );
            ExitCode::SUCCESS
        }
        Outcome::AlreadyRemoved { pack } => {
            println!("{pack} is already removed: nothing to do");
            ExitCode::SUCCESS
        }
        Outcome::Refused(lines) => {
            for line in lines {
                eprintln!("ledgerd: {line}");
            }
            ExitCode::from(4)
        }
        Outcome::Failed(problem) => {
            eprintln!("ledgerd: {problem}");
            ExitCode::from(1)
        }
    }
}

/// The installer's fault point from `LEDGER_FAULT_POINT`, in a build with the feature `fault-points` only (M7, task 3):
/// `pack.after-step:<n>` aborts the process right after the nth step is recorded, as a machine going down would.
#[cfg(feature = "fault-points")]
fn fault_point() -> Option<fn(usize)> {
    fn stop(step: usize) {
        if std::env::var("LEDGER_FAULT_POINT")
            .is_ok_and(|point| point == format!("pack.after-step:{step}"))
        {
            eprintln!("ledgerd: a test build, stopping at the fault point pack.after-step:{step}");
            std::process::abort();
        }
    }
    Some(stop)
}

/// A normal build has no fault point and never reads the variable.
#[cfg(not(feature = "fault-points"))]
fn fault_point() -> Option<fn(usize)> {
    None
}

async fn listing() -> ExitCode {
    let gate = match gate().await {
        Ok(gate) => gate,
        Err(code) => return code,
    };
    let reply = gate.read("pack.list", &Map::new()).await;
    match reply.result_value() {
        Some(result) => {
            println!("{result}");
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("ledgerd: the packs cannot be read");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::agreed;

    /// Only the whole word installs a pack for tests: not a return pressed in passing, nor a closed input.
    #[test]
    fn only_yes_is_yes() {
        for (typed, installs) in [
            ("yes\n", true),
            ("", false),
            ("\n", false),
            ("y\n", false),
            ("no\n", false),
        ] {
            assert_eq!(agreed(&mut typed.as_bytes()), installs, "{typed:?}");
        }
    }
}
