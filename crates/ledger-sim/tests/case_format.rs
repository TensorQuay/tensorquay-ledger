//! Tests of the case file format (work package P0-02, first task).
//! Written before the code they test.

use ledger_sim::case::{load_dir, parse_case};
use std::fs;
use std::path::PathBuf;

const REFERENCE: &str = r#"
id = "KER-003"
title = "An unbalanced entry is refused"
covers = ["F-HI-1", "F-CM-5"]
level = 2
world = "shop-tiny"

[given]
seed = 7
state = "opening-stock"

[[when]]
tql = "journal post --file unbalanced.json"

[then]
exit_code = 2
record = "unchanged"

[then.error]
code = "refused"
rule = "entry.balances"
"#;

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ledger-sim-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn minimal(id: &str) -> String {
    format!(
        "id = \"{id}\"\ntitle = \"t\"\ncovers = [\"F-CM-1\"]\nlevel = 2\n\n[[when]]\ntql = \"commands\"\n\n[then]\nexit_code = 0\n"
    )
}

#[test]
fn the_reference_case_parses_with_every_field() {
    let case = parse_case(REFERENCE).expect("the reference case must parse");
    assert_eq!(case.id, "KER-003");
    assert_eq!(case.title, "An unbalanced entry is refused");
    assert_eq!(case.covers, vec!["F-HI-1", "F-CM-5"]);
    assert_eq!(case.level, 2);
    assert_eq!(case.world.as_deref(), Some("shop-tiny"));
    assert_eq!(case.given.seed, Some(7));
    assert_eq!(case.given.state.as_deref(), Some("opening-stock"));
    assert_eq!(case.when.len(), 1);
    assert_eq!(case.when[0].tql, "journal post --file unbalanced.json");
    assert_eq!(case.then.exit_code, 2);
    assert_eq!(case.then.record.as_deref(), Some("unchanged"));
    let error = case.then.error.expect("an expected error");
    assert_eq!(error.code, "refused");
    assert_eq!(error.rule.as_deref(), Some("entry.balances"));
}

#[test]
fn a_minimal_case_parses() {
    let case = parse_case(&minimal("RUN-001")).expect("a minimal case must parse");
    assert_eq!(case.id, "RUN-001");
    assert!(case.world.is_none());
    assert!(case.then.error.is_none());
}

#[test]
fn a_case_without_an_id_is_refused_and_the_message_names_the_field() {
    let text = minimal("RUN-001").replace("id = \"RUN-001\"\n", "");
    let error = parse_case(&text).unwrap_err().to_string();
    assert!(error.contains("id"), "the message was: {error}");
}

#[test]
fn an_unknown_key_is_refused_and_named() {
    let text = format!(
        "{}\nsurprise = 1\n",
        minimal("RUN-001").replace("[[when]]", "expects = 3\n\n[[when]]")
    );
    let error = parse_case(&text).unwrap_err().to_string();
    assert!(
        error.contains("expects") || error.contains("surprise"),
        "the message was: {error}"
    );
}

#[test]
fn an_id_must_be_an_area_and_three_digits() {
    for bad in [
        "ker-003",
        "KER-3",
        "KER003",
        "K-003",
        "KERNEL-003",
        "KER-0034",
    ] {
        let error = parse_case(&minimal(bad)).unwrap_err().to_string();
        assert!(
            error.contains("id"),
            "{bad} was accepted or the message was unclear: {error}"
        );
    }
    for good in ["KER-003", "W1-010", "BLD-001"] {
        parse_case(&minimal(good)).unwrap_or_else(|e| panic!("{good} was refused: {e}"));
    }
}

#[test]
fn covers_must_hold_requirement_ids() {
    let text = minimal("RUN-001").replace("covers = [\"F-CM-1\"]", "covers = [\"something\"]");
    let error = parse_case(&text).unwrap_err().to_string();
    assert!(error.contains("covers"), "the message was: {error}");
    let empty = minimal("RUN-001").replace("covers = [\"F-CM-1\"]", "covers = []");
    assert!(
        parse_case(&empty).is_err(),
        "a case that covers nothing must be refused"
    );
}

#[test]
fn a_case_needs_at_least_one_step() {
    let text = "id = \"RUN-001\"\ntitle = \"t\"\ncovers = [\"F-CM-1\"]\nlevel = 2\nwhen = []\n\n[then]\nexit_code = 0\n";
    let error = parse_case(text).unwrap_err().to_string();
    assert!(error.contains("when"), "the message was: {error}");
}

