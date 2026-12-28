//! The replay (milestone M1, task 8): a world written as `tql` commands, run through a command-line program, and the
//! record it leaves compared with the answer key.
//!
//! The setup goes first, through the same commands as everything else: each account, each item with its variants,
//! then the opening movements. Then every command of the world, in order. Each step's exit code must be the one its
//! outcome calls for: 0 when the answer key records it, 2 with the same rule when it refuses it. A step the program
//! finds invalid (exit 4) means the simulator wrote a command the service does not accept (case SIM-006). At the end
//! `balance list` must show exactly the balances of the answer key at the end of the last day.
//!
//! What the commands cannot give yet is said in the report, never dropped without a word. Parties are given since M2:
//! each is added in the setup, and a line names its party. The units of organisation and the unit of each location
//! are given since M3, task 8: the tree first, then the accounts, each location with its unit.

use crate::answer::{Line, Movement};
use crate::calendar::{Date, Zone};
use crate::world::{AccountKind, Command, Outcome, World};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// One call of the program.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub args: Vec<String>,
    pub expect: Outcome,
    /// The value the reply must give (M5: a `calculation post`, against the answer key's own working).
    pub value: Option<String>,
    /// The business day of a command; none for the set-up (M6, task 6: every day end is compared).
    pub day: Option<Date>,
    /// Whose credential it is sent with (M8, task 10a); the replay's own where nobody is named.
    pub actor: Option<String>,
    /// For the step that makes somebody's credential: whose. The reply's secret is kept for their steps, in memory only.
    pub makes_key_of: Option<String>,
}

/// A step of the set-up, to be recorded.
fn recorded(args: Vec<String>) -> Step {
    Step {
        args,
        expect: Outcome::Recorded,
        value: None,
        day: None,
        actor: None,
        makes_key_of: None,
    }
}

/// An input's flag as `tql` names it: `effective_at` is `--effective-at`.
fn flag(name: &str) -> String {
    format!("--{}", name.replace('_', "-"))
}

/// A quantity in ten-thousandths, written as the shortest exact decimal: -20000 is "-2", 15000 is "1.5".
pub fn decimal(ten_thousandths: i64) -> String {
    let sign = if ten_thousandths < 0 { "-" } else { "" };
    let magnitude = ten_thousandths.unsigned_abs();
    let (whole, part) = (magnitude / 10_000, magnitude % 10_000);
    if part == 0 {
        return format!("{sign}{whole}");
    }
    let places = format!("{part:04}");
    format!("{sign}{whole}.{}", places.trim_end_matches('0'))
}

/// A decimal as the service writes it ("-5.0000"), in ten-thousandths.
pub(crate) fn ten_thousandths(text: &str) -> Result<i64, String> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    if part.len() > 4
        || whole.is_empty()
        || !whole
            .chars()
            .chain(part.chars())
            .all(|c| c.is_ascii_digit())
    {
        return Err(format!("{text:?} is not a quantity with up to four places"));
    }
    let value: i64 = format!("{whole}{part:0<4}")
        .parse()
        .map_err(|_| format!("{text:?} is too large"))?;
    Ok(if negative { -value } else { value })
}

/// The flags of one line of a journal.
fn line_flag(line: &Line) -> Result<String, String> {
    let mut flag = match (line.item(), line.currency()) {
        (Some(item), _) => format!(
            "account={},sku={item},quantity={}",
            line.account(),
            decimal(line.amount())
        ),
        (None, Some(currency)) => {
            format!(
                "account={},amount_minor={},currency={currency}",
                line.account(),
                line.amount()
            )
        }
        (None, None) => {
            return Err(format!(
                "a line of {} holds neither an item nor a currency",
                line.account()
            ));
        }
    };
    // the party the line is kept under: who owes, whose leave (M2)
    if let Some(party) = line.party() {
        flag.push_str(&format!(",party={party}"));
    }
    Ok(flag)
}

/// `journal post` for a movement at a moment, with a key.
pub fn journal(movement: &Movement, at: &str, key: &str) -> Result<Vec<String>, String> {
    let quantities = movement
        .lines()
        .iter()
        .filter(|line| line.item().is_some())
        .count();
    let kind = match quantities {
        0 => "money",
        n if n == movement.lines().len() => "quantity",
        _ => {
            return Err(format!(
                "the movement {key} mixes quantities and money, and an entry holds one of them"
            ));
        }
    };
    let mut args: Vec<String> = ["journal", "post", "--kind", kind, "--effective-at", at]
        .map(String::from)
        .to_vec();
    for line in movement.lines() {
        args.push("--line".into());
        args.push(line_flag(line)?);
    }
    args.extend(["--key".to_string(), key.to_string()]);
    Ok(args)
}

