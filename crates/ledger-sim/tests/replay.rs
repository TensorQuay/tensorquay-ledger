//! Tests of the replay (milestone M1, task 8): a world written as `tql` commands, run through a command-line program,
//! and the record it leaves compared with the answer key. Written before the code.
//!
//! Here the program is `fixtures/fake-tql.sh`, which records its calls and answers as it is told. The real `tql` and
//! the real service are driven by case W1-001, in `ledgerd`'s tests.

use ledger_sim::answer::{Line, Movement};
use ledger_sim::calendar::{Date, Zone};
use ledger_sim::replay::{command_args, decimal, replay, steps};
use ledger_sim::world::{Command, Outcome, World};
use std::path::PathBuf;

fn fake() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-tql.sh")
}

fn day_one() -> World {
    World::generate("shop-tiny", 7, 1).unwrap()
}

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

/// The record the real service would show after day 1, as `tql balance list` prints it.
const DAY_ONE: &str = r#"{"ok":true,"type":"result","schema_version":1,"correlation_id":"b","idempotency_key":null,"replayed":false,"state_token":null,"warnings":[],"result":{"balances":[
 {"account":"BND-ADJUST","sku":"SHOE-38-BLK","quantity":"-5.0000"},
 {"account":"BND-ADJUST","sku":"SHOE-39-BLK","quantity":"-3.0000"},
 {"account":"BND-CUSTOMERS","sku":"SHOE-38-BLK","quantity":"2.0000"},
 {"account":"BND-SUPPLIERS","sku":"SHOE-39-BLK","quantity":"-4.0000"},
 {"account":"CASH","currency":"SGD","amount_minor":12000},
 {"account":"LOC-BUGIS","sku":"SHOE-38-BLK","quantity":"3.0000"},
 {"account":"LOC-BUGIS","sku":"SHOE-39-BLK","quantity":"7.0000"},
 {"account":"SALES","currency":"SGD","amount_minor":-12000},
 {"account":"COGS","currency":"SGD","amount_minor":0}
]}}"#;

struct Run {
    dir: PathBuf,
}

impl Run {
    fn new(name: &str, balances: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("ledger-sim-replay-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("log"), "").unwrap();
        std::fs::write(dir.join("balances"), balances).unwrap();
        Self { dir }
    }

    fn env(&self, extra: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut env = vec![
            (
                "FAKE_LOG".to_string(),
                self.dir.join("log").display().to_string(),
            ),
            (
                "FAKE_BALANCES".to_string(),
                self.dir.join("balances").display().to_string(),
            ),
        ];
        env.extend(
            extra
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string())),
        );
        env
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("log"))
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect()
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

#[test]
fn a_quantity_is_written_as_the_shortest_exact_decimal() {
    for (ten_thousandths, text) in [
        (-20_000, "-2"),
        (15_000, "1.5"),
        (1, "0.0001"),
        (-5, "-0.0005"),
        (0, "0"),
        (123_456, "12.3456"),
        (100_000, "10"),
    ] {
        assert_eq!(decimal(ten_thousandths), text, "{ten_thousandths}");
    }
}

#[test]
fn the_first_command_of_day_one_is_the_example_of_the_design() {
    let world = day_one();
    let steps = steps(&world).unwrap();
    let first = steps
        .iter()
        .find(|step| step.args.contains(&"shop-tiny-7-00001".to_string()))
        .unwrap();
    assert_eq!(
        first.args,
        strings(&[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--effective-at",
            "2026-12-01T10:15:00+08:00",
            "--line",
            "account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-2",
            "--line",
            "account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=2",
            "--key",
            "shop-tiny-7-00001",
        ])
    );
    assert_eq!(first.expect, Outcome::Recorded);
    let money = steps
        .iter()
        .find(|step| step.args.contains(&"shop-tiny-7-00002".to_string()))
        .unwrap();
    assert!(
        money
            .args
            .contains(&"account=CASH,amount_minor=12000,currency=SGD".to_string()),
        "{:?}",
        money.args
    );
    assert!(money.args.contains(&"money".to_string()));
}

