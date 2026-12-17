//! Tests of running a whole suite (work package P0-02, third task): cases RUN-003 and RUN-007 to RUN-010.
//! Written before the code they test.

use ledger_sim::runner::{RunConfig, run_suite};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn stub() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stub-tql.sh")
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("ledger-sim-suite-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Write a case file: one step, an expected exit code, an optional expected rule, and what it covers.
fn write_case(
    dir: &Path,
    id: &str,
    covers: &[&str],
    step: &str,
    exit_code: u8,
    rule: Option<&str>,
    unchanged: bool,
) {
    let covers = covers
        .iter()
        .map(|c| format!("\"{c}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let mut text = format!(
        "id = \"{id}\"\ntitle = \"t\"\ncovers = [{covers}]\nlevel = 0\n\n[[when]]\ntql = \"{step}\"\n\n[then]\nexit_code = {exit_code}\n"
    );
    if unchanged {
        text.push_str("record = \"unchanged\"\n");
    }
    if let Some(rule) = rule {
        text.push_str(&format!(
            "\n[then.error]\ncode = \"refused\"\nrule = \"{rule}\"\n"
        ));
    }
    fs::write(dir.join(format!("{id}.toml")), text).unwrap();
}

#[test]
fn run_007_one_failure_does_not_hide_the_rest() {
    let dir = scratch_dir("seven");
    for n in (1..=10).rev() {
        let id = format!("RUN-{n:03}");
        // the third case expects a refusal the stand-in does not give
        if n == 3 {
            write_case(
                &dir,
                &id,
                &["F-VE-6"],
                "reply ok",
                2,
                Some("entry.balances"),
                false,
            );
        } else {
            write_case(&dir, &id, &["F-VE-6"], "reply ok", 0, None, false);
        }
    }
    let report = run_suite(&dir, &RunConfig::new(stub()));
    let ids: Vec<&str> = report.results.iter().map(|r| r.id.as_str()).collect();
    let expected: Vec<String> = (1..=10).map(|n| format!("RUN-{n:03}")).collect();
    assert_eq!(ids, expected, "all ten cases must run, in id order");
    assert_eq!(
        (report.passed(), report.failed(), report.errors()),
        (9, 1, 0)
    );
    assert_ne!(report.exit_code(), 0);
}

#[test]
fn run_003_the_report_is_by_case_and_by_requirement() {
    let dir = scratch_dir("three");
    write_case(&dir, "KER-001", &["F-CM-1"], "reply ok", 0, None, false);
    write_case(
        &dir,
        "KER-003",
        &["F-CM-5", "F-HI-1"],
        "reply refused entry.balances",
        2,
        Some("entry.balances"),
        false,
    );
    write_case(
        &dir,
        "KER-005",
        &["F-CM-5"],
        "reply refused entry.balances",
        2,
        Some("stock.no-negative"),
        false,
    );
    write_case(&dir, "EVT-002", &["F-CM-1"], "reply ok", 0, None, false);
    write_case(
        &dir,
        "EVT-003",
        &["F-HI-1"],
        "reply ok",
        2,
        Some("entry.balances"),
        false,
    );
    let report = run_suite(&dir, &RunConfig::new(stub()));
    assert_eq!((report.passed(), report.failed()), (3, 2));
    let by = report.by_requirement();
    assert_eq!(by["F-CM-1"].passed, vec!["EVT-002", "KER-001"]);
    assert!(by["F-CM-1"].failed.is_empty());
    assert_eq!(by["F-CM-5"].passed, vec!["KER-003"]);
    assert_eq!(by["F-CM-5"].failed, vec!["KER-005"]);
    assert_eq!(by["F-HI-1"].failed, vec!["EVT-003"]);
    let text = report.to_text();
    println!("{text}");
    assert!(text.contains("cases: 5"), "{text}");
    assert!(
        text.contains("FAIL KER-005") && text.contains("stock.no-negative"),
        "{text}"
    );
    assert!(
        text.contains("F-CM-5") && text.contains("1 passed, 1 failed (KER-005)"),
        "{text}"
    );
}

#[test]
fn run_009_the_same_suite_twice_gives_the_same_report() {
    let dir = scratch_dir("nine");
    write_case(&dir, "KER-001", &["F-CM-1"], "reply ok", 0, None, false);
    write_case(
        &dir,
        "KER-003",
        &["F-CM-5"],
        "reply ok",
        2,
        Some("entry.balances"),
        false,
    );
    let first = run_suite(&dir, &RunConfig::new(stub())).to_text();
    let second = run_suite(&dir, &RunConfig::new(stub())).to_text();
    assert_eq!(first, second);
}

#[test]
fn run_010_a_broken_case_file_is_counted_apart_and_the_rest_still_run() {
    let dir = scratch_dir("ten");
    write_case(&dir, "KER-001", &["F-CM-1"], "reply ok", 0, None, false);
    fs::write(dir.join("KER-002.toml"), "id = ").unwrap();
    write_case(&dir, "KER-003", &["F-CM-5"], "reply ok", 0, None, false);
    let report = run_suite(&dir, &RunConfig::new(stub()));
    assert_eq!(report.results.len(), 2, "the two good cases still run");
    assert_eq!(report.passed(), 2);
    assert_eq!(report.broken.len(), 1);
    assert!(
        report.broken[0].contains("KER-002.toml"),
        "{:?}",
        report.broken
    );
    assert_ne!(report.exit_code(), 0, "a broken case file is never a pass");
    assert!(report.to_text().contains("broken case files: 1"));
}

#[test]
fn run_008_record_unchanged_is_checked_not_assumed() {
    let dir = scratch_dir("eight");
    let state = dir.join("state.txt");
    fs::write(&state, "opening state\n").unwrap();
    let config = RunConfig {
        state_hash: Some(String::from("state hash")),
        env: vec![(String::from("STUB_STATE"), state.display().to_string())],
        ..RunConfig::new(stub())
    };
    let cases = dir.join("cases");
    fs::create_dir_all(&cases).unwrap();
    // an honest refusal: nothing is written
    write_case(
        &cases,
        "KER-003",
        &["F-CM-5"],
        "reply refused entry.balances",
        2,
        Some("entry.balances"),
        true,
    );
    // a refusal that writes all the same
    write_case(
        &cases,
        "KER-004",
        &["F-HI-1"],
        "sneaky entry.balances",
        2,
        Some("entry.balances"),
        true,
    );
    let report = run_suite(&cases, &config);
    assert_eq!(
        (report.passed(), report.failed()),
        (1, 1),
        "{}",
        report.to_text()
    );
    assert!(
        report.to_text().contains("FAIL KER-004") && report.to_text().contains("record: changed"),
        "{}",
        report.to_text()
    );
    // with no way to read the state, such a case cannot be judged: an error, never a pass
    let blind = run_suite(
        &cases,
        &RunConfig {
            env: config.env.clone(),
            ..RunConfig::new(stub())
        },
    );
    assert_eq!(blind.passed(), 0, "{}", blind.to_text());
    assert_eq!(blind.errors(), 2);
}

#[test]
fn an_empty_suite_is_not_a_pass() {
    let dir = scratch_dir("empty");
    let report = run_suite(&dir, &RunConfig::new(stub()));
    assert_eq!(report.results.len(), 0);
    assert_ne!(report.exit_code(), 0);
}

#[test]
fn the_program_runs_a_directory_of_cases_and_reports() {
    let dir = scratch_dir("program");
    write_case(&dir, "KER-001", &["F-CM-1"], "reply ok", 0, None, false);
    write_case(
        &dir,
        "KER-003",
        &["F-CM-5"],
        "reply ok",
        2,
        Some("entry.balances"),
        false,
    );
    let output = Command::new(env!("CARGO_BIN_EXE_ledger-sim"))
        .args(["run-cases", "--program"])
        .arg(stub())
        .arg(&dir)
        .output()
        .expect("the simulator program must start");
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(1),
        "one case fails, so the exit code is 1: {text}"
    );
    assert!(
        text.contains("cases: 2") && text.contains("FAIL KER-003"),
        "{text}"
    );
    fs::remove_file(dir.join("KER-003.toml")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ledger-sim"))
        .args(["run-cases", "--program"])
        .arg(stub())
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let usage = Command::new(env!("CARGO_BIN_EXE_ledger-sim"))
        .output()
        .unwrap();
    assert_eq!(
        usage.status.code(),
        Some(64),
        "with no arguments it explains itself and exits 64"
    );
}
