//! The office over four weeks and over a year (milestone M6, task 7: W2-010, W2-011). Written before the code, from
//! `docs/design/m6-foundation-exit.md`, "Task 7 in detail". Leave is asked for as a hold two working days before it is
//! taken, and posted on the day (or the request is cancelled the day before); the answer key keeps a hold apart from
//! the posted balances until then. In the year, P-MEI's day of joining is corrected in March and her leave rechecked.

use ledger_sim::answer::{AnswerKey, Line, Movement, ONE};
use ledger_sim::calendar::Date;
use ledger_sim::world::{Command, World};

fn input<'a>(command: &'a Command, name: &str) -> Option<&'a str> {
    command
        .inputs
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

fn leave(party: &str, days: i64) -> Movement {
    Movement::new(vec![
        Line::quantity("LEAVE-ANNUAL", "LEAVE-DAY", -days).for_party(party),
        Line::quantity("BND-ENTITLEMENT", "LEAVE-DAY", days),
    ])
}

#[test]
fn the_answer_key_keeps_a_hold_apart_until_it_is_posted() {
    let mut key = AnswerKey::new();
    key.apply(&Movement::new(vec![
        Line::quantity("BND-ENTITLEMENT", "LEAVE-DAY", -10 * ONE),
        Line::quantity("LEAVE-ANNUAL", "LEAVE-DAY", 10 * ONE).for_party("P-MEI"),
    ]))
    .unwrap();
    key.place_hold("h1", &leave("P-MEI", 2 * ONE)).unwrap();
    assert_eq!(
        key.quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", "P-MEI"),
        10 * ONE,
        "a hold posts nothing"
    );
    assert_eq!(
        key.available_quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", "P-MEI"),
        8 * ONE,
        "it reserves"
    );
    key.post_hold("h1", None).unwrap();
    assert_eq!(
        key.quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", "P-MEI"),
        8 * ONE
    );
    assert_eq!(
        key.available_quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", "P-MEI"),
        8 * ONE
    );
    key.place_hold("h2", &leave("P-MEI", ONE)).unwrap();
    assert_eq!(
        key.available_quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", "P-MEI"),
        7 * ONE
    );
    key.void_hold("h2").unwrap();
    assert_eq!(
        key.available_quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", "P-MEI"),
        8 * ONE,
        "voided, it reserves nothing"
    );
    assert_eq!(
        key.quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", "P-MEI"),
        8 * ONE
    );
}

#[test]
fn leave_is_asked_for_as_a_hold_and_posted_on_the_day() {
    let world = World::generate("office-tiny", 7, 28).unwrap();
    let zone = world.setup().zone;
    let commands = world.commands();
    let holds: Vec<&Command> = commands
        .iter()
        .filter(|c| c.name == "journal.post" && input(c, "pending") == Some("true"))
        .collect();
    assert!(
        holds.len() >= 4,
        "leave is asked for in four weeks: {}",
        holds.len()
    );
    let (mut posted, mut voided) = (0, 0);
    for hold in &holds {
        assert!(
            hold.movement
                .lines()
                .iter()
                .any(|l| l.account() == "LEAVE-ANNUAL" && l.amount() < 0),
            "a hold of leave: {:?}",
            hold.movement
        );
        let asked = zone.date_of(hold.at);
        assert!(asked.weekday() <= 5, "asked for on a working day");
        let resolved: Vec<&Command> = commands
            .iter()
            .filter(|c| input(c, "hold") == Some(hold.key.as_str()))
            .collect();
        assert_eq!(
            resolved.len(),
            1,
            "each hold is posted or voided once: {}",
            hold.key
        );
        let taken = zone.date_of(resolved[0].at);
        assert!(taken > asked, "resolved on a later day");
        match resolved[0].name.as_str() {
            "hold.post" => posted += 1,
            "hold.void" => voided += 1,
            other => panic!("{other}"),
        }
    }
    assert!(
        posted > voided && voided >= 1,
        "most posted, some cancelled: {posted} posted, {voided} voided"
    );
    // leave is no longer taken by a plain journal: only a planted overdraw asks for leave without a hold
    for command in commands
        .iter()
        .filter(|c| c.name == "journal.post" && input(c, "pending").is_none())
    {
        let takes_leave = command
            .movement
            .lines()
            .iter()
            .any(|l| l.account() == "LEAVE-ANNUAL" && l.amount() < 0);
        assert!(
            !takes_leave || command.planted.is_some(),
            "command {}",
            command.seq
        );
    }
}

#[test]
fn the_year_corrects_a_join_date_and_rechecks() {
    let world = World::generate("office-tiny", 7, 365).unwrap();
    let zone = world.setup().zone;
    let commands = world.commands();
    let at = commands
        .iter()
        .position(|c| c.name == "party.update" && input(c, "joined").is_some())
        .expect("a corrected day of joining");
    let correction = &commands[at];
    assert_eq!(input(correction, "code"), Some("P-MEI"));
    assert_eq!(input(correction, "joined"), Some("2024-03-15"));
    assert_eq!(
        zone.date_of(correction.at),
        Date::new(2027, 3, 1).unwrap(),
        "the first working day of March"
    );
    let recheck = &commands[at + 1];
    assert_eq!(recheck.name, "calculation.recheck");
    // a year more of service: one day more before July (G2: 15 to 16) and after (G3: 17 to 18), so one more in all
    let more: i64 = recheck
        .movement
        .lines()
        .iter()
        .filter(|l| l.account() == "LEAVE-ANNUAL" && l.party() == Some("P-MEI"))
        .map(Line::amount)
        .sum();
    assert_eq!(more, ONE);
    assert_eq!(world.day_ends().len(), 365);
}