/// The fields of a record a world writes short, `SKU:4:23.50`, by command and input (M8, tasks 4 and 5a): `tql` takes
/// a record in its long form only, `sku=SKU,quantity=4,unit_cost=23.50`, so the replay writes it so, under the flag
/// `tql` gives the input (a sale's payments are `--payment`). The world keeps its own reading.
/// The fields of a line given back or taken in exchange: a sale's line's (M8, task 5c).
const SOLD: &[&str] = &["sku", "quantity", "unit_price", "tax_code"];

const RECORDS: [(&str, &str, &str, &[&str]); 10] = [
    // M8, task 10a: what a transfer moves
    ("stock.move", "line", "line", &["sku", "quantity"]),
    (
        "stock.receive",
        "line",
        "line",
        &["sku", "quantity", "unit_cost"],
    ),
    ("stockcount.record", "line", "line", &["sku", "counted"]),
    (
        "sale.record",
        "line",
        "line",
        &["sku", "quantity", "unit_price", "tax_code"],
    ),
    ("sale.record", "pay", "payment", &["method", "amount"]),
    // M8, task 5c: a refund's lines and payments; an exchange's returns, new lines and its one payment (signed)
    ("refund.record", "line", "line", SOLD),
    ("refund.record", "pay", "payment", &["method", "amount"]),
    ("exchange.record", "return", "return", &["sku", "quantity"]),
    ("exchange.record", "line", "line", SOLD),
    ("exchange.record", "pay", "payment", &["method", "amount"]),
];

/// The commands that take effect at the world's time when they give none of their own (M8, task 5c): replayed later,
/// a sale takes its own day's rate, and an exchange's new sale too.
const DATED: [&str; 3] = ["sale.record", "refund.record", "exchange.record"];

/// The flag of an input as `tql` takes it: a record's own, anything else the world's name.
fn flag_of(command: &str, name: &str) -> String {
    RECORDS
        .iter()
        .find(|(c, n, _, _)| *c == command && *n == name)
        .map_or_else(|| flag(name), |(_, _, to, _)| flag(to))
}

/// An input's value as `tql` takes it: a record in its long form, anything else as the world wrote it.
fn long_form(command: &str, name: &str, value: &str) -> Result<String, String> {
    let Some((_, _, _, fields)) = RECORDS
        .iter()
        .find(|(c, n, _, _)| *c == command && *n == name)
    else {
        return Ok(value.to_string());
    };
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() != fields.len() {
        return Err(format!(
            "{command}: the line {value:?} has not the fields {}",
            fields.join(":")
        ));
    }
    Ok(fields
        .iter()
        .zip(parts)
        .map(|(field, part)| format!("{field}={part}"))
        .collect::<Vec<_>>()
        .join(","))
}

/// The arguments of one command of a world.
pub fn command_args(command: &Command, zone: &Zone) -> Result<Vec<String>, String> {
    if command.name == "journal.post" {
        let mut args = journal(&command.movement, &zone.text(command.at), &command.key)?;
        // a hold (M6, task 7): the journal kept apart until it is posted or voided
        if command
            .inputs
            .iter()
            .any(|(name, value)| name == "pending" && value == "true")
        {
            let at = args.len() - 2;
            args.insert(at, "--pending".to_string());
        }
        return Ok(args);
    }
    // a command of M5 (calculation.post, party.update, calculation.recheck): its name's words, then its inputs
    if command.inputs.is_empty() && command.movement.lines().is_empty() {
        return Err(format!("{} has no inputs", command.name));
    }
    let mut args: Vec<String> = command.name.split('.').map(String::from).collect();
    for (name, value) in &command.inputs {
        args.extend([
            flag_of(&command.name, name),
            long_form(&command.name, name, value)?,
        ]);
    }
    // a posted hold and a reversal take effect at the world's time, not at the service's clock (M7, task 5d)
    let own_time = command
        .inputs
        .iter()
        .any(|(name, _)| name == "effective_at");
    if matches!(command.name.as_str(), "hold.post" | "event.reverse")
        || (DATED.contains(&command.name.as_str()) && !own_time)
    {
        args.extend([flag("effective_at"), zone.text(command.at)]);
    }
    args.extend(["--key".to_string(), command.key.clone()]);
    Ok(args)
}

