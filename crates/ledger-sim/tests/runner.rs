//! Tests of the suite runner (work package P0-02, second task): cases RUN-001, RUN-002, RUN-004 to RUN-006.
//! Written before the code they test. The runner drives a stand-in command line, `fixtures/stub-tql.sh`.

use ledger_sim::case::{Case, parse_case};
use ledger_sim::runner::{Outcome, RunConfig, run_case, split_args};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn stub() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stub-tql.sh")
}

fn config() -> RunConfig {
    RunConfig {
        time_limit: Duration::from_secs(5),
        ..RunConfig::new(stub())
    }
}

/// A case with the given steps, expecting the given exit code and, if any, error code and rule.
fn case(steps: &[&str], exit_code: u8, error: Option<(&str, Option<&str>)>) -> Case {
    let mut text =
        String::from("id = \"RUN-001\"\ntitle = \"t\"\ncovers = [\"F-VE-6\"]\nlevel = 0\n");
    for step in steps {
        text.push_str(&format!("\n[[when]]\ntql = \"{step}\"\n"));
    }
    text.push_str(&format!("\n[then]\nexit_code = {exit_code}\n"));
    if let Some((code, rule)) = error {
        text.push_str(&format!("\n[then.error]\ncode = \"{code}\"\n"));
        if let Some(rule) = rule {
            text.push_str(&format!("rule = \"{rule}\"\n"));
        }
    }
    parse_case(&text).expect("the test's own case must be well formed")
}

fn reasons(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Pass => String::from("pass"),
        Outcome::Fail(reasons) => reasons.join(" | "),
        Outcome::Error(reason) => format!("error: {reason}"),
    }
}

#[test]
fn run_001_a_true_case_passes() {
    let result = run_case(&case(&["reply ok"], 0, None), &config());
    assert_eq!(
        result.outcome,
        Outcome::Pass,
        "{}",
        reasons(&result.outcome)
    );
    assert_eq!(result.steps.len(), 1);
    assert_eq!(result.steps[0].exit_code, Some(0));
}

#[test]
fn run_002_a_false_case_fails_and_shows_expected_against_actual() {
    let result = run_case(
        &case(&["reply ok"], 2, Some(("refused", Some("entry.balances")))),
        &config(),
    );
    let why = reasons(&result.outcome);
    assert!(matches!(result.outcome, Outcome::Fail(_)), "{why}");
    assert!(why.contains("exit code: expected 2, actual 0"), "{why}");
}

#[test]
fn a_refusal_with_the_right_rule_passes_and_with_the_wrong_rule_fails() {
    let right = run_case(
        &case(
            &["reply refused entry.balances"],
            2,
            Some(("refused", Some("entry.balances"))),
        ),
        &config(),
    );
    assert_eq!(right.outcome, Outcome::Pass, "{}", reasons(&right.outcome));
    let wrong = run_case(
        &case(
            &["reply refused stock.no-negative"],
            2,
            Some(("refused", Some("entry.balances"))),
        ),
        &config(),
    );
    let why = reasons(&wrong.outcome);
    assert!(
        why.contains("entry.balances") && why.contains("stock.no-negative"),
        "{why}"
    );
}

#[test]
fn a_reply_must_agree_with_its_exit_code() {
    // the reply says ok while the program exits with 2: the two must not disagree
    let result = run_case(
        &case(&["reply ok-but-exit-2"], 2, Some(("refused", None))),
        &config(),
    );
    let why = reasons(&result.outcome);
    assert!(matches!(result.outcome, Outcome::Fail(_)), "{why}");
    assert!(why.contains("ok"), "{why}");
}

#[test]
fn run_004_a_missing_program_is_an_error_not_a_pass() {
    let config = RunConfig {
        time_limit: Duration::from_secs(5),
        ..RunConfig::new(PathBuf::from("/nonexistent/tql"))
    };
    let result = run_case(&case(&["reply ok"], 0, None), &config);
    assert!(
        matches!(result.outcome, Outcome::Error(_)),
        "{}",
        reasons(&result.outcome)
    );
}

#[test]
fn run_005_a_step_that_hangs_is_stopped_and_fails() {
    let config = RunConfig {
        time_limit: Duration::from_millis(300),
        ..RunConfig::new(stub())
    };
    let started = Instant::now();
    let result = run_case(&case(&["hang"], 0, None), &config);
    let why = reasons(&result.outcome);
    assert!(matches!(result.outcome, Outcome::Fail(_)), "{why}");
    assert!(why.contains("timed out"), "{why}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the runner waited for the hung step"
    );
}