#[test]
fn the_setup_comes_first_through_the_same_commands() {
    let world = day_one();
    let steps = steps(&world).unwrap();
    let names: Vec<String> = steps
        .iter()
        .map(|step| format!("{} {}", step.args[0], step.args[1]))
        .collect();
    // M3, task 8: the organisation tree first (the root comes with the business), then the accounts
    let units = world.setup().units.len() - 1;
    assert!(
        names[..units].iter().all(|name| name == "unit add"),
        "the units come first: {names:?}"
    );
    // M5, task 10: the business's own fields next, before the records that carry them
    let fields = world.setup().fields.len();
    assert!(
        names[units..units + fields]
            .iter()
            .all(|name| name == "field add"),
        "the fields come after the tree: {names:?}"
    );
    let units = units + fields;
    let accounts = world.setup().accounts.len();
    assert!(
        names[units..units + accounts]
            .iter()
            .all(|name| name == "account add"),
        "{names:?}"
    );
    assert_eq!(names[units + accounts], "item add");
    let parties = world.setup().parties.len();
    assert!(
        names[units + accounts + 1..units + accounts + 1 + parties]
            .iter()
            .all(|name| name == "party add"),
        "the parties come after the item: {names:?}"
    );
    // M5: the shop's two dated limits after the parties
    let rules = world.setup().rules.len();
    assert!(
        names[units + accounts + 1 + parties..units + accounts + 1 + parties + rules]
            .iter()
            .all(|name| name == "rule set"),
        "{names:?}"
    );
    assert_eq!(
        names.len(),
        units + accounts + 1 + parties + rules + 2 + 2 + 3,
        "the fields, accounts, the item, the parties, the rules, two openings, who may approve and their role, three commands of day 1"
    );
    let alice = steps
        .iter()
        .find(|step| step.args.contains(&"P-ALICE".to_string()))
        .unwrap();
    assert_eq!(
        alice.args,
        strings(&[
            "party",
            "add",
            "--code",
            "P-ALICE",
            "--kind",
            "person",
            "--name",
            "P-ALICE",
            "--roles",
            "customer",
            "--effective-at",
            "2026-01-01T00:00:00+08:00",
            "--key",
            "shop-tiny-7-setup-P-ALICE",
        ])
    );
    let supplier = steps
        .iter()
        .find(|step| step.args.contains(&"P-SUPPLY".to_string()))
        .unwrap();
    assert!(
        supplier
            .args
            .windows(2)
            .any(|pair| pair == ["--kind", "organisation"]),
        "a supplier is an organisation: {:?}",
        supplier.args
    );
    // the first account, after the units (M3, task 8), with the unit that runs it
    let first_account = steps.iter().find(|step| step.args[0] == "account").unwrap();
    assert_eq!(
        first_account.args,
        strings(&[
            "account",
            "add",
            "--code",
            "LOC-BUGIS",
            "--name",
            "LOC-BUGIS",
            "--kind",
            "quantity",
            "--unit",
            "SHOP-BUGIS",
            "--allow-negative",
            "false",
            "--key",
            "shop-tiny-7-setup-LOC-BUGIS",
        ])
    );
    let cash = steps
        .iter()
        .find(|step| step.args.contains(&"CASH".to_string()))
        .unwrap();
    assert!(
        cash.args
            .windows(2)
            .any(|pair| pair == ["--currency", "SGD"]),
        "{:?}",
        cash.args
    );
    assert!(
        cash.args
            .windows(2)
            .any(|pair| pair == ["--allow-negative", "true"]),
        "{:?}",
        cash.args
    );
    assert_eq!(
        steps[units + accounts].args,
        strings(&[
            "item",
            "add",
            "--code",
            "SHOE",
            "--name",
            "SHOE",
            "--kind",
            "good",
            "--variant",
            "sku=SHOE-38-BLK",
            "--variant",
            "sku=SHOE-39-BLK",
            // M5: the item's values of the shop's own fields
            "--season",
            "AW26",
            "--warranty-months",
            "6",
            "--cost-note",
            "landed at 40.00 a pair",
            "--key",
            "shop-tiny-7-setup-SHOE",
        ])
    );
    let opening = &steps[units + accounts + 1 + parties + rules].args;
    assert!(
        opening
            .windows(2)
            .any(|pair| pair == ["--key", "shop-tiny-7-opening-1"]),
        "{opening:?}"
    );
    assert!(
        opening.contains(&"account=BND-ADJUST,sku=SHOE-38-BLK,quantity=-5".to_string()),
        "{opening:?}"
    );
}