/// Every call of the replay, in order: the setup, the openings, then the world's commands.
pub fn steps(world: &World) -> Result<Vec<Step>, String> {
    let setup = world.setup();
    let prefix = format!("{}-{}", setup.profile, world.seed());
    let mut steps = setup_steps(setup, &prefix)?;
    steps.extend(people_steps(world, &prefix));
    steps.extend(approver_steps(world, &prefix));
    for command in world.commands() {
        let mut args = command_args(command, &setup.zone)?;
        if world.has_people() {
            // people sell now: a sale of an earlier day by staff would wait for approval, rightly
            if let Some(at) = args.iter().position(|arg| *arg == flag("effective_at")) {
                args.drain(at..at + 2);
            }
        }
        steps.push(Step {
            args,
            expect: command.expect.clone(),
            value: command.value.clone(),
            day: Some(setup.zone.date_of(command.at)),
            actor: (world.has_people() && command.actor != "owner").then(|| command.actor.clone()),
            makes_key_of: None,
        });
    }
    Ok(steps)
}

/// Where a rule holds what the owner asks, somebody else who may approve it: an owner alone isn't held (M8, task 11). They do nothing, so
/// the world's books are what they were.
fn approver_steps(world: &World, prefix: &str) -> Vec<Step> {
    if world.has_people() || world.setup().rules.is_empty() {
        return Vec::new();
    }
    [
        format!("actor add --code approver --kind person --key {prefix}-setup-actor-approver"),
        format!("role grant --actor approver --role manager --units ROOT --key {prefix}-setup-role-approver"),
    ]
    .into_iter()
    .map(|line| recorded(line.split(' ').map(String::from).collect()))
    .collect()
}

/// The people of a world (M8, task 10a): each made by the owner, given their role at their units, and a credential of their own.
fn people_steps(world: &World, prefix: &str) -> Vec<Step> {
    let words = |line: String| line.split(' ').map(String::from).collect::<Vec<_>>();
    let mut steps = Vec::new();
    for (code, role, units) in world.people() {
        steps.push(recorded(words(format!(
            "actor add --code {code} --kind person --key {prefix}-setup-actor-{code}"
        ))));
        steps.push(recorded(words(format!(
            "role grant --actor {code} --role {role} --units {} --key {prefix}-setup-role-{code}",
            units.join(",")
        ))));
        steps.push(Step {
            makes_key_of: Some((*code).to_string()),
            ..recorded(words(format!(
                "credential issue --actor {code} --label {code} --key {prefix}-setup-key-{code}"
            )))
        });
    }
    steps
}

