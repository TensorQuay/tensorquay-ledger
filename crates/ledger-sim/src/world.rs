//! Worlds: a small business as the simulator sees it.
//!
//! A world is a set-up (units, accounts, items, people), a list of commands in time order, the outcome each
//! command must have, and the answer key at the end of every business day. It is generated from a seed: the
//! same seed always gives the same world.
//!
//! Some commands are planted cases: they are there because they must be refused, or because they sit exactly on
//! an edge and must be recorded. Every planted case is listed, with its position and its right outcome.
//!
//! A world checks itself. A command that must be recorded and that the answer key refuses, or a planted refusal
//! that the answer key would accept, is a fault of the world, and no world is produced.
//!
//! For now a world holds journals only (movements of quantity and of money) and two profiles: a tiny shop and
//! a tiny office with no goods at all. The set-up grows with the milestones that use it.

use crate::answer::{AnswerKey, Line, Movement, ONE, Reason};
use crate::calendar::{Date, Instant, Zone, full_years};
use crate::rng::Rng;
use std::collections::BTreeMap;
use std::fmt;

// M8, task 1: phase 1's tiny shop, on the shop commands
mod shop_small;
// M8, task 10a: two shops and a warehouse
mod shop_branches;
// M8, task 10a: years of a busy one, a day at a time
pub mod shop_busy;

/// The kernel's rule that an entry balances for each item and each currency.
pub const RULE_BALANCES: &str = "entry.balances";
/// The kernel's rule that an account which may not go below zero never does.
pub const RULE_NO_NEGATIVE: &str = "account.no-negative";

/// The inputs that name an earlier command of the world by its place in the script (`@<index>`), which becomes its key
/// when the world is built: a hold (M6, task 7), the sale of a refund or an exchange, a count (M8, task 1).
const REFERENCES: [&str; 3] = ["hold", "of", "count"];

/// The profiles that exist.
pub const PROFILES: [&str; 4] = ["shop-tiny", "office-tiny", "shop-small", "shop-branches"];

/// An organisation unit, and the unit it is under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub code: String,
    pub parent: Option<String>,
}

/// What kind of account it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountKind {
    /// It holds counts of items: pairs on a shelf, days of leave, hours.
    Quantity,
    /// It holds money in one currency.
    Money,
    /// The edge of the business: where things come from and go to.
    Boundary,
}

/// An account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub code: String,
    pub kind: AccountKind,
    /// The unit that runs it, for a place where things are kept.
    pub unit: Option<String>,
    pub currency: Option<String>,
    pub allow_negative: bool,
}

impl Account {
    /// A location: a quantity account that is a place, run by a unit.
    pub fn is_location(&self) -> bool {
        self.kind == AccountKind::Quantity && self.unit.is_some()
    }
}

/// Something counted: a good, a day, an hour. The kind is data, not a list fixed here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub code: String,
    pub kind: String,
    /// The variants that are counted. An item with none is counted as itself.
    pub variants: Vec<String>,
    /// Its values of the business's own fields (M5).
    pub values: Vec<(String, String)>,
}

/// A person or a business the world deals with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Party {
    pub code: String,
    pub role: String,
    pub facts: BTreeMap<String, String>,
}

impl Party {
    /// A fact kept about the party, such as a grade or the day of joining.
    pub fn fact(&self, name: &str) -> Option<&str> {
        self.facts.get(name).map(String::as_str)
    }
}

/// A field of the business's own (M5): on items or parties, with the kind of value it takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub record_type: String,
    pub name: String,
    pub data_type: String,
    pub choices: Vec<String>,
    pub default: Option<String>,
    pub class: Option<String>,
    /// For a calculation: `effective` (a value from a date) or `fact` (true of every day).
    pub time_kind: Option<String>,
}

/// A row of a rate table, from a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateRow {
    pub keys: Vec<(String, String)>,
    pub values: Vec<(String, String)>,
    pub valid_from: Date,
}

/// A rate table: its keys and its values, each a name and a type, and its rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateTable {
    pub code: String,
    pub name: String,
    pub keys: Vec<(String, String)>,
    pub values: Vec<(String, String)>,
    pub rows: Vec<RateRow>,
}

/// A calculation, as the service is told it. The answer key never reads its formula: it works the value out itself
/// (`leave_days`, `prorated`), so the two can disagree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calculation {
    pub code: String,
    pub formula: String,
    pub fields: Vec<String>,
    pub tables: Vec<String>,
    pub policy: String,
    pub scale: u8,
    pub valid_from: Date,
}

/// A rule, as the service is told it, beside the answer key's own reading of it: a journal whose money in `currency`
/// (its lines of zero or more, as the gate counts them) passes `limit_minor` on a day between the dates is held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub code: String,
    pub applies_to: String,
    pub effect: String,
    pub condition: String,
    pub currency: String,
    pub limit_minor: i64,
    pub valid_from: Option<Date>,
    pub valid_to: Option<Date>,
}

/// The rule that holds a journal on a day, by the answer key's own reading of the limits: none at the limit, the
/// first rule in force whose limit the journal's money passes.
pub fn journal_limit(rules: &[Rule], date: Date, movement: &Movement) -> Option<String> {
    rules
        .iter()
        .filter(|rule| rule.valid_from.is_none_or(|from| from <= date))
        .filter(|rule| rule.valid_to.is_none_or(|to| date <= to))
        .find(|rule| {
            let amount: i64 = movement
                .lines()
                .iter()
                .filter(|line| {
                    line.currency() == Some(rule.currency.as_str()) && line.amount() >= 0
                })
                .map(Line::amount)
                .sum();
            amount > rule.limit_minor
        })
        .map(|rule| rule.code.clone())
}

/// A year's value in parts (days, value in ten-thousandths), weighted by days over the period's days, rounded half
/// to even to a tenth (1,000 ten-thousandths): the answer key's own pro rata, sharing no code with the calculator.
pub fn prorated(parts: &[(i64, i64)], period_days: i64) -> i64 {
    let sum: i128 = parts
        .iter()
        .map(|(days, value)| i128::from(*days) * i128::from(*value))
        .sum();
    // in thousandths of ten-thousandths: tenths of a day, exactly as a fraction sum / (period_days * 1000)
    let denominator = i128::from(period_days) * 1_000;
    let (quotient, remainder) = (sum.div_euclid(denominator), sum.rem_euclid(denominator));
    let tenths = match (2 * remainder).cmp(&denominator) {
        std::cmp::Ordering::Less => quotient,
        std::cmp::Ordering::Greater => quotient + 1,
        std::cmp::Ordering::Equal => quotient + (quotient & 1),
    };
    i64::try_from(tenths * 1_000).unwrap_or(i64::MAX)
}

/// What a world starts from.
#[derive(Debug, Clone)]
pub struct Setup {
    pub profile: String,
    /// The business's own time. A day ends at midnight by this clock.
    pub zone: Zone,
    pub first_day: Date,
    pub units: Vec<Unit>,
    pub accounts: Vec<Account>,
    pub items: Vec<Item>,
    pub parties: Vec<Party>,
    /// What is there before the first day.
    pub opening: Vec<Movement>,
    /// M5: the business's own fields, its rate tables, its calculations and its rules.
    pub fields: Vec<Field>,
    pub tables: Vec<RateTable>,
    pub calculations: Vec<Calculation>,
    pub rules: Vec<Rule>,
}

/// What must happen to a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// It is recorded.
    Recorded,
    /// It is refused, by this rule, and nothing changes.
    Refused { rule: String },
    /// It is held for approval by this rule (M5): not refused, not recorded, and nothing changes.
    Held { rule: String },
}

