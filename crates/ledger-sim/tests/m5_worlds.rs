//! Tests of the worlds as M5 extends them (milestone M5, task 10; design "Task 10 in detail" and section 11): the
//! set-up gains fields, rate tables, calculations and rules; the shop's answer key holds a journal over its limit;
//! the office credits leave with `calculation post`, and a planted promotion is rechecked. Written before the code.
//!
//! The answer key keeps its own notion of each thing (a limit is a number of cents, not the rule's expression; leave
//! is `leave_days` and `prorated`, written here, not the service's calculator), so the two can disagree.

use ledger_sim::answer::{Line, Movement, ONE};
use ledger_sim::calendar::Date;
use ledger_sim::replay::steps;
use ledger_sim::world::{Outcome, World, journal_limit, prorated, setup_of};

fn date(text: &str) -> Date {
    Date::parse(text).unwrap()
}

fn sgd(minor: i64) -> Movement {
    Movement::new(vec![
        Line::money("CASH-BUGIS", "SGD", minor),
        Line::money("BND-CUSTOMERS", "SGD", -minor),
    ])
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|at| args.get(at + 1))
        .map(String::as_str)
}

// ---------------------------------------------------------------- the set-ups (section 11)

#[test]
fn the_shop_sets_up_its_fields_and_its_limits() {
    let setup = setup_of("shop-tiny").unwrap();
    let names: Vec<(&str, &str)> = setup
        .fields
        .iter()
        .map(|f| (f.record_type.as_str(), f.name.as_str()))
        .collect();
    for wanted in [
        ("item", "season"),
        ("item", "cost_note"),
        ("item", "warranty_months"),
        ("party", "bank_account"),
    ] {
        assert!(names.contains(&wanted), "{wanted:?} in {names:?}");
    }
    let season = setup.fields.iter().find(|f| f.name == "season").unwrap();
    assert_eq!(season.choices, ["SS26", "AW26"]);
    assert_eq!(season.default.as_deref(), Some("SS26"));
    let limits: Vec<(&str, i64)> = setup
        .rules
        .iter()
        .map(|r| (r.code.as_str(), r.limit_minor))
        .collect();
    assert_eq!(
        limits,
        [("journal.limit.nov", 50_000), ("journal.limit.dec", 30_000)]
    );
    assert_eq!(setup.rules[0].valid_to, Some(date("2026-11-30")));
    assert_eq!(setup.rules[1].valid_from, Some(date("2026-12-01")));
}

#[test]
fn the_office_sets_up_grade_joined_the_leave_table_and_three_calculations() {
    let setup = setup_of("office-tiny").unwrap();
    let grade = setup.fields.iter().find(|f| f.name == "grade").unwrap();
    assert_eq!(grade.time_kind.as_deref(), Some("effective"));
    let joined = setup.fields.iter().find(|f| f.name == "joined").unwrap();
    assert_eq!(joined.time_kind.as_deref(), Some("fact"));
    let table = setup
        .tables
        .iter()
        .find(|t| t.code == "leave_days")
        .unwrap();
    assert_eq!(table.rows.len(), 2);
    let codes: Vec<(&str, &str)> = setup
        .calculations
        .iter()
        .map(|c| (c.code.as_str(), c.policy.as_str()))
        .collect();
    assert_eq!(
        codes,
        [
            ("leave_entitlement", "adjust"),
            ("sample_keep", "keep"),
            ("sample_flag", "flag")
        ]
    );
}

#[test]
fn the_set_up_writes_fields_before_the_records_that_carry_them() {
    let world = World::generate("office-tiny", 7, 3).unwrap();
    let all = steps(&world).unwrap();
    let first = |words: [&str; 2]| {
        all.iter()
            .position(|step| step.args[0] == words[0] && step.args[1] == words[1])
            .unwrap_or_else(|| panic!("no {words:?}"))
    };
    assert!(first(["field", "add"]) < first(["party", "add"]));
    assert!(first(["party", "add"]) < first(["ratetable", "define"]));
    assert!(first(["ratetable", "define"]) < first(["raterow", "set"]));
    assert!(first(["raterow", "set"]) < first(["calculation", "define"]));
    let mei = all
        .iter()
        .find(|step| {
            step.args[..2] == ["party", "add"] && flag(&step.args, "--code") == Some("P-MEI")
        })
        .unwrap();
    assert_eq!(flag(&mei.args, "--grade"), Some("G2"));
    assert_eq!(flag(&mei.args, "--joined"), Some("2025-03-15"));
    // in force from 1 January of the world's first year, so that no part of the year lacks a version
    assert_eq!(
        flag(&mei.args, "--effective-at"),
        Some("2027-01-01T00:00:00+08:00")
    );
    let shop = steps(&World::generate("shop-tiny", 7, 1).unwrap()).unwrap();
    let rules: Vec<&str> = shop
        .iter()
        .filter(|step| step.args[..2] == ["rule", "set"])
        .filter_map(|step| flag(&step.args, "--code"))
        .collect();
    assert_eq!(rules, ["journal.limit.nov", "journal.limit.dec"]);
}