/// The setup of a world as calls: each account, each item with its variants, each party, then the opening movements,
/// every key beginning with `prefix`.
pub fn setup_steps(setup: &crate::world::Setup, prefix: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    // the organisation tree first, each unit under its parent (M3, task 8); the root comes with the business
    for unit in setup.units.iter().filter(|unit| unit.parent.is_some()) {
        let mut args: Vec<String> = ["unit", "add", "--code", &unit.code, "--name", &unit.code]
            .map(String::from)
            .to_vec();
        if let Some(parent) = &unit.parent {
            args.extend(["--under".to_string(), parent.clone()]);
        }
        args.extend([
            "--key".to_string(),
            format!("{prefix}-setup-unit-{}", unit.code),
        ]);
        steps.push(recorded(args));
    }
    // M5: the business's own fields, before the records that carry them
    for field in &setup.fields {
        let mut args: Vec<String> = [
            "field",
            "add",
            "--record-type",
            &field.record_type,
            "--name",
            &field.name,
            "--data-type",
            &field.data_type,
        ]
        .map(String::from)
        .to_vec();
        if !field.choices.is_empty() {
            args.extend(["--allowed-values".to_string(), field.choices.join(",")]);
        }
        for (name, value) in [
            ("default", &field.default),
            ("field_class", &field.class),
            ("time_kind", &field.time_kind),
        ] {
            if let Some(value) = value {
                args.extend([flag(name), value.clone()]);
            }
        }
        args.extend([
            "--key".to_string(),
            format!("{prefix}-setup-field-{}-{}", field.record_type, field.name),
        ]);
        steps.push(recorded(args));
    }
    // M8, task 10a: a shop with people stands on its packs. They bring the accounts of money and the edges; the places are its own
    let on_packs = setup.profile == "shop-branches";
    for account in &setup.accounts {
        if on_packs {
            if let Some(unit) = account.unit.as_deref() {
                let kind = match account.code.as_str() {
                    "LOC-STORE" => "stockroom",
                    "LOC-TRANSIT" => "in-transit",
                    _ => "shop",
                };
                let line = format!(
                    "location add --code {0} --name {0} --kind {kind} --unit {unit} --key {prefix}-setup-{0}",
                    account.code
                );
                steps.push(recorded(line.split(' ').map(String::from).collect()));
            }
            continue;
        }
        let kind = match account.kind {
            AccountKind::Quantity => "quantity",
            AccountKind::Money => "money",
            AccountKind::Boundary => "boundary",
        };
        let mut args: Vec<String> = [
            "account",
            "add",
            "--code",
            &account.code,
            "--name",
            &account.code,
            "--kind",
            kind,
        ]
        .map(String::from)
        .to_vec();
        if let Some(currency) = &account.currency {
            args.extend(["--currency".to_string(), currency.clone()]);
        }
        // a location is run by its unit
        if let Some(unit) = &account.unit {
            args.extend(["--unit".to_string(), unit.clone()]);
        }
        args.extend([
            "--allow-negative".to_string(),
            account.allow_negative.to_string(),
            "--key".to_string(),
            format!("{prefix}-setup-{}", account.code),
        ]);
        steps.push(recorded(args));
    }
    for item in &setup.items {
        let mut args: Vec<String> = [
            "item", "add", "--code", &item.code, "--name", &item.code, "--kind", &item.kind,
        ]
        .map(String::from)
        .to_vec();
        // an item with no variant is counted as itself
        let variants = if item.variants.is_empty() {
            vec![item.code.clone()]
        } else {
            item.variants.clone()
        };
        for sku in variants {
            args.extend(["--variant".to_string(), format!("sku={sku}")]);
        }
        for (name, value) in &item.values {
            args.extend([flag(name), value.clone()]);
        }
        args.extend(["--key".to_string(), format!("{prefix}-setup-{}", item.code)]);
        steps.push(recorded(args));
    }
    for party in &setup.parties {
        // the world gives a party's role, not its kind: a supplier is taken to be an organisation, anyone else a person
        let kind = if party.role == "supplier" {
            "organisation"
        } else {
            "person"
        };
        let mut args: Vec<String> = [
            "party",
            "add",
            "--code",
            &party.code,
            "--kind",
            kind,
            "--name",
            &party.code,
            "--roles",
            &party.role,
        ]
        .map(String::from)
        .to_vec();
        // M5: its values of the business's fields, and in force from 1 January of the world's first year, so that no
        // part of a year a calculation takes lacks a version, whatever day the replay runs
        for (name, value) in &party.facts {
            if setup
                .fields
                .iter()
                .any(|f| f.record_type == "party" && &f.name == name)
            {
                args.extend([flag(name), value.clone()]);
            }
        }
        if !setup.fields.is_empty() {
            let new_year = crate::calendar::Date::new(setup.first_day.year(), 1, 1)?;
            args.extend([
                "--effective-at".to_string(),
                setup.zone.text(setup.zone.at(new_year, 0, 0, 0)?),
            ]);
        }
        args.extend([
            "--key".to_string(),
            format!("{prefix}-setup-{}", party.code),
        ]);
        steps.push(recorded(args));
    }
    // M5: rate tables and their rows, calculations, rules
    let named = |list: &[(String, String)]| {
        list.iter()
            .map(|(name, value)| format!("{name}:{value}"))
            .collect::<Vec<_>>()
            .join(";")
    };
    for table in &setup.tables {
        steps.push(recorded(vec![
            "ratetable".into(),
            "define".into(),
            "--code".into(),
            table.code.clone(),
            "--name".into(),
            table.name.clone(),
            "--keys".into(),
            named(&table.keys),
            "--values".into(),
            named(&table.values),
            "--key".into(),
            format!("{prefix}-setup-table-{}", table.code),
        ]));
        for (number, row) in table.rows.iter().enumerate() {
            steps.push(recorded(vec![
                "raterow".into(),
                "set".into(),
                "--table".into(),
                table.code.clone(),
                "--keys".into(),
                named(&row.keys),
                "--values".into(),
                named(&row.values),
                "--valid-from".into(),
                row.valid_from.to_string(),
                "--key".into(),
                format!("{prefix}-setup-row-{}-{}", table.code, number + 1),
            ]));
        }
    }
    for calculation in &setup.calculations {
        steps.push(recorded(vec![
            "calculation".into(),
            "define".into(),
            "--code".into(),
            calculation.code.clone(),
            "--formula".into(),
            calculation.formula.clone(),
            "--record-type".into(),
            "party".into(),
            "--fields".into(),
            calculation.fields.join(","),
            "--tables".into(),
            calculation.tables.join(","),
            "--period".into(),
            "year".into(),
            "--output-scale".into(),
            calculation.scale.to_string(),
            "--on-input-change".into(),
            calculation.policy.clone(),
            "--valid-from".into(),
            calculation.valid_from.to_string(),
            "--key".into(),
            format!("{prefix}-setup-calculation-{}", calculation.code),
        ]));
    }
    for rule in &setup.rules {
        let mut args: Vec<String> = vec![
            "rule".into(),
            "set".into(),
            "--code".into(),
            rule.code.clone(),
            "--applies-to".into(),
            rule.applies_to.clone(),
            "--effect".into(),
            rule.effect.clone(),
            "--condition".into(),
            rule.condition.clone(),
            "--currency".into(),
            rule.currency.clone(),
        ];
        if let Some(from) = rule.valid_from {
            args.extend(["--valid-from".to_string(), from.to_string()]);
        }
        if let Some(to) = rule.valid_to {
            args.extend(["--valid-to".to_string(), to.to_string()]);
        }
        args.extend([
            "--key".to_string(),
            format!("{prefix}-setup-rule-{}", rule.code),
        ]);
        steps.push(recorded(args));
    }
    let before = setup
        .zone
        .text(setup.zone.at(setup.first_day.plus(-1), 0, 0, 0)?);
    for (number, movement) in setup.opening.iter().enumerate() {
        let args = journal(
            movement,
            &before,
            &format!("{prefix}-opening-{}", number + 1),
        )?;
        steps.push(recorded(args));
    }
    Ok(steps)
}