impl Outcome {
    /// Refused by this rule.
    pub fn refused(rule: &str) -> Self {
        Outcome::Refused {
            rule: rule.to_string(),
        }
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Outcome::Recorded => write!(f, "recorded"),
            Outcome::Refused { rule } => write!(f, "refused: {rule}"),
            Outcome::Held { rule } => write!(f, "held: {rule}"),
        }
    }
}

/// One command of a world.
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    /// Its position in the world, from 1. Set when the world is built.
    pub seq: usize,
    pub at: Instant,
    pub actor: String,
    /// The name of the command, as the service knows it.
    pub name: String,
    /// The key that makes a repeat of the command harmless. Set when the world is built.
    pub key: String,
    pub movement: Movement,
    pub expect: Outcome,
    /// The kind of planted case, if it is one.
    pub planted: Option<String>,
    /// For a command that is not a journal (M5): its inputs, by name, as `tql` takes them. A journal has none.
    pub inputs: Vec<(String, String)>,
    /// For `calculation.post`: the value the answer key works out, which the service's reply must give.
    pub value: Option<String>,
    /// The day its movement takes effect, when that is not the day of the command (M7, task 5d): a recheck's
    /// adjustment is of the day the value it corrects was computed as of.
    pub effective: Option<Date>,
}

impl Command {
    /// A journal: a movement posted by an actor at a moment. It is expected to be recorded.
    pub fn journal(at: Instant, actor: &str, movement: Movement) -> Self {
        Self {
            seq: 0,
            at,
            actor: actor.to_string(),
            name: String::from("journal.post"),
            key: String::new(),
            movement,
            expect: Outcome::Recorded,
            planted: None,
            inputs: Vec::new(),
            value: None,
            effective: None,
        }
    }

    /// A command that is not a journal (M5): its name, its inputs, and the movement the answer key makes of it (none
    /// for a change of a record).
    pub fn call(
        at: Instant,
        actor: &str,
        name: &str,
        inputs: &[(&str, &str)],
        movement: Movement,
    ) -> Self {
        Self {
            name: name.to_string(),
            inputs: inputs
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect(),
            ..Self::journal(at, actor, movement)
        }
    }

    /// The same command, with its movement taking effect on another day than its own (M7, task 5d).
    pub fn taking_effect_on(mut self, day: Date) -> Self {
        self.effective = Some(day);
        self
    }

    /// The same command, with the value its reply must give (M5: `calculation.post`).
    pub fn valued(mut self, value: &str) -> Self {
        self.value = Some(value.to_string());
        self
    }

    /// The same command, with another outcome expected.
    pub fn expecting(mut self, outcome: Outcome) -> Self {
        self.expect = outcome;
        self
    }

    /// The same command as a planted case of this kind, with its right outcome.
    pub fn planted(mut self, kind: &str, outcome: Outcome) -> Self {
        self.planted = Some(kind.to_string());
        self.expect = outcome;
        self
    }
}

/// A planted case, as the manifest lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planted {
    pub id: String,
    pub kind: String,
    /// The position of its command in the world.
    pub seq: usize,
    pub date: Date,
    pub outcome: Outcome,
}

/// The answer key at the end of a business day.
#[derive(Debug, Clone)]
pub struct DayEnd {
    pub date: Date,
    pub key: AnswerKey,
}

/// A world: see the head of this file.
#[derive(Debug, Clone)]
pub struct World {
    setup: Setup,
    seed: u64,
    days: u32,
    commands: Vec<Command>,
    planted: Vec<Planted>,
    day_ends: Vec<DayEnd>,
}

fn rule_of(reason: Reason) -> Option<&'static str> {
    match reason {
        Reason::Unbalanced => Some(RULE_BALANCES),
        Reason::BelowZero => Some(RULE_NO_NEGATIVE),
        Reason::HoldExceeded => Some("hold.exceeded"),
        Reason::HoldResolved => Some("hold.resolved-once"),
        Reason::ReversedOnce => Some("event.reversed-once"),
        // a name used twice is a conflict, an unknown hold or a part post of uneven lines invalid input: not rules
        Reason::Empty
        | Reason::TooLarge
        | Reason::NameUsed
        | Reason::NoSuchHold
        | Reason::NotUniform
        | Reason::NotReversible => None,
    }
}

/// Whether an actor works at every place a command moves something at: the answer key's own reading of who may do what where
/// (M8, task 10a). Goods on their way belong to no shop: whoever takes them in need not see where they come from. A world that
/// lists no people lets everybody work everywhere.
fn theirs(setup: &Setup, command: &Command) -> bool {
    if setup.profile != shop_branches::PROFILE {
        return true;
    }
    let Some(units) = shop_branches::units_of(&command.actor) else {
        return true;
    };
    command.movement.lines().iter().all(|line| {
        line.account() == shop_branches::TRANSIT
            || setup
                .accounts
                .iter()
                .find(|account| account.code == line.account())
                .and_then(|account| account.unit.as_deref())
                .is_none_or(|unit| units.contains(&unit))
    })
}

/// The answer key before the first day: the accounts that may not go below zero, and the opening movements.
fn opening_key(setup: &Setup) -> Result<AnswerKey, String> {
    let mut key = AnswerKey::new();
    for account in setup.accounts.iter().filter(|a| !a.allow_negative) {
        key.forbid_negative(&account.code);
    }
    for movement in &setup.opening {
        key.try_apply(movement).map_err(|refusal| {
            format!(
                "the opening of {} is refused by the answer key: {}",
                setup.profile, refusal.message
            )
        })?;
    }
    Ok(key)
}

impl World {
    /// The world of a profile for a seed, over this many days from the profile's first day.
    pub fn generate(profile: &str, seed: u64, days: u32) -> Result<Self, String> {
        let setup = setup_of(profile)?;
        if days == 0 {
            return Err(String::from("a world has at least one day"));
        }
        let commands = match profile {
            "shop-tiny" => shop_script(&setup, seed, days)?,
            shop_small::PROFILE => shop_small::script(&setup, seed, days)?,
            shop_branches::PROFILE => shop_branches::script(&setup, seed, days)?,
            _ => office_script(&setup, seed, days)?,
        };
        Self::from_script(setup, seed, days, commands)
    }