#[test]
fn a_line_kept_under_a_party_names_it() {
    let zone = Zone::fixed(8, 0).unwrap();
    let at = zone.at(Date::new(2026, 12, 1).unwrap(), 9, 0, 0).unwrap();
    let movement = Movement::new(vec![
        Line::money("RECEIVABLE", "SGD", 500).for_party("P-ALICE"),
        Line::money("SALES", "SGD", -500),
    ]);
    let args = command_args(&Command::journal(at, "staff", movement), &zone).unwrap();
    assert!(
        args.contains(
            &"account=RECEIVABLE,amount_minor=500,currency=SGD,party=P-ALICE".to_string()
        ),
        "{args:?}"
    );
}

#[test]
fn the_replay_passes_when_every_outcome_and_the_record_agree_with_the_answer_key() {
    let world = day_one();
    let run = Run::new("pass", DAY_ONE);
    let report = replay(&world, &fake(), &run.env(&[]));
    assert!(report.passed(), "{}", report.to_text());
    let calls = run.calls();
    assert_eq!(
        calls.len(),
        steps(&world).unwrap().len() + 1,
        "every step, then the record"
    );
    assert_eq!(calls.last().unwrap(), "balance list");
    let text = report.to_text();
    // since M3, task 8 the units are given too: nothing is left unsaid
    assert!(
        !text.contains("not given"),
        "parties (M2) and units (M3) are given now: {text}"
    );
}

#[test]
fn a_balance_that_differs_fails_the_replay_and_is_named() {
    let world = day_one();
    let run = Run::new(
        "differs",
        &DAY_ONE.replace("\"amount_minor\":12000", "\"amount_minor\":11900"),
    );
    let report = replay(&world, &fake(), &run.env(&[]));
    assert!(!report.passed());
    let text = report.to_text();
    assert!(
        text.contains("CASH") && text.contains("12000") && text.contains("11900"),
        "{text}"
    );
}

#[test]
fn a_balance_the_answer_key_does_not_have_fails_the_replay() {
    let world = day_one();
    let run = Run::new(
        "extra",
        &DAY_ONE.replace("\"amount_minor\":0", "\"amount_minor\":1"),
    );
    let report = replay(&world, &fake(), &run.env(&[]));
    assert!(!report.passed());
    assert!(report.to_text().contains("COGS"), "{}", report.to_text());
}

#[test]
fn sim_006_a_command_the_program_finds_invalid_fails_the_replay() {
    let world = day_one();
    let run = Run::new("invalid", DAY_ONE);
    let report = replay(
        &world,
        &fake(),
        &run.env(&[
            ("FAKE_FAIL_ON", "shop-tiny-7-00003"),
            ("FAKE_FAIL_CODE", "4"),
        ]),
    );
    assert!(!report.passed());
    let text = report.to_text();
    assert!(
        text.contains("SIM-006") && text.contains("shop-tiny-7-00003"),
        "{text}"
    );
}

#[test]
fn a_refusal_where_the_answer_key_records_fails_the_replay() {
    let world = day_one();
    let run = Run::new("refused", DAY_ONE);
    let report = replay(
        &world,
        &fake(),
        &run.env(&[
            ("FAKE_FAIL_ON", "shop-tiny-7-00001"),
            ("FAKE_FAIL_CODE", "2"),
        ]),
    );
    assert!(!report.passed());
    assert!(
        report.to_text().contains("shop-tiny-7-00001"),
        "{}",
        report.to_text()
    );
}