/// What a replay found.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub steps_run: usize,
    pub balances_compared: usize,
    /// How many day ends were compared with the record (M6, task 6).
    pub day_ends_compared: usize,
    /// The run found the world already recorded (its first answer a replay), so only the last day end was compared.
    pub resumed: bool,
    pub problems: Vec<String>,
    pub not_in_m1: Vec<String>,
}

impl Report {
    /// Every outcome and the whole record agree with the answer key.
    pub fn passed(&self) -> bool {
        self.problems.is_empty() && self.steps_run > 0
    }

    pub fn to_text(&self) -> String {
        let mut text = format!(
            "replay: {} steps run; {} balances compared with the answer key, at {} day end{}\n",
            self.steps_run,
            self.balances_compared,
            self.day_ends_compared,
            if self.day_ends_compared == 1 { "" } else { "s" }
        );
        if self.resumed {
            text.push_str("resumed over a record that holds the world already: only the last day end compared\n");
        }
        for what in &self.not_in_m1 {
            text.push_str(&format!("not given in M1: {what}\n"));
        }
        for problem in &self.problems {
            text.push_str(&format!("PROBLEM {problem}\n"));
        }
        text.push_str(if self.passed() {
            "replay: PASSED\n"
        } else {
            "replay: FAILED\n"
        });
        text
    }
}

/// The program's answer to one call: its exit code and its envelope.
fn call(program: &Path, args: &[String], env: &[(String, String)]) -> Result<(i32, Value), String> {
    let out = std::process::Command::new(program)
        .args(args)
        .envs(env.iter().cloned())
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|problem| format!("the program {} cannot be run: {problem}", program.display()))?;
    let code = out
        .status
        .code()
        .ok_or("the program was stopped by a signal")?;
    let text = String::from_utf8_lossy(&out.stdout);
    let envelope = serde_json::from_str(text.trim())
        .map_err(|_| format!("its answer is not one envelope: {text:?}"))?;
    Ok((code, envelope))
}