    /// A world from a set-up and a script written by hand or by a generator.
    ///
    /// The script is checked against the answer key as it is replayed, and the world is refused if they
    /// disagree: see the head of this file. Positions and keys are given to the commands here.
    pub fn from_script(
        setup: Setup,
        seed: u64,
        days: u32,
        script: Vec<Command>,
    ) -> Result<Self, String> {
        if days == 0 {
            return Err(String::from("a world has at least one day"));
        }
        let mut key = opening_key(&setup)?;
        let first_day = setup.first_day;
        let last_day = first_day.plus(i64::from(days) - 1);
        let mut commands = Vec::with_capacity(script.len());
        let mut planted = Vec::new();
        let mut day_ends = Vec::new();
        let mut today = first_day;
        let mut previous: Option<Instant> = None;
        // the keys a script made from another world's commands carries, and what they are called here (M6, task 7)
        let mut renamed: BTreeMap<String, String> = BTreeMap::new();

        for (index, mut command) in script.into_iter().enumerate() {
            let seq = index + 1;
            if previous.is_some_and(|before| command.at < before) {
                return Err(format!(
                    "command {seq} is earlier than the one before it: a script is in time order"
                ));
            }
            previous = Some(command.at);
            let date = setup.zone.date_of(command.at);
            if date < first_day || date > last_day {
                return Err(format!(
                    "command {seq} falls on {date}, outside the days of the world ({first_day} to {last_day})"
                ));
            }
            while today < date {
                day_ends.push(DayEnd {
                    date: today,
                    key: key.clone(),
                });
                today = today.plus(1);
            }
            // its movement takes effect on its own day, unless it says another (M7, task 5d)
            key.on_day(&command.effective.unwrap_or(date).to_string());
            command.seq = seq;
            let earlier = std::mem::take(&mut command.key);
            command.key = format!("{}-{seed}-{seq:05}", setup.profile);
            if !earlier.is_empty() {
                renamed.insert(earlier, command.key.clone());
            }
            // M6, task 7: holds. A pending journal places one under its key; `hold.post` and `hold.void` name it by
            // its place in the script (`@<index>`), which becomes its key here. A script made from another world's
            // commands names it by that world's key, which is renamed with it.
            // M8, task 1: a refund or an exchange names its sale (`of`), and a count's lines and post name the count
            // (`count`), in the same way.
            for (input, named) in command
                .inputs
                .iter_mut()
                .filter(|(name, _)| REFERENCES.contains(&name.as_str()))
            {
                if let Some(index) = named.strip_prefix('@') {
                    let index: usize = index.parse().map_err(|_| {
                        format!("command {seq} names a {input} that is not a place: {named}")
                    })?;
                    let earlier: &Command = commands.get(index).ok_or_else(|| {
                        format!("command {seq} names a {input} at {index}, which is not before it")
                    })?;
                    *named = earlier.key.clone();
                } else if let Some(now) = renamed.get(named.as_str()) {
                    *named = now.clone();
                }
            }
            let pending = command
                .inputs
                .iter()
                .any(|(name, value)| name == "pending" && value == "true");
            if command.expect == Outcome::Recorded {
                let hold_of = |c: &Command| {
                    c.inputs
                        .iter()
                        .find(|(name, _)| name == "hold")
                        .map(|(_, v)| v.clone())
                        .unwrap_or_default()
                };
                let held = match command.name.as_str() {
                    "journal.post" if pending => {
                        Some(key.place_hold(&command.key, &command.movement))
                    }
                    "hold.post" => Some(key.post_hold(&hold_of(&command), None)),
                    "hold.void" => Some(key.void_hold(&hold_of(&command))),
                    _ => None,
                };
                if let Some(done) = held {
                    done.map_err(|refusal| {
                        format!(
                            "command {seq} ({}) must be recorded, but the answer key refuses it: {}",
                            command.name, refusal.message
                        )
                    })?;
                    commands.push(command);
                    continue;
                }
            }
            // who isn't refused works where it moves (M8, task 10a)
            if command.expect == Outcome::Recorded && !theirs(&setup, &command) {
                return Err(format!(
                    "command {seq} must be recorded, but {} doesn't work at every place it moves",
                    command.actor
                ));
            }
            match &command.expect {
                // a change of a record moves nothing (M5)
                Outcome::Recorded
                    if command.name != "journal.post" && command.movement.lines().is_empty() => {}
                Outcome::Recorded => key.try_apply(&command.movement).map_err(|refusal| {
                    format!(
                        "command {seq} must be recorded, but the answer key refuses it: {}",
                        refusal.message
                    )
                })?,
                // held for approval: the kernel would take it, and nothing changes until someone approves (M5)
                Outcome::Held { rule } => {
                    if let Err(refusal) = key.clone().try_apply(&command.movement) {
                        return Err(format!(
                            "command {seq} is held by {rule}, but the answer key refuses it first: {}",
                            refusal.message
                        ));
                    }
                }
                Outcome::Refused { rule } => {
                    if command.planted.is_none() {
                        return Err(format!(
                            "command {seq} is to be refused but is not a planted case: every refusal in a world is planted and listed"
                        ));
                    }
                    // refused for who asks, not for what moves (M8, task 10a): the key would take the movement, and must find a
                    // place in it that isn't theirs
                    if rule == shop_branches::RULE_NOT_THEIRS {
                        if theirs(&setup, &command) {
                            return Err(format!(
                                "command {seq} is planted as refused by {rule}, but {} works at every place it moves",
                                command.actor
                            ));
                        }
                    } else {
                        match key.clone().try_apply(&command.movement) {
                            Ok(()) => {
                                return Err(format!(
                                    "command {seq} is planted as refused by {rule}, but the answer key takes it: it would be recorded"
                                ));
                            }
                            Err(refusal) => {
                                let actual =
                                    rule_of(refusal.reason).unwrap_or("no rule of the kernel");
                                if actual != rule {
                                    return Err(format!(
                                        "command {seq} is planted as refused by {rule}, but the answer key refuses it by {actual}: {}",
                                        refusal.message
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            if let Some(kind) = &command.planted {
                planted.push(Planted {
                    id: format!("PLANT-{:04}", planted.len() + 1),
                    kind: kind.clone(),
                    seq,
                    date,
                    outcome: command.expect.clone(),
                });
            }
            commands.push(command);
        }
        while today <= last_day {
            day_ends.push(DayEnd {
                date: today,
                key: key.clone(),
            });
            today = today.plus(1);
        }
        Ok(Self {
            setup,
            seed,
            days,
            commands,
            planted,
            day_ends,
        })
    }

    /// What the world started from.
    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// Whether each command is its actor's own (M8, task 10a): played with their credential, at the moment it is played. In the
    /// worlds before, everything is the owner's, dated on the world's days.
    pub fn has_people(&self) -> bool {
        self.setup.profile == shop_branches::PROFILE
    }

    /// Who works in the world, each with a role and the units they hold it at.
    pub fn people(&self) -> &'static [(&'static str, &'static str, &'static [&'static str])] {
        if self.has_people() {
            &shop_branches::PEOPLE
        } else {
            &[]
        }
    }

    /// The seed.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// How many days it runs.
    pub fn days(&self) -> u32 {
        self.days
    }

    /// The commands, in time order.
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// The planted cases, in the order of their commands.
    pub fn planted(&self) -> &[Planted] {
        &self.planted
    }

    /// The answer key at the end of each day, from the first day to the last.
    pub fn day_ends(&self) -> &[DayEnd] {
        &self.day_ends
    }

    /// The answer key at the end of a day, if the day is one of the world's.
    pub fn key_at_end_of(&self, date: Date) -> Option<&AnswerKey> {
        self.day_ends
            .iter()
            .find(|end| end.date == date)
            .map(|end| &end.key)
    }

    /// The key's purchase history (M8, task 6b, CUS-009), as JSON: each customer of a shop-small world under its
    /// survivor, with the four measures of the report subject `purchase` as `report.query` answers them (a quantity
    /// as text with four decimals, money in cents and visits as numbers), from the recorded commands.
    pub fn purchases(&self) -> Result<String, String> {
        if self.setup.profile != shop_small::PROFILE {
            return Err(format!(
                "{} names no customers: the purchase history is shop-small's",
                self.setup.profile
            ));
        }
        let key = shop_small::purchases(&self.setup, self.days, &self.commands)?;
        let customers: serde_json::Map<String, serde_json::Value> = key
            .into_iter()
            .map(|(party, figures)| {
                (
                    party,
                    serde_json::json!({
                        "bought_qty": format!("{}.0000", figures.bought),
                        "returned_qty": format!("{}.0000", figures.returned),
                        "bought_net": figures.net,
                        "visits": figures.visits,
                    }),
                )
            })
            .collect();
        Ok(serde_json::Value::Object(customers).to_string() + "\n")
    }

    /// The key's figures by unit and day (M8, task 10a, SIM-018), as JSON lines: what each unit of `shop-branches` sold, took back
    /// and took in, by method, its GST and cost, and the pairs that lie in it at the day's end.
    pub fn figures(&self) -> Result<String, String> {
        if self.setup.profile != shop_branches::PROFILE {
            return Err(format!("{} has no figures by unit", self.setup.profile));
        }
        Ok(shop_branches::figures(&self.setup, &self.commands)
            .into_iter()
            .map(|((date, unit), figures)| {
                serde_json::json!({
                    "date": date.to_string(), "unit": unit, "sold": figures.sold, "back": figures.back,
                    "takings": figures.takings, "gst": figures.gst, "cost": figures.cost, "on_hand": figures.on_hand,
                })
                .to_string()
                    + "\n"
            })
            .collect())
    }

    /// The commands as text, one a line: position, moment in business time, actor, command, key, the lines
    /// moved, and what must happen. A planted case is marked at the end of its line.
    pub fn script(&self) -> String {
        let ids: BTreeMap<usize, &Planted> = self.planted.iter().map(|p| (p.seq, p)).collect();
        let mut text = String::new();
        for command in &self.commands {
            text.push_str(&format!(
                "{:05} {} {} {} {} [{}] => {}",
                command.seq,
                self.setup.zone.text(command.at),
                command.actor,
                command.name,
                command.key,
                command.movement,
                command.expect
            ));
            if let Some(planted) = ids.get(&command.seq) {
                text.push_str(&format!(" ({} {})", planted.id, planted.kind));
            }
            text.push('\n');
        }
        text
    }

    /// The planted cases as text: a heading, then one line a case with its id, the position of its command,
    /// the day, the kind and the right outcome.
    pub fn manifest(&self) -> String {
        let mut text = format!(
            "# planted cases of {}, seed {}, {} days: {}\n",
            self.setup.profile,
            self.seed,
            self.days,
            self.planted.len()
        );
        for planted in &self.planted {
            text.push_str(&format!(
                "{} | command {:05} | {} | {} | {}\n",
                planted.id, planted.seq, planted.date, planted.kind, planted.outcome
            ));
        }
        text
    }
}

// ------------------------------------------------------------------------------------------- the set-ups

fn unit(code: &str, parent: Option<&str>) -> Unit {
    Unit {
        code: code.to_string(),
        parent: parent.map(str::to_string),
    }
}

fn account(
    code: &str,
    kind: AccountKind,
    unit: Option<&str>,
    currency: Option<&str>,
    allow_negative: bool,
) -> Account {
    Account {
        code: code.to_string(),
        kind,
        unit: unit.map(str::to_string),
        currency: currency.map(str::to_string),
        allow_negative,
    }
}

fn party(code: &str, role: &str, facts: &[(&str, &str)]) -> Party {
    Party {
        code: code.to_string(),
        role: role.to_string(),
        facts: facts
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect(),
    }
}

fn quantity(account: &str, item: &str, units: i64) -> Line {
    Line::quantity(account, item, units * ONE)
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

/// A field of the business's own: record type, name, data type, its choices, its default, its class, its time.
fn field(
    record_type: &str,
    name: &str,
    data_type: &str,
    choices: &[&str],
    default: Option<&str>,
    class: Option<&str>,
    time_kind: Option<&str>,
) -> Field {
    Field {
        record_type: record_type.to_string(),
        name: name.to_string(),
        data_type: data_type.to_string(),
        choices: choices.iter().map(|c| c.to_string()).collect(),
        default: default.map(str::to_string),
        class: class.map(str::to_string),
        time_kind: time_kind.map(str::to_string),
    }
}

/// The formula of the leave entitlement (fixtures, section 11), as the service is told it.
pub const LEAVE_FORMULA: &str =
    "min(lookup(leave_days, record.grade).days + years_between(record.joined, period.start), 18)";

fn leave_calculation(code: &str, policy: &str) -> Result<Calculation, String> {
    Ok(Calculation {
        code: code.to_string(),
        formula: LEAVE_FORMULA.to_string(),
        fields: vec![String::from("grade"), String::from("joined")],
        tables: vec![String::from("leave_days")],
        policy: policy.to_string(),
        scale: 1,
        valid_from: Date::new(2026, 1, 1)?,
    })
}

fn limit(
    code: &str,
    condition: &str,
    limit_minor: i64,
    valid_from: Option<Date>,
    valid_to: Option<Date>,
) -> Rule {
    Rule {
        code: code.to_string(),
        applies_to: String::from("group:journal"),
        effect: String::from("approval"),
        condition: condition.to_string(),
        currency: String::from("SGD"),
        limit_minor,
        valid_from,
        valid_to,
    }
}

/// The set-up of a profile: the fixtures of the test cases.
pub fn setup_of(profile: &str) -> Result<Setup, String> {
    let singapore = Zone::fixed(8, 0)?;
    match profile {
        "shop-tiny" => Ok(Setup {
            profile: profile.to_string(),
            zone: singapore,
            first_day: Date::new(2026, 12, 1)?,
            units: vec![
                unit("ROOT", None),
                unit("RETAIL", Some("ROOT")),
                unit("SHOP-BUGIS", Some("RETAIL")),
                unit("WHOLESALE", Some("ROOT")),
            ],
            accounts: vec![
                account(
                    "LOC-BUGIS",
                    AccountKind::Quantity,
                    Some("SHOP-BUGIS"),
                    None,
                    false,
                ),
                account(
                    "LOC-WH",
                    AccountKind::Quantity,
                    Some("WHOLESALE"),
                    None,
                    false,
                ),
                account("BND-SUPPLIERS", AccountKind::Boundary, None, None, true),
                account("BND-CUSTOMERS", AccountKind::Boundary, None, None, true),
                account("BND-ADJUST", AccountKind::Boundary, None, None, true),
                account("CASH", AccountKind::Money, None, Some("SGD"), true),
                account("SALES", AccountKind::Money, None, Some("SGD"), true),
                account("INVENTORY", AccountKind::Money, None, Some("SGD"), true),
                account("COGS", AccountKind::Money, None, Some("SGD"), true),
                account("RECEIVABLE", AccountKind::Money, None, Some("SGD"), true),
            ],
            items: vec![Item {
                code: String::from("SHOE"),
                kind: String::from("good"),
                variants: vec![String::from("SHOE-38-BLK"), String::from("SHOE-39-BLK")],
                values: pairs(&[
                    ("season", "AW26"),
                    ("warranty_months", "6"),
                    ("cost_note", "landed at 40.00 a pair"),
                ]),
            }],
            parties: vec![
                party("P-ALICE", "customer", &[]),
                party("P-SUPPLY", "supplier", &[("bank_account", "SG-TEST-0001")]),
                party("P-MEI", "employee", &[]),
            ],
            opening: vec![
                Movement::new(vec![
                    quantity("BND-ADJUST", "SHOE-38-BLK", -5),
                    quantity("LOC-BUGIS", "SHOE-38-BLK", 5),
                ]),
                Movement::new(vec![
                    quantity("BND-ADJUST", "SHOE-39-BLK", -3),
                    quantity("LOC-BUGIS", "SHOE-39-BLK", 3),
                ]),
            ],
            // M5 (fixtures, section 11): the shop's own fields, and journal.limit as an expression, changed on a date
            fields: vec![
                field(
                    "item",
                    "season",
                    "choice",
                    &["SS26", "AW26"],
                    Some("SS26"),
                    None,
                    None,
                ),
                field("item", "cost_note", "text", &[], None, Some("cost"), None),
                field("item", "warranty_months", "whole", &[], None, None, None),
                field(
                    "party",
                    "bank_account",
                    "text",
                    &[],
                    None,
                    Some("bank"),
                    None,
                ),
            ],
            tables: Vec::new(),
            calculations: Vec::new(),
            rules: vec![
                limit(
                    "journal.limit.nov",
                    "amount > 500.00",
                    50_000,
                    None,
                    Some(Date::new(2026, 11, 30)?),
                ),
                limit(
                    "journal.limit.dec",
                    "amount > 300.00",
                    30_000,
                    Some(Date::new(2026, 12, 1)?),
                    None,
                ),
            ],
        }),
        "office-tiny" => Ok(Setup {
            profile: profile.to_string(),
            zone: singapore,
            first_day: Date::new(2027, 1, 4)?,
            units: vec![unit("ROOT", None), unit("OFFICE", Some("ROOT"))],
            accounts: vec![
                account("LEAVE-ANNUAL", AccountKind::Quantity, None, None, false),
                account("HOURS", AccountKind::Quantity, None, None, true),
                account("BND-ENTITLEMENT", AccountKind::Boundary, None, None, true),
                account("BND-WORK", AccountKind::Boundary, None, None, true),
            ],
            items: vec![
                Item {
                    code: String::from("LEAVE-DAY"),
                    kind: String::from("day"),
                    variants: Vec::new(),
                    values: Vec::new(),
                },
                Item {
                    code: String::from("HOUR"),
                    kind: String::from("hour"),
                    variants: Vec::new(),
                    values: Vec::new(),
                },
            ],
            parties: vec![
                party(
                    "P-MEI",
                    "employee",
                    &[("grade", "G2"), ("joined", "2025-03-15")],
                ),
                party(
                    "P-RAJ",
                    "employee",
                    &[("grade", "G3"), ("joined", "2020-06-01")],
                ),
            ],
            opening: Vec::new(),
            // M5 (fixtures, section 11): grade takes effect on a date, joined is a fact; the leave table; the
            // entitlement with each policy
            fields: vec![
                field(
                    "party",
                    "grade",
                    "choice",
                    &["G1", "G2", "G3"],
                    None,
                    None,
                    Some("effective"),
                ),
                field("party", "joined", "date", &[], None, None, Some("fact")),
            ],
            tables: vec![RateTable {
                code: String::from("leave_days"),
                name: String::from("Days of annual leave by grade"),
                keys: pairs(&[("grade", "text")]),
                values: pairs(&[("days", "number")]),
                rows: vec![
                    RateRow {
                        keys: pairs(&[("grade", "G2")]),
                        values: pairs(&[("days", "14")]),
                        valid_from: Date::new(2026, 1, 1)?,
                    },
                    RateRow {
                        keys: pairs(&[("grade", "G3")]),
                        values: pairs(&[("days", "16")]),
                        valid_from: Date::new(2026, 1, 1)?,
                    },
                ],
            }],
            calculations: vec![
                leave_calculation("leave_entitlement", "adjust")?,
                leave_calculation("sample_keep", "keep")?,
                leave_calculation("sample_flag", "flag")?,
            ],
            rules: Vec::new(),
        }),
        shop_small::PROFILE => Ok(shop_small::setup(singapore, Date::new(2026, 12, 1)?)),
        shop_branches::PROFILE => Ok(shop_branches::setup(singapore, Date::new(2026, 12, 1)?)),
        other => Err(format!(
            "there is no world called {other}; the worlds are {} and {}",
            PROFILES[..PROFILES.len() - 1].join(", "),
            PROFILES[PROFILES.len() - 1]
        )),
    }
}

// ------------------------------------------------------------------------------------------- the generators

/// A script being written: the commands so far, and the answer key they lead to, which the generator reads to
/// know what is possible next.
struct Script {
    key: AnswerKey,
    commands: Vec<Command>,
    zone: Zone,
    rules: Vec<Rule>,
}

impl Script {
    fn new(setup: &Setup) -> Result<Self, String> {
        Ok(Self {
            key: opening_key(setup)?,
            commands: Vec::new(),
            zone: setup.zone,
            rules: setup.rules.clone(),
        })
    }

    /// The rule that holds a journal at this moment, if any (M5).
    fn held(&self, at: Instant, movement: &Movement) -> Option<String> {
        journal_limit(&self.rules, self.zone.date_of(at), movement)
    }

    /// A command that is not a journal (M5): its movement, if it has one, is taken by the answer key.
    fn call(&mut self, command: Command) -> Result<(), String> {
        if !command.movement.lines().is_empty() {
            self.take(&command.movement)?;
        }
        self.commands.push(command);
        Ok(())
    }

    /// A command that must be recorded.
    fn record(&mut self, at: Instant, actor: &str, lines: Vec<Line>) -> Result<(), String> {
        let movement = Movement::new(lines);
        // over the limit of its day it is held, and the answer key does not take it (M5)
        if let Some(rule) = self.held(at, &movement) {
            self.commands
                .push(Command::journal(at, actor, movement).expecting(Outcome::Held { rule }));
            return Ok(());
        }
        self.take(&movement)?;
        self.commands.push(Command::journal(at, actor, movement));
        Ok(())
    }

    /// A planted case.
    fn plant(
        &mut self,
        at: Instant,
        actor: &str,
        lines: Vec<Line>,
        kind: &str,
        outcome: Outcome,
    ) -> Result<(), String> {
        let movement = Movement::new(lines);
        let outcome = match (outcome, self.held(at, &movement)) {
            (Outcome::Recorded, Some(rule)) => Outcome::Held { rule },
            (outcome, _) => outcome,
        };
        if outcome == Outcome::Recorded {
            self.take(&movement)?;
        }
        self.commands
            .push(Command::journal(at, actor, movement).planted(kind, outcome));
        Ok(())
    }

    /// A request kept apart: a pending journal, its place in the script returned so that it can be posted or voided
    /// later (M6, task 7).
    fn hold(&mut self, at: Instant, actor: &str, lines: Vec<Line>) -> Result<usize, String> {
        let movement = Movement::new(lines);
        let index = self.commands.len();
        self.key
            .place_hold(&format!("hold-{index}"), &movement)
            .map_err(|refusal| {
                format!(
                    "the generator asked for a hold the answer key refuses: {}",
                    refusal.message
                )
            })?;
        let mut command = Command::journal(at, actor, movement);
        command.inputs = vec![(String::from("pending"), String::from("true"))];
        self.commands.push(command);
        Ok(index)
    }

    /// The hold at `index` posted, or voided (M6, task 7).
    fn resolve(
        &mut self,
        at: Instant,
        actor: &str,
        index: usize,
        post: bool,
    ) -> Result<(), String> {
        let name = format!("hold-{index}");
        let done = if post {
            self.key.post_hold(&name, None)
        } else {
            self.key.void_hold(&name)
        };
        done.map_err(|refusal| {
            format!(
                "the generator resolved a hold the answer key refuses: {}",
                refusal.message
            )
        })?;
        self.commands.push(Command::call(
            at,
            actor,
            if post { "hold.post" } else { "hold.void" },
            &[("hold", &format!("@{index}"))],
            Movement::new(Vec::new()),
        ));
        Ok(())
    }

    fn take(&mut self, movement: &Movement) -> Result<(), String> {
        self.key.try_apply(movement).map_err(|refusal| {
            format!(
                "the generator wrote a movement the answer key refuses: {}",
                refusal.message
            )
        })
    }
}

/// A number below a bound, as a count that can be added to quantities and money.
fn below(rng: &mut Rng, bound: i64) -> i64 {
    let bound = u64::try_from(bound.max(1)).unwrap_or(1);
    i64::try_from(rng.below(bound)).unwrap_or(0)
}

/// The price of a pair, in cents: SGD 60.00.
const PRICE: i64 = 6_000;
const SHOP: &str = "LOC-BUGIS";
const WAREHOUSE: &str = "LOC-WH";
const CUSTOMER: &str = "P-ALICE";
/// The shop is open from 10:00 to 21:00.
const OPENS_AT: i64 = 10 * 3_600;
const OPEN_FOR: i64 = 11 * 3_600;

/// The kinds of planted case of the shop.
const SHOP_PLANTS: [&str; 3] = ["oversell", "unbalanced", "last-unit"];
/// The kinds of planted case of the office.
const OFFICE_PLANTS: [&str; 2] = ["overdraw", "unbalanced"];

struct Shop {
    script: Script,
    rng: Rng,
    variants: Vec<String>,
}

impl Shop {
    /// The variants of which a location holds at least one whole unit.
    fn in_stock(&self, location: &str) -> Vec<String> {
        self.variants
            .iter()
            .filter(|v| self.script.key.quantity(location, v) >= ONE)
            .cloned()
            .collect()
    }

    fn any_variant(&mut self) -> String {
        self.rng.pick(&self.variants).clone()
    }

    fn delivery(&mut self, at: Instant, to: &str) -> Result<(), String> {
        let variant = self.any_variant();
        let count = if to == WAREHOUSE {
            4 + below(&mut self.rng, 9)
        } else {
            2 + below(&mut self.rng, 5)
        };
        self.script.record(
            at,
            "staff",
            vec![
                quantity("BND-SUPPLIERS", &variant, -count),
                quantity(to, &variant, count),
            ],
        )
    }

    /// The shelf is empty: pairs come over from the warehouse, or, if that is empty too, from the supplier.
    fn restock(&mut self, at: Instant) -> Result<(), String> {
        if self.in_stock(WAREHOUSE).is_empty() {
            self.delivery(at, SHOP)
        } else {
            self.transfer(at)
        }
    }

    /// A sale of up to three pairs of something on the shelf, paid in cash or put on the customer's account.
    /// With nothing on the shelf the shelf is filled instead.
    fn sale(&mut self, at: Instant, on_account: bool) -> Result<(), String> {
        let stocked = self.in_stock(SHOP);
        if stocked.is_empty() {
            return self.restock(at);
        }
        let variant = self.rng.pick(&stocked).clone();
        let on_shelf = self.script.key.quantity(SHOP, &variant) / ONE;
        let count = 1 + below(&mut self.rng, on_shelf.min(3));
        self.script.record(
            at,
            "staff",
            vec![
                quantity(SHOP, &variant, -count),
                quantity("BND-CUSTOMERS", &variant, count),
            ],
        )?;
        self.payment_for(Instant(at.0 + 1), count * PRICE, on_account)
    }

    fn payment_for(&mut self, at: Instant, amount: i64, on_account: bool) -> Result<(), String> {
        let paid_into = if on_account {
            Line::money("RECEIVABLE", "SGD", amount).for_party(CUSTOMER)
        } else {
            Line::money("CASH", "SGD", amount)
        };
        self.script.record(
            at,
            "staff",
            vec![paid_into, Line::money("SALES", "SGD", -amount)],
        )
    }

    /// The customer pays what she owes, or one pair's worth of it. If she owes nothing there is a sale instead.
    fn customer_pays(&mut self, at: Instant) -> Result<(), String> {
        let owed = self.script.key.money_of("RECEIVABLE", "SGD", CUSTOMER);
        if owed <= 0 {
            return self.sale(at, false);
        }
        let amount = if below(&mut self.rng, 2) == 0 {
            owed
        } else {
            owed.min(PRICE)
        };
        self.script.record(
            at,
            "staff",
            vec![
                Line::money("CASH", "SGD", amount),
                Line::money("RECEIVABLE", "SGD", -amount).for_party(CUSTOMER),
            ],
        )
    }

    /// Pairs move from the warehouse to the shop. With an empty warehouse there is a delivery to it instead.
    fn transfer(&mut self, at: Instant) -> Result<(), String> {
        let stocked = self.in_stock(WAREHOUSE);
        if stocked.is_empty() {
            return self.delivery(at, WAREHOUSE);
        }
        let variant = self.rng.pick(&stocked).clone();
        let held = self.script.key.quantity(WAREHOUSE, &variant) / ONE;
        let count = 1 + below(&mut self.rng, held.min(6));
        self.script.record(
            at,
            "mgr",
            vec![
                quantity(WAREHOUSE, &variant, -count),
                quantity(SHOP, &variant, count),
            ],
        )
    }

    /// A count of the shelf finds one pair missing. With an empty shelf there is nothing to find, and the shelf
    /// is filled instead.
    fn count_correction(&mut self, at: Instant) -> Result<(), String> {
        let stocked = self.in_stock(SHOP);
        if stocked.is_empty() {
            return self.restock(at);
        }
        let variant = self.rng.pick(&stocked).clone();
        self.script.record(
            at,
            "mgr",
            vec![
                quantity(SHOP, &variant, -1),
                quantity("BND-ADJUST", &variant, 1),
            ],
        )
    }

    /// Something ordinary happens.
    fn event(&mut self, at: Instant) -> Result<(), String> {
        match below(&mut self.rng, 100) {
            0..=44 => self.sale(at, false),
            45..=59 => self.sale(at, true),
            60..=69 => self.customer_pays(at),
            70..=84 => self.delivery(at, SHOP),
            85..=91 => self.delivery(at, WAREHOUSE),
            92..=96 => self.transfer(at),
            _ => self.count_correction(at),
        }
    }

    /// A planted case of this kind.
    fn plant(&mut self, at: Instant, kind: &str) -> Result<(), String> {
        match kind {
            "last-unit" => {
                // exactly what is on the shelf leaves: it must be recorded, and the shelf is then empty.
                // With an empty shelf a delivery comes first, so that the case keeps its turn.
                let mut at = at;
                if self.in_stock(SHOP).is_empty() {
                    self.delivery(at, SHOP)?;
                    at = Instant(at.0 + 2);
                }
                let stocked = self.in_stock(SHOP);
                let variant = self.rng.pick(&stocked).clone();
                let all = self.script.key.quantity(SHOP, &variant);
                self.script.plant(
                    at,
                    "staff",
                    vec![
                        Line::quantity(SHOP, &variant, -all),
                        Line::quantity("BND-CUSTOMERS", &variant, all),
                    ],
                    "last-unit",
                    Outcome::Recorded,
                )?;
                self.payment_for(Instant(at.0 + 1), all / ONE * PRICE, false)
            }
            "unbalanced" => {
                let lines = if below(&mut self.rng, 2) == 0 {
                    let variant = self.any_variant();
                    vec![
                        quantity(SHOP, &variant, -2),
                        quantity("BND-CUSTOMERS", &variant, 1),
                    ]
                } else {
                    vec![
                        Line::money("CASH", "SGD", 10_000),
                        Line::money("SALES", "SGD", -9_000),
                    ]
                };
                self.script.plant(
                    at,
                    "staff",
                    lines,
                    "unbalanced",
                    Outcome::refused(RULE_BALANCES),
                )
            }
            _ => {
                // one pair more than there is
                let variant = self.any_variant();
                let asked = self.script.key.quantity(SHOP, &variant) + ONE;
                self.script.plant(
                    at,
                    "staff",
                    vec![
                        Line::quantity(SHOP, &variant, -asked),
                        Line::quantity("BND-CUSTOMERS", &variant, asked),
                    ],
                    "oversell",
                    Outcome::refused(RULE_NO_NEGATIVE),
                )
            }
        }
    }
}

/// The moment of the n-th thing of a day: the opening hours are cut into equal slots, and each thing happens
/// somewhere in its own slot, so that the order is certain and a second command can follow one second later.
fn moment(zone: Zone, date: Date, slot: i64, slots: i64, rng: &mut Rng) -> Result<Instant, String> {
    let length = OPEN_FOR / slots.max(1);
    let of_day = OPENS_AT + slot * length + below(rng, length - 60);
    let part = |n: i64| u32::try_from(n).unwrap_or(0);
    zone.at(
        date,
        part(of_day / 3_600),
        part(of_day % 3_600 / 60),
        part(of_day % 60),
    )
}

fn shop_script(setup: &Setup, seed: u64, days: u32) -> Result<Vec<Command>, String> {
    let zone = setup.zone;
    let first = setup.first_day;
    let mut shop = Shop {
        script: Script::new(setup)?,
        rng: Rng::new(seed),
        variants: setup
            .items
            .iter()
            .flat_map(|item| item.variants.iter().cloned())
            .collect(),
    };

    // The first day is worked by hand and is the same for every seed: two pairs of 38 are sold for SGD 120.00
    // in cash, and four pairs of 39 arrive.
    let sold_at = zone.at(first, 10, 15, 0)?;
    shop.script.record(
        sold_at,
        "staff",
        vec![
            quantity(SHOP, "SHOE-38-BLK", -2),
            quantity("BND-CUSTOMERS", "SHOE-38-BLK", 2),
        ],
    )?;
    shop.payment_for(Instant(sold_at.0 + 1), 2 * PRICE, false)?;
    shop.script.record(
        zone.at(first, 15, 30, 0)?,
        "staff",
        vec![
            quantity("BND-SUPPLIERS", "SHOE-39-BLK", -4),
            quantity(SHOP, "SHOE-39-BLK", 4),
        ],
    )?;

    // From the second day the seed decides. Three things have a rhythm of their own: a planted case every
    // third day, a delivery to the warehouse and a count of the shelf once a week.
    let mut next_plant = usize::try_from(shop.rng.below(3)).unwrap_or(0);
    for day in 2..=days {
        let date = first.plus(i64::from(day) - 1);
        let ordinary = 2 + below(&mut shop.rng, 3);
        let plant_before = (day % 3 == 2).then(|| below(&mut shop.rng, ordinary));
        let weekly = day % 7 == 3 || day % 7 == 0;
        let slots = ordinary + i64::from(plant_before.is_some()) + i64::from(weekly);
        let mut slot = 0;
        let mut next_moment = |rng: &mut Rng| -> Result<Instant, String> {
            let at = moment(zone, date, slot, slots, rng)?;
            slot += 1;
            Ok(at)
        };
        if weekly {
            let at = next_moment(&mut shop.rng)?;
            if day % 7 == 3 {
                shop.delivery(at, WAREHOUSE)?;
            } else {
                shop.count_correction(at)?;
            }
        }
        for n in 0..ordinary {
            if plant_before == Some(n) {
                let at = next_moment(&mut shop.rng)?;
                shop.plant(at, SHOP_PLANTS[next_plant % SHOP_PLANTS.len()])?;
                next_plant += 1;
            }
            let at = next_moment(&mut shop.rng)?;
            shop.event(at)?;
        }
    }
    Ok(shop.script.commands)
}

/// The days of annual leave of a grade for a year, counted on the first day of that year: the table of the
/// fixture, worked here on its own. G2 has 14 days and G3 has 16; one more for each full year of service; never
/// more than 18.
fn leave_days(grade: &str, joined: Date, year: i32) -> Result<i64, String> {
    let base = match grade {
        "G2" => 14,
        "G3" => 16,
        other => return Err(format!("the leave table has no grade {other}")),
    };
    let served = full_years(joined, Date::new(year, 1, 1)?);
    Ok((base + served).min(18))
}

/// The working day `n` working days after `date` (Saturdays and Sundays are not worked).
fn working_day_after(date: Date, n: u32) -> Date {
    let mut day = date;
    let mut left = n;
    while left > 0 {
        day = day.plus(1);
        if day.weekday() <= 5 {
            left -= 1;
        }
    }
    day
}

fn office_script(setup: &Setup, seed: u64, days: u32) -> Result<Vec<Command>, String> {
    let zone = setup.zone;
    let first = setup.first_day;
    let mut script = Script::new(setup)?;
    let people: Vec<String> = setup.parties.iter().map(|p| p.code.clone()).collect();
    // what each person's leave was credited, in ten-thousandths, for the year's correction (M6, task 7)
    let mut credited_of: Vec<(String, i64)> = Vec::new();

    // The first day is worked by hand: the year's leave is credited to each employee.
    for (n, person) in setup.parties.iter().enumerate() {
        let missing = |what: &str| format!("{} has no {what}", person.code);
        let grade = person.fact("grade").ok_or_else(|| missing("grade"))?;
        let joined = Date::parse(
            person
                .fact("joined")
                .ok_or_else(|| missing("day of joining"))?,
        )?;
        let credited = leave_days(grade, joined, first.year())?;
        credited_of.push((person.code.clone(), credited * ONE));
        // M5, task 10: credited by the service's calculation, not a number written in; the answer key's own
        // leave_days gives the movement, and the reply must give the same value
        let as_of = first.to_string();
        script.call(
            Command::call(
                zone.at(first, 9, 0, u32::try_from(n).unwrap_or(0))?,
                "owner",
                "calculation.post",
                &[
                    ("calculation", "leave_entitlement"),
                    ("for", &person.code),
                    ("as_of", &as_of),
                    ("to", "LEAVE-ANNUAL"),
                    ("from", "BND-ENTITLEMENT"),
                    ("sku", "LEAVE-DAY"),
                ],
                Movement::new(vec![
                    quantity("BND-ENTITLEMENT", "LEAVE-DAY", -credited),
                    quantity("LEAVE-ANNUAL", "LEAVE-DAY", credited).for_party(&person.code),
                ]),
            )
            .valued(&format!("{credited}.0")),
        )?;
    }

    // M5, task 10: on the second day, a planted promotion: P-MEI a G3 from 1 July of the year, then her leave
    // rechecked. The answer key works the year out in parts by its own pro rata: the difference is credited.
    if days >= 2
        && let Some(mei) = setup.parties.iter().find(|p| p.code == "P-MEI")
    {
        let day = first.plus(1);
        let year = first.year();
        let joined = Date::parse(mei.fact("joined").ok_or("P-MEI has no day of joining")?)?;
        let before = leave_days(mei.fact("grade").ok_or("P-MEI has no grade")?, joined, year)?;
        let after = leave_days("G3", joined, year)?;
        let (start, july, next) = (
            Date::new(year, 1, 1)?,
            Date::new(year, 7, 1)?,
            Date::new(year + 1, 1, 1)?,
        );
        let now = prorated(
            &[
                (july.days() - start.days(), before * ONE),
                (next.days() - july.days(), after * ONE),
            ],
            next.days() - start.days(),
        );
        let more = now - before * ONE;
        if let Some((_, credited)) = credited_of.iter_mut().find(|(code, _)| code == "P-MEI") {
            *credited += more;
        }
        let from_july = zone.text(zone.at(july, 0, 0, 0)?);
        script.call(Command::call(
            zone.at(day, 8, 0, 0)?,
            "owner",
            "party.update",
            &[
                ("code", "P-MEI"),
                ("grade", "G3"),
                ("effective_at", &from_july),
            ],
            Movement::new(Vec::new()),
        ))?;
        script.call(
            Command::call(
                zone.at(day, 8, 1, 0)?,
                "owner",
                "calculation.recheck",
                &[("party", "P-MEI")],
                Movement::new(vec![
                    Line::quantity("BND-ENTITLEMENT", "LEAVE-DAY", -more),
                    Line::quantity("LEAVE-ANNUAL", "LEAVE-DAY", more).for_party("P-MEI"),
                ]),
            )
            // the adjustment is of the value computed as of the first day, and takes effect that day (M5; M7, task 5d)
            .taking_effect_on(first),
        )?;
    }

    // From the second day the seed decides, on working days only (M6, task 7). In the morning, the requests that end
    // today are posted, or cancelled the day before their day; then each person may ask for leave two working days on,
    // as a hold. At noon, every third day or on the next working day after it, a planted case; in the evening the
    // hours of the day, none on a full day of leave and four on a half day. In the year, P-MEI's day of joining is
    // corrected on the first working day of March, and her leave rechecked.
    let mut rng = Rng::new(seed);
    let mut next_plant = usize::try_from(rng.below(2)).unwrap_or(0);
    let mut plant_due = false;
    let last = first.plus(i64::from(days) - 1);
    let march = working_day_after(Date::new(first.year(), 3, 1)?.plus(-1), 1);
    // (the day, the hold's place, posted or voided, whose, how much)
    let mut due: Vec<(Date, usize, bool, String, i64)> = Vec::new();
    for day in 2..=days {
        let date = first.plus(i64::from(day) - 1);
        if day % 3 == 2 {
            plant_due = true;
        }
        if date.weekday() > 5 {
            continue;
        }
        if date == march
            && let Some(mei) = setup.parties.iter().find(|p| p.code == "P-MEI")
        {
            let year = first.year();
            let corrected = Date::new(2024, 3, 15)?;
            let (start, july, next) = (
                Date::new(year, 1, 1)?,
                Date::new(year, 7, 1)?,
                Date::new(year + 1, 1, 1)?,
            );
            let grade = mei.fact("grade").ok_or("P-MEI has no grade")?;
            let now = prorated(
                &[
                    (
                        july.days() - start.days(),
                        leave_days(grade, corrected, year)? * ONE,
                    ),
                    (
                        next.days() - july.days(),
                        leave_days("G3", corrected, year)? * ONE,
                    ),
                ],
                next.days() - start.days(),
            );
            let credited = credited_of
                .iter()
                .find(|(code, _)| code == "P-MEI")
                .map(|(_, c)| *c)
                .ok_or("P-MEI was never credited")?;
            let more = now - credited;
            // dated at its own moment of the world's time, as every change of a simulated world is: the service's
            // clock is not the world's
            let at = zone.at(date, 7, 0, 0)?;
            let at_text = zone.text(at);
            script.call(Command::call(
                at,
                "owner",
                "party.update",
                &[
                    ("code", "P-MEI"),
                    ("joined", "2024-03-15"),
                    ("effective_at", &at_text),
                ],
                Movement::new(Vec::new()),
            ))?;
            script.call(
                Command::call(
                    zone.at(date, 7, 1, 0)?,
                    "owner",
                    "calculation.recheck",
                    &[("party", "P-MEI")],
                    Movement::new(vec![
                        Line::quantity("BND-ENTITLEMENT", "LEAVE-DAY", -more),
                        Line::quantity("LEAVE-ANNUAL", "LEAVE-DAY", more).for_party("P-MEI"),
                    ]),
                )
                .taking_effect_on(first),
            )?;
        }
        // the requests that end today
        let mut on_leave: BTreeMap<String, i64> = BTreeMap::new();
        let ending: Vec<_> = due.iter().filter(|d| d.0 == date).cloned().collect();
        due.retain(|d| d.0 != date);
        for (n, (_, index, post, person, asked)) in ending.into_iter().enumerate() {
            script.resolve(
                zone.at(date, 8, 30, u32::try_from(n).unwrap_or(0))?,
                "owner",
                index,
                post,
            )?;
            if post {
                *on_leave.entry(person).or_insert(0) += asked;
            }
        }
        // the requests asked for today, for two working days on
        let target = working_day_after(date, 2);
        for (n, person) in people.iter().enumerate() {
            let roll = below(&mut rng, 100);
            let left = script
                .key
                .available_quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", person);
            let asked = if roll < 8 && left >= ONE {
                ONE
            } else if roll < 14 && left >= ONE / 2 {
                ONE / 2
            } else {
                0
            };
            if asked == 0 || target > last {
                continue;
            }
            let index = script.hold(
                zone.at(date, 9, u32::try_from(n).unwrap_or(0), 0)?,
                "owner",
                vec![
                    Line::quantity("LEAVE-ANNUAL", "LEAVE-DAY", -asked).for_party(person),
                    Line::quantity("BND-ENTITLEMENT", "LEAVE-DAY", asked),
                ],
            )?;
            // one request in five is cancelled the working day before its day
            if below(&mut rng, 5) == 0 {
                due.push((
                    working_day_after(date, 1),
                    index,
                    false,
                    person.clone(),
                    asked,
                ));
            } else {
                due.push((target, index, true, person.clone(), asked));
            }
        }
        if plant_due {
            plant_due = false;
            let person = rng.pick(&people).clone();
            let at = zone.at(date, 12, 0, 0)?;
            if OFFICE_PLANTS[next_plant % OFFICE_PLANTS.len()] == "overdraw" {
                // one day more than is available: what is posted, less what open requests reserve
                let asked = script
                    .key
                    .available_quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", &person)
                    + ONE;
                script.plant(
                    at,
                    "owner",
                    vec![
                        Line::quantity("LEAVE-ANNUAL", "LEAVE-DAY", -asked).for_party(&person),
                        Line::quantity("BND-ENTITLEMENT", "LEAVE-DAY", asked),
                    ],
                    "overdraw",
                    Outcome::refused(RULE_NO_NEGATIVE),
                )?;
            } else {
                // eight hours out, seven in
                script.plant(
                    at,
                    "owner",
                    vec![
                        quantity("BND-WORK", "HOUR", -8),
                        quantity("HOURS", "HOUR", 7).for_party(&person),
                    ],
                    "unbalanced",
                    Outcome::refused(RULE_BALANCES),
                )?;
            }
            next_plant += 1;
        }
        for (n, person) in people.iter().enumerate() {
            let hours = match on_leave.get(person).copied().unwrap_or(0) {
                leave if leave >= ONE => 0,
                leave if leave > 0 => 4 * ONE,
                // six to nine hours, by half hours
                _ => (12 + below(&mut rng, 7)) * ONE / 2,
            };
            if hours > 0 {
                script.record(
                    zone.at(date, 18, u32::try_from(n).unwrap_or(0), 0)?,
                    "owner",
                    vec![
                        Line::quantity("BND-WORK", "HOUR", -hours),
                        Line::quantity("HOURS", "HOUR", hours).for_party(person),
                    ],
                )?;
            }
        }
    }
    Ok(script.commands)
}