#[test]
fn a_program_that_cannot_be_run_fails_the_replay_plainly() {
    let world = day_one();
    let run = Run::new("missing", DAY_ONE);
    let report = replay(&world, &PathBuf::from("/nonexistent/tql"), &run.env(&[]));
    assert!(!report.passed());
    assert!(
        report.to_text().contains("/nonexistent/tql"),
        "{}",
        report.to_text()
    );
}

#[test]
fn a_planted_refusal_must_come_back_refused_by_its_own_rule() {
    // day 2 plants an oversell (command 00004), which the answer key refuses by account.no-negative
    let world = World::generate("shop-tiny", 7, 2).unwrap();
    let planted = |text: &str| {
        text.lines()
            .filter(|line| line.contains("shop-tiny-7-00004"))
            .count()
    };

    let run = Run::new("right-rule", DAY_ONE);
    let right = run.env(&[
        ("FAKE_FAIL_ON", "shop-tiny-7-00004"),
        ("FAKE_FAIL_CODE", "2"),
        ("FAKE_RULE", "account.no-negative"),
    ]);
    assert_eq!(
        planted(&replay(&world, &fake(), &right).to_text()),
        0,
        "refused by its own rule: no problem with it"
    );

    let run = Run::new("wrong-rule", DAY_ONE);
    let wrong = run.env(&[
        ("FAKE_FAIL_ON", "shop-tiny-7-00004"),
        ("FAKE_FAIL_CODE", "2"),
        ("FAKE_RULE", "entry.balances"),
    ]);
    let text = replay(&world, &fake(), &wrong).to_text();
    assert_eq!(
        planted(&text),
        1,
        "refused by another rule is a problem: {text}"
    );
    assert!(
        text.contains("account.no-negative") && text.contains("entry.balances"),
        "{text}"
    );

    let run = Run::new("not-refused", DAY_ONE);
    let text = replay(&world, &fake(), &run.env(&[])).to_text();
    assert_eq!(
        planted(&text),
        1,
        "recorded where the answer key refuses is a problem: {text}"
    );
}

#[test]
fn a_movement_of_quantities_and_money_together_cannot_be_one_entry() {
    let zone = Zone::fixed(8, 0).unwrap();
    let at = zone.at(Date::new(2026, 12, 1).unwrap(), 9, 0, 0).unwrap();
    let movement = Movement::new(vec![
        Line::quantity("LOC-BUGIS", "SHOE-38-BLK", -10_000),
        Line::quantity("BND-CUSTOMERS", "SHOE-38-BLK", 10_000),
        Line::money("CASH", "SGD", 6000),
        Line::money("SALES", "SGD", -6000),
    ]);
    let problem = command_args(&Command::journal(at, "staff", movement), &zone).unwrap_err();
    assert!(problem.contains("mixes"), "{problem}");
}

#[test]
fn the_setup_builds_the_tree_and_gives_each_location_its_unit() {
    // M3, task 8: the shop's units, each under its parent, before anything that names them; a location carries its unit
    let world = day_one();
    let steps = steps(&world).unwrap();
    let flag = |step: &ledger_sim::replay::Step, name: &str| {
        step.args
            .windows(2)
            .find(|pair| pair[0] == name)
            .map(|pair| pair[1].clone())
    };
    let units: Vec<(String, Option<String>)> = steps
        .iter()
        .filter(|step| step.args[0] == "unit" && step.args[1] == "add")
        .map(|step| (flag(step, "--code").unwrap(), flag(step, "--under")))
        .collect();
    assert_eq!(
        units,
        [
            ("RETAIL".to_string(), Some("ROOT".to_string())),
            ("SHOP-BUGIS".to_string(), Some("RETAIL".to_string())),
            ("WHOLESALE".to_string(), Some("ROOT".to_string())),
        ]
    );
    let unit_of = |code: &str| {
        steps
            .iter()
            .find(|step| step.args[0] == "account" && flag(step, "--code").as_deref() == Some(code))
            .and_then(|step| flag(step, "--unit"))
    };
    assert_eq!(unit_of("LOC-BUGIS").as_deref(), Some("SHOP-BUGIS"));
    assert_eq!(unit_of("LOC-WH").as_deref(), Some("WHOLESALE"));
    assert_eq!(unit_of("CASH"), None, "money belongs to the whole business");
}

