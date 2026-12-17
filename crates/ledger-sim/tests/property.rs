//! Tests of the random driver (milestone M2, task 9, case KER-017), written before the code. The driver plans thousands
//! of commands, valid and invalid, over the shop's setup; the answer key predicts each outcome; each command is written
//! as `tql` arguments. Here the plan alone is tested; the run against the real service is in `ledgerd`'s tests.
//!
//! As these tests use it:
//!   property::plan(seed, n)  -> Plan { setup: Vec<Step>, steps: Vec<Planned> }
//!   Planned { args, expect, posted, pending }   the outcome the answer key predicts, and the record it expects after
//!                                                (its digest of posted balances, and of what holds reserve)

use ledger_sim::property::{Expect, plan};
use std::collections::BTreeMap;

#[test]
fn the_same_seed_gives_the_same_plan() {
    let a = plan(7, 300).unwrap();
    let b = plan(7, 300).unwrap();
    let c = plan(8, 300).unwrap();
    let args =
        |p: &ledger_sim::property::Plan| p.steps.iter().map(|s| s.args.clone()).collect::<Vec<_>>();
    assert_eq!(args(&a), args(&b));
    assert_ne!(args(&a), args(&c));
    assert_eq!(a.steps.len(), 300);
}

#[test]
fn the_plan_mixes_every_kind_of_command_and_every_outcome() {
    let p = plan(7, 2000).unwrap();
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut outcomes: BTreeMap<String, usize> = BTreeMap::new();
    for step in &p.steps {
        *kinds
            .entry(format!("{} {}", step.args[0], step.args[1]))
            .or_insert(0) += 1;
        let outcome = match &step.expect {
            Expect::Recorded => "recorded".to_string(),
            Expect::Refused(rule) => rule.to_string(),
            Expect::Invalid => "invalid".to_string(),
        };
        *outcomes.entry(outcome).or_insert(0) += 1;
    }
    for kind in ["journal post", "hold post", "hold void", "event reverse"] {
        assert!(
            kinds.get(kind).is_some_and(|n| *n >= 50),
            "{kind}: {kinds:?}"
        );
    }
    for outcome in [
        "recorded",
        "account.no-negative",
        "entry.balances",
        "hold.exceeded",
        "hold.resolved-once",
        "event.reversed-once",
        "invalid",
    ] {
        assert!(
            outcomes.get(outcome).is_some_and(|n| *n >= 5),
            "{outcome}: {outcomes:?}"
        );
    }
    let holds = p
        .steps
        .iter()
        .filter(|s| s.args.contains(&"--pending".to_string()))
        .count();
    assert!(holds >= 50, "holds placed: {holds}");
}

#[test]
fn each_command_is_written_as_tql_arguments() {
    let p = plan(7, 2000).unwrap();
    for step in &p.steps {
        let key = step
            .args
            .windows(2)
            .find(|pair| pair[0] == "--key")
            .map(|pair| pair[1].clone());
        assert!(
            key.is_some_and(|k| !k.is_empty()),
            "every command has its key: {:?}",
            step.args
        );
        match (step.args[0].as_str(), step.args[1].as_str()) {
            ("journal", "post") => {
                assert!(step.args.contains(&"--line".to_string()), "{:?}", step.args)
            }
            ("hold", "post") | ("hold", "void") => {
                assert!(
                    step.args.windows(2).any(|pair| pair[0] == "--hold"),
                    "{:?}",
                    step.args
                )
            }
            ("event", "reverse") => assert!(
                step.args.windows(2).any(|pair| pair[0] == "--event"),
                "{:?}",
                step.args
            ),
            other => panic!("a command the driver should not write: {other:?}"),
        }
    }
    // the setup is the shop's: its accounts, its item, its parties and its openings, before any command
    let setup: Vec<String> = p
        .setup
        .iter()
        .map(|s| format!("{} {}", s.args[0], s.args[1]))
        .collect();
    assert!(
        setup.iter().any(|s| s == "account add") && setup.iter().any(|s| s == "item add"),
        "{setup:?}"
    );
}

#[test]
fn the_expected_record_moves_only_when_a_command_is_recorded() {
    let p = plan(7, 500).unwrap();
    let mut before = (p.opening_posted.clone(), String::new());
    for step in &p.steps {
        let after = (step.posted.clone(), step.pending.clone());
        if step.expect != Expect::Recorded {
            assert_eq!(
                after, before,
                "a refused or invalid command changes nothing: {:?}",
                step.args
            );
        }
        before = after;
    }
    assert!(
        p.steps.iter().any(|s| !s.pending.is_empty()),
        "some holds are pending at some point"
    );
}
