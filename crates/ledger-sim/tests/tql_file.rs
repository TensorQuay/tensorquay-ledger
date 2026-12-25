//! Tests of the file of a world (milestone M4, task 9: `ledger-sim tql-file`, for SIM-006 and `tql apply -f`).
//! Written before the code, from `docs/design/m4-gate-tql.md`, section 9 ("Task 9 in detail").
//!
//! As these tests use them:
//!   replay::shell_word(word): the word as a shell reads it back: plain when it is only letters, digits and
//!     `-_.,:=/+@%`, else in single quotes, with each `'` written `'\''`.
//!   replay::tql_file(world): a heading comment naming the profile, the seed and the days; then every step of the
//!     replay (the setup, then each command), one a line, its words quoted by `shell_word`; a step the answer key
//!     refuses is preceded by the comment `# expect: refused by <rule>`.
//!   replay::steps_file(heading, steps): the heading, then those steps as tql_file writes them (no world needed, so
//!     words that no profile holds yet can be tried).
//!   `ledger-sim tql-file --profile <name> [--seed <n>] [--days <n>]` prints that text.

use ledger_sim::replay::{Step, shell_word, steps, steps_file, tql_file};
use ledger_sim::world::{Outcome, World};
use std::process::Command;

/// The words a real shell reads from a line, nothing expanded that was quoted.
fn shell_split(line: &str) -> Vec<String> {
    let out = Command::new("bash")
        .args(["-c", "eval \"set -- $1\"; printf '%s\\0' \"$@\"", "split"])
        .arg(line)
        .env_clear()
        .output()
        .unwrap();
    assert!(out.status.success(), "bash could not read {line:?}");
    String::from_utf8(out.stdout)
        .unwrap()
        .split('\0')
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

#[test]
fn a_word_is_quoted_so_that_a_shell_reads_it_back() {
    for word in [
        "journal",
        "account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-2",
        "2026-12-01T10:15:00+08:00",
        "Bugis Shoes",
        "it's",
        "$HOME",
        "#not-a-comment",
        "a\"b\\c",
        "~/*",
        "",
    ] {
        let quoted = shell_word(word);
        let back = shell_split(&format!("x {quoted}"));
        assert_eq!(
            back.get(1).map(String::as_str).unwrap_or(""),
            word,
            "{quoted}"
        );
        if word.is_empty() {
            assert_eq!(quoted, "''");
        }
    }
    assert_eq!(shell_word("journal"), "journal", "a plain word stays plain");
    assert_eq!(shell_word("it's"), r"'it'\''s'");
}

#[test]
fn the_file_of_a_world_is_its_steps_one_a_line_with_what_the_answer_key_expects() {
    let world = World::generate("shop-tiny", 7, 3).unwrap();
    let text = tql_file(&world).unwrap();
    let first = text.lines().next().unwrap();
    assert!(
        first.starts_with('#')
            && first.contains("shop-tiny")
            && first.contains("seed 7")
            && first.contains("3 days"),
        "{first}"
    );
    let steps = steps(&world).unwrap();
    let mut expect: Option<String> = None;
    let mut read = Vec::new();
    for line in text.lines().skip(1) {
        if let Some(rule) = line.strip_prefix("# expect: refused by ") {
            expect = Some(rule.to_string());
            continue;
        }
        // M5: a journal over the limit of its day is held
        if let Some(rule) = line.strip_prefix("# expect: held by ") {
            expect = Some(format!("held {rule}"));
            continue;
        }
        assert!(!line.starts_with('#') && !line.trim().is_empty(), "{line}");
        read.push((shell_split(line), expect.take()));
    }
    assert_eq!(read.len(), steps.len(), "one line a step");
    let mut refused = 0;
    for ((words, expected), step) in read.iter().zip(&steps) {
        assert_eq!(words, &step.args);
        match &step.expect {
            Outcome::Recorded => assert_eq!(expected, &None, "{words:?}"),
            Outcome::Refused { rule } => {
                refused += 1;
                assert_eq!(expected.as_deref(), Some(rule.as_str()), "{words:?}");
            }
            Outcome::Held { rule } => {
                assert_eq!(
                    expected.as_deref(),
                    Some(format!("held {rule}").as_str()),
                    "{words:?}"
                );
            }
        }
    }
    assert!(refused > 0, "three days of the shop hold a refusal");
}

#[test]
fn the_program_prints_the_file_of_a_world() {
    let out = Command::new(env!("CARGO_BIN_EXE_ledger-sim"))
        .args([
            "tql-file",
            "--profile",
            "shop-tiny",
            "--seed",
            "7",
            "--days",
            "2",
        ])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let world = World::generate("shop-tiny", 7, 2).unwrap();
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        tql_file(&world).unwrap()
    );
}

#[test]
fn steps_whose_words_need_quoting_are_written_so_that_a_shell_reads_them_back() {
    // no profile holds such a word yet: a party named with a space and an apostrophe, a reason with a `$`
    let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let made = vec![
        Step {
            args: words(&[
                "party",
                "add",
                "--code",
                "P1",
                "--name",
                "Ah Seng's Trading",
                "--key",
                "k-1",
            ]),
            expect: Outcome::Recorded,
            value: None,
            day: None,
            actor: None,
            makes_key_of: None,
        },
        Step {
            args: words(&[
                "account",
                "add",
                "--code",
                "X1",
                "--name",
                "Cash $ box #2",
                "--kind",
                "money",
            ]),
            expect: Outcome::refused("accounts.unique"),
            value: None,
            day: None,
            actor: None,
            makes_key_of: None,
        },
    ];
    let text = steps_file("# made by hand", &made);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4, "{text}");
    assert_eq!(lines[0], "# made by hand");
    assert_eq!(shell_split(lines[1]), made[0].args);
    assert_eq!(lines[2], "# expect: refused by accounts.unique");
    assert_eq!(shell_split(lines[3]), made[1].args);
}
