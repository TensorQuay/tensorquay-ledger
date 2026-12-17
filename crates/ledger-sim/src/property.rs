//! The random driver (milestone M2, task 9, case KER-017): thousands of commands, valid and invalid, over the shop's
//! setup; the answer key predicts each outcome and the record after it; each command is written as `tql` arguments.
//! `run` gives the plan to a command-line program and compares, after every command, its exit code and rule, and the
//! whole record (what is posted, and what holds reserve) with the answer key.

use crate::answer::{AnswerKey, Line, Movement, ONE, Reason, Refusal};
use crate::replay::{Step, decimal, journal, setup_steps};
use crate::rng::Rng;
use crate::world::setup_of;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// What the answer key says a command will do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expect {
    Recorded,
    /// Refused by this rule (exit 2).
    Refused(&'static str),
    /// Invalid input (exit 4).
    Invalid,
}

/// One planned command: its arguments, its outcome, and the record the answer key expects after it.
#[derive(Debug, Clone)]
pub struct Planned {
    pub args: Vec<String>,
    pub expect: Expect,
    /// The answer key's digest of posted balances after this command.
    pub posted: String,
    /// The answer key's digest of what holds reserve after this command.
    pub pending: String,
}

/// A plan: the shop's setup, then the commands.
#[derive(Debug, Clone)]
pub struct Plan {
    pub setup: Vec<Step>,
    /// The posted record after the setup, before any command.
    pub opening_posted: String,
    pub steps: Vec<Planned>,
}

fn expect_of(outcome: Result<(), Refusal>) -> Expect {
    match outcome {
        Ok(()) => Expect::Recorded,
        Err(refusal) => match refusal.reason {
            Reason::BelowZero => Expect::Refused("account.no-negative"),
            Reason::Unbalanced => Expect::Refused("entry.balances"),
            Reason::HoldExceeded => Expect::Refused("hold.exceeded"),
            Reason::HoldResolved => Expect::Refused("hold.resolved-once"),
            Reason::ReversedOnce => Expect::Refused("event.reversed-once"),
            _ => Expect::Invalid,
        },
    }
}

const SKUS: [&str; 2] = ["SHOE-38-BLK", "SHOE-39-BLK"];
/// The ways shoes move in the shop: a receipt, a sale, a transfer each way, a sale from the warehouse.
const MOVES: [(&str, &str); 5] = [
    ("BND-SUPPLIERS", "LOC-BUGIS"),
    ("LOC-BUGIS", "BND-CUSTOMERS"),
    ("LOC-BUGIS", "LOC-WH"),
    ("LOC-WH", "LOC-BUGIS"),
    ("LOC-WH", "BND-CUSTOMERS"),
];

/// A move of shoes; now and then one that does not balance.
fn shoes(rng: &mut Rng, outward_only: bool) -> Movement {
    let (from, to) = loop {
        let pair = *rng.pick(&MOVES);
        if !outward_only || pair.0.starts_with("LOC-") {
            break pair;
        }
    };
    let sku = *rng.pick(&SKUS);
    let n = (1 + rng.below(4)) as i64 * ONE;
    let into = if rng.below(100) < 8 { n + ONE } else { n };
    Movement::new(vec![
        Line::quantity(from, sku, -n),
        Line::quantity(to, sku, into),
    ])
}

/// A sale for money: in cash, or on credit to the customer P-ALICE, or her payment.
fn money(rng: &mut Rng) -> Movement {
    let minor = (1 + rng.below(20)) as i64 * 500;
    match rng.below(3) {
        0 => Movement::new(vec![
            Line::money("CASH", "SGD", minor),
            Line::money("SALES", "SGD", -minor),
        ]),
        1 => Movement::new(vec![
            Line::money("RECEIVABLE", "SGD", minor).for_party("P-ALICE"),
            Line::money("SALES", "SGD", -minor),
        ]),
        _ => Movement::new(vec![
            Line::money("CASH", "SGD", minor),
            Line::money("RECEIVABLE", "SGD", -minor).for_party("P-ALICE"),
        ]),
    }
}