// ---------------------------------------------------------------- every day end (M6, task 6)

#[test]
fn steps_carry_their_business_day() {
    let world = World::generate("shop-tiny", 7, 3).unwrap();
    let all = steps(&world).unwrap();
    let setup = all.len() - world.commands().len();
    assert!(
        all[..setup].iter().all(|step| step.day.is_none()),
        "the set-up has no day"
    );
    for (step, command) in all[setup..].iter().zip(world.commands()) {
        assert_eq!(step.day, Some(world.setup().zone.date_of(command.at)));
    }
    let days: Vec<_> = all[setup..].iter().filter_map(|s| s.day).collect();
    assert!(days.windows(2).all(|w| w[0] <= w[1]), "in order");
    assert_eq!(days.first(), Some(&world.day_ends()[0].date));
}

#[test]
fn every_day_end_is_compared_and_the_first_that_differs_is_named() {
    // the program answers every `balance list` with day 1's record: day 1's end agrees, day 2's does not
    let world = World::generate("shop-tiny", 7, 2).unwrap();
    let run = Run::new("day-ends", DAY_ONE);
    let report = replay(&world, &fake(), &run.env(&[]));
    assert!(!report.passed(), "{}", report.to_text());
    let text = report.to_text();
    let second = world.day_ends()[1].date.to_string();
    assert!(
        text.contains(&format!("day {second}")),
        "the day is named: {text}"
    );
    assert!(text.contains("at 2 day ends"), "{text}");
    // the first `balance list` comes after day 1's last command, before day 2's first
    let calls = run.calls();
    let first_look = calls.iter().position(|c| c == "balance list").unwrap();
    let setup = steps(&world).unwrap().len() - world.commands().len();
    let day_one = world
        .commands()
        .iter()
        .filter(|c| world.setup().zone.date_of(c.at) == world.day_ends()[0].date)
        .count();
    assert_eq!(first_look, setup + day_one, "{calls:?}");
}

#[test]
fn a_first_day_that_differs_stops_the_comparisons_there() {
    let world = World::generate("shop-tiny", 7, 2).unwrap();
    let run = Run::new(
        "day-one-differs",
        &DAY_ONE.replace("\"amount_minor\":12000", "\"amount_minor\":11900"),
    );
    let report = replay(&world, &fake(), &run.env(&[]));
    let text = report.to_text();
    let first = world.day_ends()[0].date.to_string();
    assert!(
        text.contains(&format!("day {first}")) && text.contains("11900"),
        "{text}"
    );
    assert_eq!(
        run.calls().iter().filter(|c| *c == "balance list").count(),
        1,
        "no later day compared: {text}"
    );
}

#[test]
fn a_resumed_run_compares_only_the_last_day_end() {
    // a record that holds the world already (every answer a replay): the run is past every day end but the last
    let world = World::generate("shop-tiny", 7, 3).unwrap();
    let run = Run::new("resumed", DAY_ONE);
    let report = replay(&world, &fake(), &run.env(&[("FAKE_REPLAYED", "1")]));
    let text = report.to_text();
    assert!(report.resumed, "{text}");
    assert!(
        text.contains("resumed") && text.contains("at 1 day end"),
        "{text}"
    );
    assert_eq!(
        run.calls().iter().filter(|c| *c == "balance list").count(),
        1,
        "{text}"
    );
}
