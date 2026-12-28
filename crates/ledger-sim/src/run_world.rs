//! A world of years through the service (M8, task 10a; design `m8-shop-track.md`, section 3.4): `ledger-sim run-world`.
//!
//! A day is made ([`Busy::next_day`]), sent over the load client's connection, one command at a time in the world's order, as
//! the average cost hangs on the order; then what the service holds is compared with the world's own books, and the day is
//! forgotten. At each day's end:
//! - **every balance,** each variant at each place and each money account (`balance.list`);
//! - **what the day moved,** each money account and each variant, in and out apart, by the reports' own question
//!   (`report.query`): a sum that is right at the end and was booked on another day is found on the evening of its day.
//!
//! And at the end of a run every day once more, month by month, for the money: what was booked later on a day gone by.
//!
//! The first day that differs ends the run and names what differs, with both amounts.
//!
//! **It can be stopped and gone on with.** A state file keeps the world (its version, seed and size) and the days compared. The
//! days before are made again and not sent; the first commands sent again have their keys, so none is recorded twice. A run
//! that has nothing left to do compares the last day again: "it agrees" is never said of nothing.
//!
//! What it does not look at: papers, the words and figures of an answer, warnings, tasks, holds. The other worlds do.

use crate::bench::Client;
use crate::replay::{record_map, ten_thousandths};
use crate::world::shop_busy::{Busy, Day, Want};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

/// How many differences are named; the others are counted.
const NAMED: usize = 10;

/// The world's version: another one makes other days, and a state file of this one is not its.
const VERSION: u32 = 2;

/// What a run did. All but `days` is of this run alone.
#[derive(Debug, Default)]
pub struct Report {
    /// The days that agreed, those of the runs before among them.
    pub days: u32,
    /// The days compared.
    pub compared: u32,
    pub sent: usize,
    pub seconds: f64,
    /// Seconds of the slowest day's commands, and which day it was.
    pub slowest: (f64, String),
    /// Nothing here: everything agreed.
    pub problems: Vec<String>,
}

impl Report {
    pub fn to_json(&self) -> Value {
        json!({"days": self.days, "problems": self.problems,
               "this_run": {"compared": self.compared, "sent": self.sent, "seconds": self.seconds,
                            "slowest_day": {"day": self.slowest.1, "seconds": self.slowest.0}}})
    }
}

/// The days a state file says are done, of this very world; 0 where there is no file.
fn done_before(state: Option<&Path>, world: &Value) -> Result<u32, String> {
    let Some(text) = state.and_then(|path| std::fs::read_to_string(path).ok()) else {
        return Ok(0);
    };
    let kept: Value =
        serde_json::from_str(&text).map_err(|e| format!("the state file cannot be read: {e}"))?;
    if kept["world"] != *world {
        return Err(format!(
            "the state file is of another world: {}, not {world}",
            kept["world"]
        ));
    }
    u32::try_from(kept["days"].as_u64().unwrap_or(0)).map_err(|_| String::from("too many days"))
}

fn keep(state: Option<&Path>, world: &Value, days: u32) -> Result<(), String> {
    let Some(path) = state else { return Ok(()) };
    let beside = path.with_extension("new");
    std::fs::write(&beside, json!({"world": world, "days": days}).to_string())
        .and_then(|()| std::fs::rename(&beside, path))
        .map_err(|e| format!("the state file cannot be written: {e}"))
}

/// Whether an answer is what a command must become. A refusal counts only by the rule it was made for: any other says that
/// something else was wrong with it.
fn became(want: Want, status: u16, reply: &Value) -> bool {
    match want {
        Want::Recorded => status == 200,
        Want::Refused(by) => status != 200 && reply["error"]["rule"]["id"].as_str() == Some(by),
    }
}

/// Send one command and see that it became what it must.
fn send(client: &Client, call: &crate::bench::Call, want: Want) -> Result<Option<String>, String> {
    let (status, reply) = client.command(call)?;
    Ok((!became(want, status, &reply)).then(|| {
        format!(
            "{} {}: {want:?} was wanted, and it answered {status}: {}",
            call.command, call.key, reply["error"]
        )
    }))
}