/// Run a world through a program and compare what it records with the answer key.
pub fn replay(world: &World, program: &Path, env: &[(String, String)]) -> Report {
    let mut report = Report::default();
    let steps = match steps(world) {
        Ok(steps) => steps,
        Err(problem) => {
            report.problems.push(format!(
                "the world cannot be written as commands of M1: {problem}"
            ));
            return report;
        }
    };
    // every day end, in order, compared once the day is over (M6, task 6). A run over a record that already holds the
    // world (its first answer a replay: a run resumed after a stop) is past every day end but the last, so only the
    // last is compared, as before M6.
    let mut ends = world.day_ends().iter().peekable();
    let mut differed = false;
    let mut resumed = None;
    // each person's credential, as the service gave it (M8, task 10a)
    let mut keys: BTreeMap<String, String> = BTreeMap::new();
    for step in &steps {
        if let Some(day) = step.day {
            while let Some(end) = ends.next_if(|end| end.date < day) {
                if !differed && resumed == Some(false) {
                    differed = !compare_day_end(&mut report, end, program, env);
                }
            }
        }
        let label = step
            .args
            .iter()
            .skip_while(|arg| *arg != "--key")
            .nth(1)
            .cloned()
            .unwrap_or_default();
        let mut own = env.to_vec();
        if let Some(actor) = &step.actor {
            let Some(key) = keys.get(actor) else {
                report.problems.push(format!(
                    "{label}: {actor} has no credential of their own: the set-up gave none"
                ));
                continue;
            };
            own.push(("LEDGER_CREDENTIAL".into(), key.clone()));
        }
        let (code, envelope) = match call(program, &step.args, &own) {
            Ok(answer) => answer,
            Err(problem) => {
                report.problems.push(format!("{label}: {problem}"));
                if problem.contains("cannot be run") {
                    return report;
                }
                continue;
            }
        };
        report.steps_run += 1;
        if let Some(actor) = &step.makes_key_of
            && let Some(key) = envelope["result"]["credential"].as_str()
        {
            keys.insert(actor.clone(), key.to_string());
        }
        if resumed.is_none() {
            resumed = Some(envelope["replayed"] == true);
            report.resumed = resumed == Some(true);
        }
        let message = envelope["error"]["message"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let rule = envelope["error"]["rule"]["id"]
            .as_str()
            .unwrap_or("")
            .to_string();
        match (&step.expect, code) {
            (_, 4) => report.problems.push(format!("SIM-006: the program found {label} invalid: {message}")),
            (Outcome::Recorded, 0) => {}
            (Outcome::Recorded, code) => report
                .problems
                .push(format!("{label}: the answer key records it, the program left with {code}: {message}")),
            (Outcome::Refused { rule: expected }, 2) if *expected == rule => {}
            // refused for who asks (M8, task 10a)
            (Outcome::Refused { rule: expected }, 5)
                if *expected == rule && step.actor.is_some() => {}
            (Outcome::Refused { rule: expected }, code) => report.problems.push(format!(
                "{label}: the answer key refuses it by {expected}, the program left with {code} ({rule}): {message}"
            )),
            // M5: held for approval by the rule the answer key names
            (Outcome::Held { rule: expected }, 3) if *expected == rule => {}
            (Outcome::Held { rule: expected }, code) => report.problems.push(format!(
                "{label}: the answer key holds it by {expected}, the program left with {code} ({rule}): {message}"
            )),
        }
        // M5: a calculation's value, against the answer key's own working (CAL-003)
        if let Some(want) = &step.value {
            let got = envelope["result"]["value"].as_str().unwrap_or("nothing");
            if got != want {
                report.problems.push(format!(
                    "{label}: the answer key works out {want}, the service {got}"
                ));
            }
        }
    }
    if world.day_ends().is_empty() {
        report.problems.push("the world has no day".into());
        return report;
    }
    let remaining: Vec<_> = ends.collect();
    for (n, end) in remaining.iter().enumerate() {
        let last = n + 1 == remaining.len();
        if !differed && (last || resumed == Some(false)) {
            differed = !compare_day_end(&mut report, end, program, env);
        }
    }
    report
}

/// One day end against the record: whether they agree. A difference names the day, the balance and both figures. The
/// count of balances compared is the last day's.
fn compare_day_end(
    report: &mut Report,
    end: &crate::world::DayEnd,
    program: &Path,
    env: &[(String, String)],
) -> bool {
    let expected = digest_map(&end.key.digest());
    let record =
        match call(program, &["balance".into(), "list".into()], env).and_then(|(code, envelope)| {
            if code != 0 {
                return Err(format!("balance list left with {code}"));
            }
            record_map(&envelope)
        }) {
            Ok(record) => record,
            Err(problem) => {
                report.problems.push(format!(
                    "day {}: the record could not be read: {problem}",
                    end.date
                ));
                return false;
            }
        };
    report.day_ends_compared += 1;
    let mut names: Vec<&String> = expected.keys().chain(record.keys()).collect();
    names.sort();
    names.dedup();
    report.balances_compared = names.len();
    let mut agree = true;
    for name in names {
        match (expected.get(name), record.get(name)) {
            (Some(want), Some(got)) if want == got => {}
            (want, got) => {
                agree = false;
                report.problems.push(format!(
                    "day {}: {name}: the answer key holds {}, the record {}",
                    end.date,
                    want.map_or("nothing".into(), i64::to_string),
                    got.map_or("nothing".into(), i64::to_string)
                ));
            }
        }
    }
    agree
}

/// The answer key's digest as balances: "account kind item-or-currency party" to amount.
fn digest_map(digest: &str) -> BTreeMap<String, i64> {
    digest
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let amount = fields.get(4)?.parse().ok()?;
            Some((fields[..4].join(" "), amount))
        })
        .collect()
}