// ---------------------------------------------------------------- the shop's limits

#[test]
fn a_journal_is_held_only_above_the_limit_in_force_on_its_day() {
    let rules = setup_of("shop-tiny").unwrap().rules;
    let december = date("2026-12-05");
    assert_eq!(
        journal_limit(&rules, december, &sgd(30_000)),
        None,
        "at the limit"
    );
    assert_eq!(
        journal_limit(&rules, december, &sgd(30_001)).as_deref(),
        Some("journal.limit.dec")
    );
    let november = date("2026-11-30");
    assert_eq!(journal_limit(&rules, november, &sgd(40_000)), None);
    assert_eq!(
        journal_limit(&rules, november, &sgd(50_001)).as_deref(),
        Some("journal.limit.nov")
    );
}

#[test]
fn the_shop_month_holds_what_passes_the_limit_and_records_the_rest() {
    let world = World::generate("shop-tiny", 7, 28).unwrap();
    let rules = &world.setup().rules;
    let mut held = 0;
    for command in world.commands() {
        let day = world.setup().zone.date_of(command.at);
        let over = journal_limit(rules, day, &command.movement);
        match &command.expect {
            Outcome::Held { rule } => {
                held += 1;
                assert_eq!(
                    over.as_deref(),
                    Some(rule.as_str()),
                    "command {}",
                    command.seq
                );
            }
            Outcome::Recorded => {
                assert_eq!(over, None, "command {} is over the limit", command.seq)
            }
            Outcome::Refused { .. } => {}
        }
    }
    println!("held: {held}");
}

// ---------------------------------------------------------------- the office's leave

#[test]
fn day_one_credits_leave_with_calculation_post_as_the_answer_key_works_it_out() {
    let world = World::generate("office-tiny", 7, 1).unwrap();
    let posts: Vec<_> = world
        .commands()
        .iter()
        .filter(|c| c.name == "calculation.post")
        .collect();
    assert_eq!(posts.len(), 2);
    for (post, party, days) in [(posts[0], "P-MEI", "15.0"), (posts[1], "P-RAJ", "18.0")] {
        let input = |name: &str| {
            post.inputs
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(input("calculation"), Some("leave_entitlement"));
        assert_eq!(input("for"), Some(party));
        assert_eq!(post.value.as_deref(), Some(days), "{party}");
        let credited: i64 = post
            .movement
            .lines()
            .iter()
            .filter(|l| l.account() == "LEAVE-ANNUAL" && l.party() == Some(party))
            .map(Line::amount)
            .sum();
        assert_eq!(
            credited * 10,
            days.replace('.', "").parse::<i64>().unwrap() * ONE
        );
    }
}

#[test]
fn prorated_weighs_each_part_by_its_days_and_rounds_half_to_even() {
    // 15 days for 181 days and 17 for 184, over 365: 16.008 -> 16.0
    assert_eq!(prorated(&[(181, 15 * ONE), (184, 17 * ONE)], 365), 16 * ONE);
    // one part, the whole year: itself
    assert_eq!(prorated(&[(365, 15 * ONE)], 365), 15 * ONE);
    // exactly half a tenth: 0.05 -> 0.0, 0.15 -> 0.2
    assert_eq!(prorated(&[(1, ONE / 20)], 1), 0);
    assert_eq!(prorated(&[(1, 3 * ONE / 20)], 1), 2 * ONE / 10);
}

#[test]
fn the_office_plants_a_promotion_and_rechecks_it() {
    let world = World::generate("office-tiny", 7, 10).unwrap();
    let commands = world.commands();
    let at = commands
        .iter()
        .position(|c| c.name == "party.update")
        .expect("a planted promotion");
    let promotion = &commands[at];
    let input = |command: &ledger_sim::world::Command, name: &str| {
        command
            .inputs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(input(promotion, "code").as_deref(), Some("P-MEI"));
    assert_eq!(input(promotion, "grade").as_deref(), Some("G3"));
    assert_eq!(
        input(promotion, "effective_at").as_deref(),
        Some("2027-07-01T00:00:00+08:00")
    );
    assert!(
        promotion.movement.lines().is_empty(),
        "a change of a record moves nothing"
    );
    let recheck = &commands[at + 1];
    assert_eq!(recheck.name, "calculation.recheck");
    // 15 x 181 + 17 x 184 over 365 = 16.0: one more day
    let more: i64 = recheck
        .movement
        .lines()
        .iter()
        .filter(|l| l.account() == "LEAVE-ANNUAL" && l.party() == Some("P-MEI"))
        .map(Line::amount)
        .sum();
    assert_eq!(more, ONE);
}