/// The differences of two books, named.
fn differ(
    what: &str,
    want: &BTreeMap<String, i64>,
    got: &BTreeMap<String, i64>,
    problems: &mut Vec<String>,
) {
    let mut names: Vec<&String> = want.keys().chain(got.keys()).collect();
    names.sort();
    names.dedup();
    let wrong: Vec<String> = names
        .into_iter()
        .filter(|name| want.get(*name) != got.get(*name))
        .map(|name| {
            let of = |book: &BTreeMap<String, i64>| {
                book.get(name).map_or("nothing".to_string(), i64::to_string)
            };
            format!(
                "{what}: {name}: the world has {}, the ledger {}",
                of(want),
                of(got)
            )
        })
        .collect();
    let more = wrong.len().saturating_sub(NAMED);
    problems.extend(wrong.into_iter().take(NAMED));
    if more > 0 {
        problems.push(format!("{what}: and {more} more"));
    }
}

/// The rows of a question to the reports, none left out.
fn rows(client: &Client, inputs: &[(&str, &str)]) -> Result<Vec<Value>, String> {
    let (status, reply) = client.read("report.query", inputs)?;
    every_row(status, &reply)
}

/// The rows of an answer that says it has them all; a list cut short would hide a difference, and is a fault.
fn every_row(status: u16, reply: &Value) -> Result<Vec<Value>, String> {
    let result = &reply["result"];
    match (result["more"].as_bool(), result["rows"].as_array()) {
        (Some(false), Some(rows)) if status == 200 => Ok(rows.clone()),
        _ => Err(format!(
            "report.query answered {status}, or not with every row: {}",
            reply["error"]
        )),
    }
}

/// The money moved in a period, in and out apart; with the day before the account where `by_day` is asked.
fn money_of(client: &Client, period: &str, by_day: bool) -> Result<BTreeMap<String, i64>, String> {
    let group = if by_day { "account,day" } else { "account" };
    let mut moved = BTreeMap::new();
    for row in rows(
        client,
        &[
            ("measures", "amount_in,amount_out"),
            ("group_by", group),
            ("period", period),
            ("limit", "10000"),
        ],
    )? {
        let account = row["account"]
            .as_str()
            .ok_or("a row of money without its account")?;
        let day = if by_day {
            format!(
                "{} ",
                row["day"]
                    .as_str()
                    .ok_or("a row of a day without its day")?
            )
        } else {
            String::new()
        };
        for (side, measure) in [("in", "amount_in"), ("out", "amount_out")] {
            let amount = row[measure]
                .as_i64()
                .ok_or("a row of money without its amount")?;
            if amount != 0 {
                moved.insert(format!("{day}{account} {side}"), amount);
            }
        }
    }
    Ok(moved)
}

/// The most rows an answer has.
const ROWS: usize = 10_000;

/// The goods a day moved, of each place and boundary, and of each variant there: "B0001-36 LOC-BUSY in". The first day's delivery of a
/// big shop has more rows than an answer: then of each place alone, "all LOC-BUSY in".
fn goods_wanted(day: &Day) -> (BTreeMap<String, i64>, bool) {
    let goods = |what: &str| what.split(' ').count() == 3;
    let each: BTreeMap<String, i64> = (day.moved.iter())
        .filter(|(what, _)| goods(what))
        .map(|(what, units)| (what.clone(), *units))
        .collect();
    if each.len() < ROWS {
        return (each, true);
    }
    let mut all = BTreeMap::new();
    for (what, units) in each {
        if let Some((_, place)) = what.split_once(' ') {
            *all.entry(format!("all {place}")).or_default() += units;
        }
    }
    (all, false)
}