/// The balances of a `balance list` envelope, in the same form; zeros left out, as the answer key leaves them out.
pub(crate) fn record_map(envelope: &Value) -> Result<BTreeMap<String, i64>, String> {
    let rows = envelope["result"]["balances"]
        .as_array()
        .ok_or("the answer has no balances")?;
    let mut record = BTreeMap::new();
    for row in rows {
        let party = row["party"].as_str().unwrap_or("-");
        let account = row["account"]
            .as_str()
            .ok_or("a balance without its account")?;
        let (name, amount) = match (row["sku"].as_str(), row["currency"].as_str()) {
            (Some(sku), _) => {
                let quantity = row["quantity"]
                    .as_str()
                    .ok_or("a quantity balance without its quantity")?;
                (
                    format!("{account} quantity {sku} {party}"),
                    ten_thousandths(quantity)?,
                )
            }
            (None, Some(currency)) => {
                let amount = row["amount_minor"]
                    .as_i64()
                    .ok_or("a money balance without its amount")?;
                (format!("{account} money {currency} {party}"), amount)
            }
            _ => {
                return Err(format!(
                    "a balance of {account} holds neither an item nor a currency"
                ));
            }
        };
        if amount != 0 {
            record.insert(name, amount);
        }
    }
    Ok(record)
}

/// A word as a shell reads it back (M4, task 9): plain when it is only letters, digits and `-_.,:=/+@%`, else in single
/// quotes, each `'` written `'\''`.
pub fn shell_word(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.,:=/+@%".contains(c));
    if plain {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// The file of a world for `tql apply -f` (M4, task 9): a heading naming the world, then every step of the replay, the
/// setup first, as `steps_file` writes them.
pub fn tql_file(world: &World) -> Result<String, String> {
    let days = world.days();
    let heading = format!(
        "# {}, seed {}, {days} day{}: the setup, then every command, for tql apply -f (ledger-sim tql-file)",
        world.setup().profile,
        world.seed(),
        if days == 1 { "" } else { "s" }
    );
    Ok(steps_file(&heading, &steps(world)?))
}

/// Steps as lines of a file, after a heading (M4, task 9): one step a line, each word quoted by `shell_word`; a step
/// the answer key refuses comes after the comment `# expect: refused by <rule>`.
pub fn steps_file(heading: &str, steps: &[Step]) -> String {
    let mut text = format!("{heading}\n");
    for step in steps {
        if let Outcome::Held { rule } = &step.expect {
            text.push_str(&format!("# expect: held by {rule}\n"));
        }
        if let Outcome::Refused { rule } = &step.expect {
            text.push_str(&format!("# expect: refused by {rule}\n"));
        }
        let words: Vec<String> = step.args.iter().map(|word| shell_word(word)).collect();
        text.push_str(&words.join(" "));
        text.push('\n');
    }
    text
}