/// Plan `n` commands over the shop's setup with this seed.
pub fn plan(seed: u64, n: usize) -> Result<Plan, String> {
    let setup = setup_of("shop-tiny")?;
    let prefix = format!("prop-{seed}");
    let setup_calls = setup_steps(&setup, &prefix)?;
    let mut key = AnswerKey::new();
    for account in setup.accounts.iter().filter(|a| !a.allow_negative) {
        key.forbid_negative(&account.code);
    }
    for movement in &setup.opening {
        key.apply(movement)?;
    }
    let opening_posted = key.digest();
    let at = setup.zone.text(setup.zone.at(setup.first_day, 12, 0, 0)?);
    let mut rng = Rng::new(seed);
    let (mut posted, mut holds): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    let mut steps = Vec::with_capacity(n);
    for i in 0..n {
        let name = format!("{prefix}-c{i:05}");
        let roll = rng.below(100);
        let (args, outcome) = if roll < 35 {
            let movement = shoes(&mut rng, false);
            let outcome = key.apply_named(&name, &movement);
            if outcome.is_ok() {
                posted.push(name.clone());
            }
            (journal(&movement, &at, &name)?, outcome)
        } else if roll < 45 {
            let movement = money(&mut rng);
            let outcome = key.apply_named(&name, &movement);
            if outcome.is_ok() {
                posted.push(name.clone());
            }
            (journal(&movement, &at, &name)?, outcome)
        } else if roll < 60 {
            let movement = shoes(&mut rng, true);
            let outcome = key.place_hold(&name, &movement);
            if outcome.is_ok() {
                holds.push(name.clone());
            }
            let mut args = journal(&movement, &at, &name)?;
            args.insert(2, "--pending".into());
            (args, outcome)
        } else if roll < 70 {
            let target = target(&mut rng, &holds, &posted, &name);
            let part = if rng.below(2) == 0 {
                None
            } else {
                Some((1 + rng.below(4)) as i64 * ONE)
            };
            let outcome = key.post_hold_named(&target, part, &name);
            if outcome.is_ok() {
                posted.push(name.clone());
            }
            let mut args = vec!["hold".into(), "post".into(), "--hold".into(), target];
            if let Some(part) = part {
                args.extend(["--quantity".into(), decimal(part)]);
            }
            args.extend(["--key".into(), name.clone()]);
            (args, outcome)
        } else if roll < 80 {
            let target = target(&mut rng, &holds, &posted, &name);
            let outcome = key.void_hold(&target);
            (
                vec![
                    "hold".into(),
                    "void".into(),
                    "--hold".into(),
                    target,
                    "--key".into(),
                    name.clone(),
                ],
                outcome,
            )
        } else {
            let target = target(&mut rng, &posted, &holds, &name);
            let outcome = key.reverse(&target, &name);
            if outcome.is_ok() {
                posted.push(name.clone());
            }
            (
                vec![
                    "event".into(),
                    "reverse".into(),
                    "--event".into(),
                    target,
                    "--key".into(),
                    name.clone(),
                ],
                outcome,
            )
        };
        steps.push(Planned {
            args,
            expect: expect_of(outcome),
            posted: key.digest(),
            pending: key.pending_digest(),
        });
    }
    Ok(Plan {
        setup: setup_calls,
        opening_posted,
        steps,
    })
}

/// Mostly one of `usual`; now and then one of `other`, or a name nobody used.
fn target(rng: &mut Rng, usual: &[String], other: &[String], name: &str) -> String {
    let roll = rng.below(100);
    if roll < 80 && !usual.is_empty() {
        rng.pick(usual).clone()
    } else if roll < 95 && !other.is_empty() {
        rng.pick(other).clone()
    } else {
        format!("{name}-nobody")
    }
}

/// What a run found.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub commands_run: usize,
    pub problems: Vec<String>,
}

impl Report {
    pub fn passed(&self) -> bool {
        self.problems.is_empty() && self.commands_run > 0
    }

    pub fn to_text(&self) -> String {
        let mut text = format!(
            "property: {} commands run, the record compared after each\n",
            self.commands_run
        );
        for problem in self.problems.iter().take(20) {
            text.push_str(&format!("PROBLEM {problem}\n"));
        }
        if self.problems.len() > 20 {
            text.push_str(&format!("... and {} more\n", self.problems.len() - 20));
        }
        text.push_str(if self.passed() {
            "property: PASSED\n"
        } else {
            "property: FAILED\n"
        });
        text
    }
}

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