/// The goods moved on a day as the ledger has them, in and out apart, of each variant at each place and boundary, or of each place.
fn goods_of(client: &Client, date: &str, each: bool) -> Result<BTreeMap<String, i64>, String> {
    let mut moved = BTreeMap::new();
    let group = if each { "account,item" } else { "account" };
    for row in rows(
        client,
        &[
            ("measures", "quantity_in,quantity_out"),
            ("group_by", group),
            ("period", date),
            ("limit", "10000"),
        ],
    )? {
        let item = if each {
            row["item"].as_str()
        } else {
            Some("all")
        };
        let (Some(account), Some(item)) = (row["account"].as_str(), item) else {
            return Err(format!(
                "a row of goods without its place and article: {row}"
            ));
        };
        for (side, measure) in [("in", "quantity_in"), ("out", "quantity_out")] {
            let units = ten_thousandths(
                row[measure]
                    .as_str()
                    .ok_or("a row of goods without its units")?,
            )?;
            if units != 0 {
                moved.insert(format!("{item} {account} {side}"), units);
            }
        }
    }
    Ok(moved)
}

fn compare(client: &Client, shop: &Busy, day: &Day) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    let (status, reply) = client.read("balance.list", &[])?;
    if status != 200 {
        return Err(format!(
            "balance.list answered {status}: {}",
            reply["error"]
        ));
    }
    let date = day.date.to_string();
    differ(
        &format!("{date}, balances"),
        &shop.balances(),
        &record_map(&reply)?,
        &mut problems,
    );
    let (mut want, each) = goods_wanted(day);
    // "SALES out" has two words, a variant's three
    let money = |what: &&String| what.split(' ').count() == 2;
    want.extend(
        (day.moved.iter())
            .filter(|(what, _)| money(what))
            .map(|(what, amount)| (what.clone(), *amount)),
    );
    let mut moved = money_of(client, &date, false)?;
    moved.extend(goods_of(client, &date, each)?);
    differ(
        &format!("{date}, moved that day"),
        &want,
        &moved,
        &mut problems,
    );
    Ok(problems)
}

/// The money of every day once more, a month at a time: `kept` is "2024-01 " and so on to that month's days.
fn compare_again(
    client: &Client,
    kept: &BTreeMap<String, BTreeMap<String, i64>>,
) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    for (month, want) in kept {
        let mut got = money_of(client, month, true)?;
        // the last month may have days that are not the world's yet
        let last = want
            .keys()
            .next_back()
            .and_then(|name| name.get(..10))
            .unwrap_or_default()
            .to_string();
        got.retain(|name, _| name.get(..10).is_some_and(|day| day <= last.as_str()));
        differ(
            &format!("{month}, all its days again"),
            want,
            &got,
            &mut problems,
        );
    }
    Ok(problems)
}

/// Run a busy shop up to its `days`th day. `said` hears a line for the set-up and for every tenth day.
pub fn run(
    client: &Client,
    (seed, styles, sales): (u64, u32, i64),
    days: u32,
    state: Option<&Path>,
    said: &mut dyn FnMut(&str),
) -> Result<Report, String> {
    if days == 0 {
        return Err(String::from("a run has at least one day"));
    }
    let world = json!({"profile": "shop-busy", "version": VERSION, "seed": seed, "styles": styles, "sales": sales});
    let mut shop = Busy::new(seed, styles, sales)?;
    let mut report = Report::default();
    let started = Instant::now();
    let before = done_before(state, &world)?;
    if before == 0 {
        for call in shop.setup() {
            if let Some(problem) = send(client, &call, Want::Recorded)? {
                report.problems.push(problem);
                return Ok(report);
            }
            report.sent += 1;
        }
        said(&format!(
            "the set-up: {} commands in {:.0} s",
            report.sent,
            started.elapsed().as_secs_f64()
        ));
    }
    if before > days {
        return Err(format!(
            "the state file is at day {before}, beyond the {days} asked"
        ));
    }
    let mut kept: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    let mut last = None;
    for _ in 0..before {
        let day = shop.next_day()?;
        keep_money(&mut kept, &day);
        last = Some(day);
    }
    report.days = shop.done();
    if let Some(day) = last.filter(|_| before == days) {
        // nothing left to send: what was said to agree is looked at again
        report.problems = compare(client, &shop, &day)?;
        report.compared = 1;
    }
    while shop.done() < days {
        let day = shop.next_day()?;
        keep_money(&mut kept, &day);
        let began = Instant::now();
        for (call, want) in &day.calls {
            if let Some(problem) = send(client, call, *want)? {
                report.problems.push(format!("{}: {problem}", day.date));
                return Ok(report);
            }
            report.sent += 1;
        }
        let took = began.elapsed().as_secs_f64();
        if took > report.slowest.0 {
            report.slowest = (took, day.date.to_string());
        }
        report.problems = compare(client, &shop, &day)?;
        report.compared += 1;
        report.seconds = started.elapsed().as_secs_f64();
        if !report.problems.is_empty() {
            return Ok(report);
        }
        report.days = shop.done();
        keep(state, &world, report.days)?;
        if report.days.is_multiple_of(10) || report.days == days {
            said(&format!(
                "day {} ({}): {} commands in {took:.1} s, compared in {:.1} s",
                report.days,
                day.date,
                day.calls.len(),
                began.elapsed().as_secs_f64() - took
            ));
        }
    }
    if report.problems.is_empty() {
        report.problems = compare_again(client, &kept)?;
    }
    report.seconds = started.elapsed().as_secs_f64();
    Ok(report)
}