#[test]
fn level_and_exit_code_must_be_in_range() {
    let level = minimal("RUN-001").replace("level = 2", "level = 5");
    assert!(
        parse_case(&level)
            .unwrap_err()
            .to_string()
            .contains("level")
    );
    let exit = minimal("RUN-001").replace("exit_code = 0", "exit_code = 7");
    assert!(
        parse_case(&exit)
            .unwrap_err()
            .to_string()
            .contains("exit_code")
    );
}

#[test]
fn the_expected_error_must_agree_with_the_exit_code() {
    // exit code 2 means refused; a case that expects "invalid" with it contradicts itself
    let text = REFERENCE.replace("code = \"refused\"", "code = \"invalid\"");
    let error = parse_case(&text).unwrap_err().to_string();
    assert!(error.contains("exit_code"), "the message was: {error}");
    // success with an expected error contradicts itself too
    let text = REFERENCE.replace("exit_code = 2", "exit_code = 0");
    assert!(parse_case(&text).is_err());
    // an unknown error code is refused
    let text = REFERENCE.replace("code = \"refused\"", "code = \"denied\"");
    assert!(parse_case(&text).unwrap_err().to_string().contains("code"));
}

#[test]
fn a_directory_loads_sorted_by_id() {
    let dir = scratch_dir("sorted");
    fs::create_dir_all(dir.join("kernel")).unwrap();
    fs::write(dir.join("RUN-002.toml"), minimal("RUN-002")).unwrap();
    fs::write(dir.join("kernel").join("KER-001.toml"), minimal("KER-001")).unwrap();
    fs::write(dir.join("RUN-001.toml"), minimal("RUN-001")).unwrap();
    fs::write(dir.join("notes.txt"), "not a case").unwrap();
    let cases = load_dir(&dir).expect("the directory must load");
    let ids: Vec<&str> = cases.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, vec!["KER-001", "RUN-001", "RUN-002"]);
}

#[test]
fn a_file_must_be_named_after_its_id() {
    let dir = scratch_dir("named");
    fs::write(dir.join("RUN-009.toml"), minimal("RUN-001")).unwrap();
    let error = load_dir(&dir).unwrap_err().to_string();
    assert!(error.contains("RUN-009.toml"), "the message was: {error}");
}

#[test]
fn an_id_is_never_used_twice() {
    let dir = scratch_dir("twice");
    fs::create_dir_all(dir.join("a")).unwrap();
    fs::create_dir_all(dir.join("b")).unwrap();
    fs::write(dir.join("a").join("RUN-001.toml"), minimal("RUN-001")).unwrap();
    fs::write(dir.join("b").join("RUN-001.toml"), minimal("RUN-001")).unwrap();
    let error = load_dir(&dir).unwrap_err().to_string();
    assert!(error.contains("RUN-001"), "the message was: {error}");
}

#[test]
fn a_broken_file_is_named_in_the_error() {
    let dir = scratch_dir("broken");
    fs::write(dir.join("RUN-001.toml"), "id = ").unwrap();
    let error = load_dir(&dir).unwrap_err().to_string();
    assert!(error.contains("RUN-001.toml"), "the message was: {error}");
}

#[test]
fn every_refusal_starts_with_the_field_at_fault() {
    let base = minimal("RUN-001");
    let faults = [
        ("id", minimal("ker-3")),
        ("title", base.replace("title = \"t\"", "title = \" \"")),
        (
            "covers",
            base.replace("covers = [\"F-CM-1\"]", "covers = [\"x\"]"),
        ),
        ("level", base.replace("level = 2", "level = 9")),
        ("when", base.replace("tql = \"commands\"", "tql = \"\"")),
        (
            "then.exit_code",
            base.replace("exit_code = 0", "exit_code = 9"),
        ),
        (
            "then.exit_code",
            base.replace("exit_code = 0", "exit_code = 2"),
        ),
        ("then.record", format!("{base}record = \"same\"\n")),
        (
            "then.error.code",
            REFERENCE.replace("code = \"refused\"", "code = \"denied\""),
        ),
        (
            "then.exit_code",
            REFERENCE.replace("code = \"refused\"", "code = \"invalid\""),
        ),
    ];
    for (field, text) in faults {
        let message = parse_case(&text).unwrap_err().to_string();
        println!("{field:16} -> {message}");
        assert!(
            message.starts_with(field),
            "expected the message to start with {field}: {message}"
        );
    }
}