/// A digest as balances: "account kind item-or-currency party" to amount.
fn digest_map(digest: &str) -> BTreeMap<String, i64> {
    digest
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            Some((fields[..4].join(" "), fields.get(4)?.parse().ok()?))
        })
        .collect()
}

/// Balances by "account kind item-or-currency party".
type Balances = BTreeMap<String, i64>;

/// The record as the program shows it: what is posted, and what holds reserve; zeros left out.
fn record(program: &Path, env: &[(String, String)]) -> Result<(Balances, Balances), String> {
    let (code, envelope) = call(program, &["balance".into(), "list".into()], env)?;
    if code != 0 {
        return Err(format!("balance list left with {code}"));
    }
    let rows = envelope["result"]["balances"]
        .as_array()
        .ok_or("the answer has no balances")?;
    let (mut posted, mut pending) = (BTreeMap::new(), BTreeMap::new());
    for row in rows {
        let account = row["account"].as_str().unwrap_or("?");
        let party = row["party"].as_str().unwrap_or("-");
        let (name, amount, reserved) = match (row["sku"].as_str(), row["currency"].as_str()) {
            (Some(sku), _) => (
                format!("{account} quantity {sku} {party}"),
                ten_thousandths(row["quantity"].as_str().unwrap_or("0"))?,
                ten_thousandths(row["pending_out"].as_str().unwrap_or("0"))?,
            ),
            (None, Some(currency)) => (
                format!("{account} money {currency} {party}"),
                row["amount_minor"].as_i64().unwrap_or(0),
                row["pending_out_minor"].as_i64().unwrap_or(0),
            ),
            _ => {
                return Err(format!(
                    "a balance of {account} holds neither an item nor a currency"
                ));
            }
        };
        if amount != 0 {
            posted.insert(name.clone(), amount);
        }
        if reserved != 0 {
            pending.insert(name, reserved);
        }
    }
    Ok((posted, pending))
}

fn ten_thousandths(text: &str) -> Result<i64, String> {
    let (negative, digits) = text
        .strip_prefix('-')
        .map_or((false, text), |rest| (true, rest));
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let value: i64 = format!("{whole}{part:0<4}")
        .parse()
        .map_err(|_| format!("{text:?} is not a quantity"))?;
    Ok(if negative { -value } else { value })
}

/// Give the plan to a program and compare, after every command, its outcome and the whole record.
pub fn run(plan: &Plan, program: &Path, env: &[(String, String)]) -> Report {
    let mut report = Report::default();
    for step in &plan.setup {
        match call(program, &step.args, env) {
            Ok((0, _)) => {}
            Ok((code, envelope)) => {
                report.problems.push(format!(
                    "the setup {:?} left with {code}: {}",
                    step.args, envelope["error"]["message"]
                ));
                return report;
            }
            Err(problem) => {
                report.problems.push(problem);
                return report;
            }
        }
    }
    for (index, step) in plan.steps.iter().enumerate() {
        let label = format!("#{} {}", index + 1, step.args.join(" "));
        let (code, envelope) = match call(program, &step.args, env) {
            Ok(answer) => answer,
            Err(problem) => {
                report.problems.push(format!("{label}: {problem}"));
                return report;
            }
        };
        report.commands_run += 1;
        let rule = envelope["error"]["rule"]["id"].as_str().unwrap_or("");
        let agrees = match &step.expect {
            Expect::Recorded => code == 0,
            Expect::Refused(expected) => code == 2 && rule == *expected,
            Expect::Invalid => code == 4,
        };
        if !agrees {
            report.problems.push(format!(
                "{label}: the answer key expects {:?}, the program left with {code} ({rule}): {}",
                step.expect, envelope["error"]["message"]
            ));
        }
        match record(program, env) {
            Ok((posted, pending)) => {
                if posted != digest_map(&step.posted) {
                    report.problems.push(format!(
                        "{label}: the posted record differs from the answer key"
                    ));
                }
                if pending != digest_map(&step.pending) {
                    report.problems.push(format!(
                        "{label}: what holds reserve differs from the answer key"
                    ));
                }
            }
            Err(problem) => report
                .problems
                .push(format!("{label}: the record could not be read: {problem}")),
        }
        if report.problems.len() > 50 {
            break;
        }
    }
    report
}