/// A day's money, kept to be asked again at the end: some fourteen numbers a day.
fn keep_money(kept: &mut BTreeMap<String, BTreeMap<String, i64>>, day: &Day) {
    let date = day.date.to_string();
    let month = kept.entry(date[..7].to_string()).or_default();
    for (what, amount) in &day.moved {
        // "SALES out" has two words, a variant's three
        if what.split(' ').count() == 2 {
            month.insert(format!("{date} {what}"), *amount);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_becomes_what_it_must_or_the_run_ends() {
        let ok = json!({"ok": true});
        let refused =
            |rule: &str| json!({"ok": false, "error": {"rule": {"id": rule, "layer": "kernel"}}});
        let sold_out = Want::Refused("account.no-negative");
        assert!(became(Want::Recorded, 200, &ok));
        assert!(!became(
            Want::Recorded,
            422,
            &refused("account.no-negative")
        ));
        assert!(
            !became(Want::Recorded, 202, &json!({"held": true})),
            "held is not recorded"
        );
        assert!(became(sold_out, 422, &refused("account.no-negative")));
        assert!(
            !became(sold_out, 422, &refused("entry.balances")),
            "refused for something else"
        );
        assert!(!became(
            sold_out,
            400,
            &json!({"error": {"code": "invalid"}})
        ));
        assert!(
            !became(sold_out, 200, &ok),
            "a pair that isn't there was sold"
        );
    }

    #[test]
    fn a_list_cut_short_is_a_fault() {
        let answer = |more: Value| json!({"result": {"rows": [{"account": "CASH"}], "more": more}});
        assert_eq!(every_row(200, &answer(json!(false))).unwrap().len(), 1);
        for wrong in [
            answer(json!(true)),
            answer(Value::Null),
            json!({"result": {"more": false}}),
        ] {
            assert!(every_row(200, &wrong).is_err(), "{wrong}");
        }
        assert!(every_row(422, &answer(json!(false))).is_err());
    }

    #[test]
    fn what_differs_is_named_and_the_rest_counted() {
        let book = |amounts: &[(&str, i64)]| {
            amounts
                .iter()
                .map(|(name, n)| (name.to_string(), *n))
                .collect()
        };
        let mut problems = Vec::new();
        differ(
            "day",
            &book(&[("A", 1), ("B", 2)]),
            &book(&[("A", 1), ("C", 3)]),
            &mut problems,
        );
        assert_eq!(
            problems,
            [
                "day: B: the world has 2, the ledger nothing",
                "day: C: the world has nothing, the ledger 3"
            ]
        );
        let many: Vec<(String, i64)> = (0..25).map(|n| (format!("X{n:02}"), 1)).collect();
        problems.clear();
        differ(
            "day",
            &many.into_iter().collect(),
            &BTreeMap::new(),
            &mut problems,
        );
        assert_eq!(problems.len(), NAMED + 1);
        assert_eq!(problems[NAMED], "day: and 15 more");
    }
}