#[test]
fn run_006_a_reply_that_is_not_the_envelope_fails_and_says_why() {
    let garbage = run_case(&case(&["garbage"], 0, None), &config());
    let why = reasons(&garbage.outcome);
    assert!(matches!(garbage.outcome, Outcome::Fail(_)), "{why}");
    assert!(why.contains("not JSON"), "{why}");
    let missing = run_case(&case(&["reply no-correlation"], 0, None), &config());
    let why = reasons(&missing.outcome);
    assert!(why.contains("correlation_id"), "{why}");
}

#[test]
fn steps_run_in_order_and_only_the_last_is_judged() {
    let result = run_case(
        &case(
            &["reply ok", "reply refused entry.balances"],
            2,
            Some(("refused", None)),
        ),
        &config(),
    );
    assert_eq!(
        result.outcome,
        Outcome::Pass,
        "{}",
        reasons(&result.outcome)
    );
    assert_eq!(result.steps.len(), 2);
    assert_eq!(result.steps[0].args, vec!["reply", "ok"]);
    assert_eq!(result.steps[1].exit_code, Some(2));
}

#[test]
fn an_earlier_step_must_succeed() {
    let result = run_case(&case(&["exit 3", "reply ok"], 0, None), &config());
    let why = reasons(&result.outcome);
    assert!(matches!(result.outcome, Outcome::Fail(_)), "{why}");
    assert!(why.contains("step 1"), "{why}");
    assert_eq!(
        result.steps.len(),
        1,
        "the steps after a failed one must not run"
    );
}

#[test]
fn arguments_are_split_as_a_shell_would() {
    assert_eq!(
        split_args("journal post --dry-run").unwrap(),
        vec!["journal", "post", "--dry-run"]
    );
    assert_eq!(
        split_args("party add --name 'Alice Tan'").unwrap(),
        vec!["party", "add", "--name", "Alice Tan"]
    );
    assert_eq!(split_args("a   b").unwrap(), vec!["a", "b"]);
    assert_eq!(
        split_args("note --text ''").unwrap(),
        vec!["note", "--text", ""]
    );
    assert!(
        split_args("party add --name 'Alice").is_err(),
        "an open quote must be refused"
    );
    let result = run_case(
        &case(&["count-args one 'two words' three"], 0, None),
        &config(),
    );
    assert_eq!(
        result.outcome,
        Outcome::Pass,
        "{}",
        reasons(&result.outcome)
    );
    assert!(
        result.steps[0].stdout.contains("\"count\":3"),
        "{}",
        result.steps[0].stdout
    );
}

#[test]
fn every_difference_is_listed_in_words_a_person_can_act_on() {
    // one case, three things wrong at once: the exit code, the rule, and a missing envelope field
    let wrong = run_case(
        &case(
            &["reply refused stock.no-negative"],
            4,
            Some(("invalid", Some("entry.balances"))),
        ),
        &config(),
    );
    let Outcome::Fail(reasons) = &wrong.outcome else {
        panic!("expected a failure")
    };
    for reason in reasons {
        println!("reason -> {reason}");
    }
    assert_eq!(
        reasons.len(),
        3,
        "exit code, error code and rule must each be named: {reasons:?}"
    );
    let missing = run_case(&case(&["reply no-correlation"], 0, None), &config());
    println!("reason -> {}", reasons_of(&missing.outcome));
    let garbage = run_case(&case(&["garbage"], 0, None), &config());
    println!("reason -> {}", reasons_of(&garbage.outcome));
    let hung = run_case(
        &case(&["hang"], 0, None),
        &RunConfig {
            time_limit: Duration::from_millis(200),
            ..RunConfig::new(stub())
        },
    );
    println!("reason -> {}", reasons_of(&hung.outcome));
    let absent = run_case(
        &case(&["reply ok"], 0, None),
        &RunConfig {
            time_limit: Duration::from_secs(1),
            ..RunConfig::new(PathBuf::from("/nonexistent/tql"))
        },
    );
    println!("reason -> {}", reasons_of(&absent.outcome));
}

fn reasons_of(outcome: &Outcome) -> String {
    reasons(outcome)
}
