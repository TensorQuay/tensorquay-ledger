//! The reporting model end to end (milestone M7, task 5: RPT-001), through the real `tql` and the real service, on
//! the shop's four weeks. Written before the code, from `docs/design/m7-shared-services.md`, "Task 5 in detail".
//!
//! The answer key (`ledger-sim world --day-ends`) says what every account holds at the end of every day. A balance as
//! of a day is a question with a period that has no start: at every one of the 28 day ends, the report's sums by
//! account, item and party must be the answer key's, to the last unit.

mod support;

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;
use support::Service;

fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{} is not built: run the whole check first",
        path.display()
    );
    path
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

async fn business() -> (TestDb, Service) {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Bugis Shoes",
            "--time-zone",
            "Asia/Singapore",
        ])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", text(&init.stderr));
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    (db, service)
}

fn tql(service: &Service, arguments: &[&str]) -> (i32, Value, String) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .arg("--output")
        .arg("json")
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
        format!("{}{}", text(&out.stdout), text(&out.stderr)),
    )
}

fn asked(service: &Service, arguments: &[&str]) -> Value {
    let mut words = vec!["report", "query"];
    words.extend_from_slice(arguments);
    let (code, reply, said) = tql(service, &words);
    assert_eq!(code, 0, "{arguments:?}: {said}");
    reply["result"].clone()
}

/// The answer key's day ends: for each day, its rows as "account kind what party value" (a quantity in ten-thousandths,
/// money in minor units; zeros left out, as the key leaves them out).
fn day_ends() -> Vec<(String, BTreeSet<String>)> {
    let out = Command::new(program("ledger-sim"))
        .args([
            "world",
            "--profile",
            "shop-tiny",
            "--seed",
            "7",
            "--days",
            "28",
            "--day-ends",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let mut days: Vec<(String, BTreeSet<String>)> = Vec::new();
    for line in text(&out.stdout).lines() {
        if let Some(day) = line.strip_prefix("== ") {
            days.push((day.trim().to_string(), BTreeSet::new()));
        } else if !line.trim().is_empty() {
            let parts: Vec<&str> = line.split('\t').collect();
            assert_eq!(parts.len(), 5, "{line}");
            days.last_mut().unwrap().1.insert(parts.join(" "));
        }
    }
    days
}

/// A quantity as the report writes it ("3.0000", "-13.0000") in ten-thousandths.
fn ten_thousandths(quantity: &str) -> i64 {
    let (whole, places) = quantity.split_once('.').unwrap_or((quantity, "0000"));
    assert_eq!(places.len(), 4, "{quantity}");
    let negative = whole.starts_with('-');
    let whole: i64 = whole.trim_start_matches('-').parse().unwrap();
    let value = whole * 10_000 + places.parse::<i64>().unwrap();
    if negative { -value } else { value }
}

/// What the report says every account holds as of a day, in the answer key's own form.
fn held_as_of(service: &Service, day: &str) -> BTreeSet<String> {
    let period = format!("..{day}");
    let mut rows = BTreeSet::new();
    let money = asked(
        service,
        &[
            "--measures",
            "amount_total",
            "--group-by",
            "account,party",
            "--period",
            &period,
        ],
    );
    for row in money["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{money}"))
    {
        let amount = row["amount_total"].as_i64().unwrap();
        if amount != 0 {
            rows.insert(format!(
                "{} money {} {} {amount}",
                row["account"].as_str().unwrap(),
                row["currency"].as_str().unwrap(),
                row["party"].as_str().unwrap_or("-"),
            ));
        }
    }
    let goods = asked(
        service,
        &[
            "--measures",
            "quantity_total",
            "--group-by",
            "account,item,party",
            "--period",
            &period,
        ],
    );
    for row in goods["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{goods}"))
    {
        let quantity = ten_thousandths(row["quantity_total"].as_str().unwrap());
        if quantity != 0 {
            rows.insert(format!(
                "{} quantity {} {} {quantity}",
                row["account"].as_str().unwrap(),
                row["item"].as_str().unwrap(),
                row["party"].as_str().unwrap_or("-"),
            ));
        }
    }
    rows
}

#[tokio::test]
async fn rpt_001_the_shop_s_four_weeks_as_of_every_day_end_equal_the_answer_key() {
    let (db, service) = business().await;
    let run = Command::new(program("ledger-sim"))
        .args(["replay", "--program"])
        .arg(program("tql"))
        .args(["--profile", "shop-tiny", "--seed", "7", "--days", "28"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap();
    assert!(
        text(&run.stdout).contains("replay: PASSED"),
        "{}{}",
        text(&run.stdout),
        text(&run.stderr)
    );

    let days = day_ends();
    assert_eq!(days.len(), 28, "the answer key has every day end");
    assert!(days.iter().all(|(_, rows)| !rows.is_empty()));
    for (day, key) in &days {
        assert_eq!(&held_as_of(&service, day), key, "as of {day}");
    }

    // the answer says what it is: the subject, the period, each measure's version and definition, the row count
    let last = &days.last().unwrap().0;
    let month = &last[..7];
    let by_account = asked(
        &service,
        &[
            "--measures",
            "amount_total,line_count",
            "--group-by",
            "account",
            "--period",
            month,
        ],
    );
    assert_eq!(by_account["subject"], "journal_line", "{by_account}");
    assert_eq!(by_account["period"]["from"], format!("{month}-01"));
    assert_eq!(
        by_account["row_count"].as_u64(),
        Some(by_account["rows"].as_array().unwrap().len() as u64)
    );
    assert_eq!(by_account["more"], false);
    let measures = by_account["measures"].as_array().unwrap();
    assert_eq!(
        measures
            .iter()
            .map(|m| (m["code"].as_str().unwrap(), m["version"].as_i64().unwrap()))
            .collect::<Vec<_>>(),
        vec![("amount_total", 1), ("line_count", 1)]
    );
    assert!(measures.iter().all(|m| {
        m["definition"]
            .as_str()
            .is_some_and(|words| !words.is_empty())
    }));
    assert!(by_account["as_of"].as_str().is_some());
    // the months of the four weeks add up to the whole
    let by_month = asked(
        &service,
        &["--measures", "line_count", "--group-by", "month"],
    );
    let whole = asked(&service, &["--measures", "line_count"]);
    let sum: i64 = by_month["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["line_count"].as_i64().unwrap())
        .sum();
    assert_eq!(
        Some(sum),
        whole["rows"][0]["line_count"].as_i64(),
        "{by_month}"
    );

    // the words of tql: the read is described and listed as every read is; an unknown code is exit 4, naming it
    let (code, described, said) = tql(&service, &["describe", "report", "query"]);
    assert_eq!(code, 0, "{said}");
    let inputs: Vec<&str> = described["result"]["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["name"].as_str())
        .collect();
    assert_eq!(
        inputs,
        [
            "measures",
            "group_by",
            "where",
            "period",
            "unit_level",
            "limit",
            "heads"
        ],
        "{described}"
    );
    let (code, _, said) = tql(
        &service,
        &[
            "report",
            "query",
            "--measures",
            "profit",
            "--group-by",
            "colour",
        ],
    );
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("measure profit") && said.contains("grouping colour"),
        "{said}"
    );
    // a filter with spaces, a list and quotes, as an operator types it
    let cash = asked(
        &service,
        &[
            "--measures",
            "amount_in",
            "--where",
            "account in CASH, \"NO SUCH\"; day between 2026-12-01 and 2026-12-07",
        ],
    );
    assert_eq!(
        cash["filters"][0]["values"],
        serde_json::json!(["CASH", "NO SUCH"]),
        "{cash}"
    );
    assert_eq!(cash["rows"].as_array().unwrap().len(), 1, "{cash}");
    db.drop().await;
}

/// RPT-007 and RPT-008 through `tql` (milestone M7, task 5b): a measure of the business's own is defined, listed, asked
/// for and retired in the words an operator types.
#[tokio::test]
async fn rpt_007_a_measure_of_the_business_s_own_through_tql() {
    let (db, service) = business().await;
    let run = Command::new(program("ledger-sim"))
        .args(["replay", "--program"])
        .arg(program("tql"))
        .args(["--profile", "shop-tiny", "--seed", "7", "--days", "7"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap();
    assert!(
        text(&run.stdout).contains("replay: PASSED"),
        "{}{}",
        text(&run.stdout),
        text(&run.stderr)
    );

    let (code, defined, said) = tql(
        &service,
        &[
            "measure",
            "define",
            "--code",
            "avg_line",
            "--expression",
            "amount_total / line_count",
            "--key",
            "m1",
        ],
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(defined["result"]["version"], 1, "{said}");
    // its value is the two measures divided, for every account with money: the money in its currency's own units
    // (task 5g, RPT-015), the base measure beside it in minor units
    let asked = asked(
        &service,
        &[
            "--measures",
            "avg_line,amount_total,line_count",
            "--group-by",
            "account",
            "--where",
            "account_kind = money",
        ],
    );
    let rows = asked["rows"].as_array().unwrap();
    assert!(rows.len() >= 2, "{asked}");
    for row in rows {
        let (amount, lines) = (
            row["amount_total"].as_i64().unwrap(),
            row["line_count"].as_i64().unwrap(),
        );
        let value: f64 = row["avg_line"]
            .as_str()
            .unwrap_or_else(|| panic!("{row}"))
            .parse()
            .unwrap();
        let places = ledger_control::currencies::minor_unit(
            row["currency"].as_str().unwrap_or_else(|| panic!("{row}")),
        );
        let major = amount as f64 / 10f64.powi(places as i32);
        assert!((value - major / lines as f64).abs() <= 0.005, "{row}");
        assert_eq!(
            row["avg_line"]
                .as_str()
                .unwrap()
                .split('.')
                .nth(1)
                .map(str::len),
            Some(2),
            "two places: {row}"
        );
    }
    // the answer names both versions
    assert_eq!(
        asked["measures"][0],
        serde_json::json!({"code": "avg_line", "version": 1, "definition": "amount_total / line_count",
                           "uses": [{"code": "amount_total", "version": 1}, {"code": "line_count", "version": 1}],
                           "value": "number", "places": 2})
    );
    // the list shows it beside the core's
    let (code, listed, said) = tql(&service, &["measure", "list"]);
    assert_eq!(code, 0, "{said}");
    let measures = listed["result"]["subjects"][0]["measures"]
        .as_array()
        .unwrap();
    assert!(
        measures
            .iter()
            .any(|m| m["code"] == "avg_line" && m["kind"] == "business"),
        "{said}"
    );
    assert_eq!(
        measures.iter().filter(|m| m["kind"] == "base").count(),
        7,
        "{said}"
    );

    // RPT-008: a column, a table, SQL: exit 4, naming what is unknown; nothing is written
    for (expression, word) in [
        ("amount_minor * 2", "amount_minor"),
        ("kernel.event", "kernel"),
        ("amount_total + (select 1)", "line 1"),
    ] {
        let (code, _, said) = tql(
            &service,
            &[
                "measure",
                "define",
                "--code",
                "mine",
                "--expression",
                expression,
            ],
        );
        assert_eq!(code, 4, "{expression}: {said}");
        assert!(said.contains(word), "{expression}: {said}");
    }
    // RPT-014: a base measure's code is the installer's
    let (code, _, said) = tql(
        &service,
        &[
            "measure",
            "define",
            "--code",
            "amount_total",
            "--expression",
            "amount_in",
        ],
    );
    assert_eq!(code, 4, "{said}");
    assert!(said.contains("installer"), "{said}");
    let (code, _, said) = tql(&service, &["measure", "list"]);
    assert_eq!(code, 0);
    assert!(!said.contains("\"mine\""), "{said}");

    // retired: it is no longer a measure
    let (code, _, said) = tql(
        &service,
        &["measure", "retire", "--code", "avg_line", "--key", "m2"],
    );
    assert_eq!(code, 0, "{said}");
    let (code, _, said) = tql(&service, &["report", "query", "--measures", "avg_line"]);
    assert_eq!(code, 4, "{said}");
    assert!(said.contains("measure avg_line"), "{said}");
    db.drop().await;
}

/// What came in and went out for each person, in ten-thousandths.
type Moved = std::collections::BTreeMap<String, (i64, i64)>;

/// The answer key's "came in" and "went out" of the leave account by each day, by person, in ten-thousandths, counting
/// each movement on the day it takes effect (`ledger-sim world --moved-as-of`, milestone M7, tasks 5c and 5d).
fn leave_moved() -> Vec<(String, Moved)> {
    let out = Command::new(program("ledger-sim"))
        .args([
            "world",
            "--profile",
            "office-tiny",
            "--seed",
            "7",
            "--days",
            "365",
            "--moved-as-of",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let mut days: Vec<(String, Moved)> = Vec::new();
    for line in text(&out.stdout).lines() {
        if let Some(day) = line.strip_prefix("== ") {
            days.push((day.trim().to_string(), Default::default()));
        } else if let Some(rest) = line.strip_prefix("LEAVE-ANNUAL\tquantity\tLEAVE-DAY\t") {
            let parts: Vec<&str> = rest.split('\t').collect();
            assert_eq!(parts.len(), 3, "{line}");
            days.last_mut().unwrap().1.insert(
                parts[0].to_string(),
                (parts[1].parse().unwrap(), parts[2].parse().unwrap()),
            );
        }
    }
    days
}

/// The office's year through `tql`, as a fresh business and its service.
async fn office_year() -> (TestDb, Service) {
    let (db, service) = business().await;
    let run = Command::new(program("ledger-sim"))
        .args(["replay", "--program"])
        .arg(program("tql"))
        .args(["--profile", "office-tiny", "--seed", "7", "--days", "365"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap();
    assert!(
        text(&run.stdout).contains("replay: PASSED"),
        "{}{}",
        text(&run.stdout),
        text(&run.stderr)
    );
    (db, service)
}

/// A row's leave credited and taken, in ten-thousandths.
fn credited_and_taken(row: &Value) -> (i64, i64) {
    (
        ten_thousandths(row["quantity_in"].as_str().unwrap()),
        ten_thousandths(row["quantity_out"].as_str().unwrap()),
    )
}

/// The first day of the practice office's year: what is asked of it is asked from here on.
const OFFICE_FROM: &str = "2027-01-01"; // later than today: the practice office's own year

/// The day the office's fields are read as of when its year is asked up to `day`: that day, before the year has begun and once
/// the day is past; in between today, as nothing is known of the days to come. So the tests say the same whenever they are run.
async fn read_as_of(db: &TestDb, day: &str) -> String {
    sqlx::query_scalar(
        "select to_char(case when today < $2::date then $1::date else least($1::date, today) end, 'YYYY-MM-DD') \
           from (select (now() at time zone time_zone)::date as today from foundation.business) t",
    )
    .bind(day)
    .bind(OFFICE_FROM)
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

/// P-MEI's grade on a day: a G2, and a G3 from here on.
const PROMOTED: &str = "2027-07-01"; // later than today: the practice office's own year
fn grade_of_mei(day: &str) -> &'static str {
    if day < PROMOTED { "G2" } else { "G3" }
}

/// RPT-002, the whole year: leave credited and taken by person, by grade and by unit equals the answer key's at the
/// last day end. By grade is by the grades of the day asked (`read_as_of`): P-MEI is G2 up to
/// 30 June 2027 and a G3 from 1 July.
#[tokio::test]
async fn rpt_002_the_office_s_year_of_leave_by_person_grade_and_unit_equals_the_answer_key() {
    let (db, service) = office_year().await;
    let moved = leave_moved();
    assert_eq!(moved.len(), 365);
    let (last_day, key) = moved.last().unwrap().clone();
    assert_eq!(key.len(), 2, "{key:?}");
    let total = key
        .values()
        .fold((0, 0), |sum, moved| (sum.0 + moved.0, sum.1 + moved.1));
    assert!(
        total.0 > 0 && total.1 > 0,
        "leave was credited and taken in the year: {total:?}"
    );
    let leave = "account = LEAVE-ANNUAL";
    let figures = |answer: &Value, by: &str| -> Moved {
        answer["rows"]
            .as_array()
            .unwrap_or_else(|| panic!("{answer}"))
            .iter()
            .map(|row| {
                (
                    row[by].as_str().unwrap_or("(none)").to_string(),
                    credited_and_taken(row),
                )
            })
            .collect()
    };
    let measures = ["--measures", "quantity_in,quantity_out", "--where", leave];
    let ask = |more: &[&str]| {
        let mut words = measures.to_vec();
        words.extend_from_slice(more);
        asked(&service, &words)
    };

    // by person: each one's leave credited and taken
    assert_eq!(
        figures(&ask(&["--group-by", "party"]), "party"),
        key,
        "by person"
    );
    // by grade as of the year's last day, when both are G3
    let period = format!("{OFFICE_FROM}..{last_day}");
    let as_of = read_as_of(&db, &last_day).await;
    let mei = grade_of_mei(&as_of);
    let by_grade = |grade: &str| -> (i64, i64) {
        key.iter()
            .filter(|(person, _)| grade == if *person == "P-MEI" { mei } else { "G3" })
            .fold((0, 0), |sum, (_, moved)| (sum.0 + moved.0, sum.1 + moved.1))
    };
    let at_the_end = ask(&["--group-by", "party.grade", "--period", &period]);
    assert_eq!(at_the_end["fields_as_of"], as_of.as_str(), "{at_the_end}");
    assert_eq!(
        figures(&at_the_end, "party.grade"),
        ["G2", "G3"]
            .into_iter()
            .map(|grade| (grade.to_string(), by_grade(grade)))
            .filter(|(_, moved)| *moved != (0, 0))
            .collect(),
        "by grade at the end"
    );
    // who is of which grade, as of a day: the world promotes P-MEI from 1 July 2027. The figures of those days are
    // not compared here: the test below compares them at every month end.
    let grades_on = |day: &str, as_of: &str| -> Vec<(String, String)> {
        let period = format!("{OFFICE_FROM}..{day}");
        let answer = ask(&["--group-by", "party,party.grade", "--period", &period]);
        assert_eq!(answer["fields_as_of"], as_of, "{answer}");
        answer["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row["party"].as_str().unwrap().to_string(),
                    row["party.grade"].as_str().unwrap_or("(none)").to_string(),
                )
            })
            .collect()
    };
    let pairs = |mei: &str| {
        vec![
            ("P-MEI".to_string(), mei.to_string()),
            ("P-RAJ".to_string(), "G3".to_string()),
        ]
    };
    // later than today: the practice office's own year
    for day in ["2027-06-30", PROMOTED] {
        let as_of = read_as_of(&db, day).await;
        assert_eq!(grades_on(day, &as_of), pairs(grade_of_mei(&as_of)));
    }
    // a filter on the grade, at the year's end: each one's figure under the grade they have
    let g3 = asked(
        &service,
        &[
            "--measures",
            "quantity_in,quantity_out",
            "--where",
            "account = LEAVE-ANNUAL; party.grade = G3",
            "--period",
            &period,
        ],
    );
    assert_eq!(
        g3["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(credited_and_taken)
            .collect::<Vec<_>>(),
        vec![by_grade("G3")],
        "{g3}"
    );
    let g2 = asked(
        &service,
        &[
            "--measures",
            "quantity_in,quantity_out",
            "--where",
            "account = LEAVE-ANNUAL; party.grade = G2",
            "--period",
            &period,
        ],
    );
    assert_eq!(
        g2["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(credited_and_taken)
            .collect::<Vec<_>>(),
        vec![by_grade("G2")],
        "{g2}"
    );
    // by unit: the leave account belongs to the whole business, so its lines are the root's; the figure is both people's
    assert_eq!(
        figures(&ask(&["--group-by", "unit"]), "unit"),
        [("ROOT".to_string(), total)].into(),
        "by unit"
    );
    // by month: the months add up to the year
    let by_month = ask(&["--group-by", "month"]);
    let sum = by_month["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(credited_and_taken)
        .fold((0, 0), |sum, row| (sum.0 + row.0, sum.1 + row.1));
    assert_eq!(sum, total, "{by_month}");
    db.drop().await;
}

/// RPT-002, month by month: at each of the twelve month ends, leave credited and taken up to that day, by person, by
/// grade, by unit and by month, equals the answer key's.
///
/// It needs every posting of the year to carry the world's day: task 5c found that `hold.post` dated its entry by the
/// service's clock; task 5d lets it say when it takes effect, and the replay gives the world's time.
#[tokio::test]
async fn rpt_002_the_office_s_leave_by_person_grade_unit_and_month_equals_the_answer_key() {
    let (db, service) = office_year().await;

    let moved = leave_moved();
    assert_eq!(moved.len(), 365);
    let at = |day: &str| {
        moved
            .iter()
            .find(|(d, _)| d == day)
            .unwrap_or_else(|| panic!("no day end {day}"))
            .1
            .clone()
    };
    // the world's own plan (fixtures, section 11): P-MEI is G2 and a G3 from 1 July 2027; P-RAJ is G3 throughout
    let grade_on = |person: &str, as_of: &str| {
        if person == "P-MEI" {
            grade_of_mei(as_of)
        } else {
            "G3"
        }
    };
    let read = |row: &Value| {
        (
            ten_thousandths(row["quantity_in"].as_str().unwrap()),
            ten_thousandths(row["quantity_out"].as_str().unwrap()),
        )
    };
    let leave = "account = LEAVE-ANNUAL";
    let month_ends = [
        "01-31", "02-28", "03-31", "04-30", "05-31", "06-30", "07-31", "08-31", "09-30", "10-31",
        "11-30", "12-31",
    ];
    let mut before: (i64, i64) = (0, 0);
    for (n, end) in month_ends.iter().enumerate() {
        let month = n as u32 + 1;
        let day = format!("2027-{end}");
        let period = format!("{OFFICE_FROM}..{day}");
        let key = at(&day);
        assert_eq!(key.len(), 2, "both people have leave by {day}");

        // by person
        let by_person = asked(
            &service,
            &[
                "--measures",
                "quantity_in,quantity_out",
                "--group-by",
                "party",
                "--where",
                leave,
                "--period",
                &period,
            ],
        );
        let got: Moved = by_person["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| (row["party"].as_str().unwrap().to_string(), read(row)))
            .collect();
        assert_eq!(got, key, "by person as of {day}");

        // by grade, as the grades stand on the day they are read as of
        let as_of = read_as_of(&db, &day).await;
        let mut by_grade_key: Moved = Default::default();
        for (person, (came_in, went_out)) in &key {
            let sum = by_grade_key
                .entry(grade_on(person, &as_of).to_string())
                .or_insert((0, 0));
            *sum = (sum.0 + came_in, sum.1 + went_out);
        }
        let by_grade = asked(
            &service,
            &[
                "--measures",
                "quantity_in,quantity_out",
                "--group-by",
                "party.grade",
                "--where",
                leave,
                "--period",
                &period,
            ],
        );
        assert_eq!(by_grade["fields_as_of"], as_of.as_str(), "{by_grade}");
        let got: Moved = by_grade["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row["party.grade"].as_str().unwrap_or("(none)").to_string(),
                    read(row),
                )
            })
            .collect();
        assert_eq!(got, by_grade_key, "by grade as of {day}");

        // by unit: the leave account belongs to the whole business, so its lines are the root's; the figure is both people's
        let total = key
            .values()
            .fold((0, 0), |sum, moved| (sum.0 + moved.0, sum.1 + moved.1));
        let by_unit = asked(
            &service,
            &[
                "--measures",
                "quantity_in,quantity_out",
                "--group-by",
                "unit",
                "--where",
                leave,
                "--period",
                &period,
            ],
        );
        let rows = by_unit["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{by_unit}");
        assert_eq!(
            (rows[0]["unit"].as_str(), read(&rows[0])),
            (Some("ROOT"), total),
            "by unit as of {day}"
        );

        // by month: this month's own figure is the difference from the month end before
        let this_month = format!("2027-{:02}", month);
        let in_month = asked(
            &service,
            &[
                "--measures",
                "quantity_in,quantity_out",
                "--group-by",
                "month",
                "--where",
                leave,
                "--period",
                &this_month,
            ],
        );
        let got = in_month["rows"]
            .as_array()
            .unwrap()
            .first()
            .map(|row| (row["month"].as_str().map(str::to_string), read(row)));
        let expected = (total.0 - before.0, total.1 - before.1);
        match got {
            Some((label, figures)) => assert_eq!(
                (label.as_deref(), figures),
                (Some(this_month.as_str()), expected),
                "in {this_month}"
            ),
            None => assert_eq!(expected, (0, 0), "no leave line in {this_month}"),
        }
        before = total;
    }
    // the year by month in one question: twelve rows or fewer, adding up to the year's figure
    let by_month = asked(
        &service,
        &[
            "--measures",
            "quantity_in,quantity_out",
            "--group-by",
            "month",
            "--where",
            leave,
            "--period",
            "2027",
        ],
    );
    let sum = by_month["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(read)
        .fold((0, 0), |sum, row| (sum.0 + row.0, sum.1 + row.1));
    assert_eq!(sum, before, "{by_month}");
    assert!(
        before.0 > 0 && before.1 > 0,
        "leave was credited and taken in the year: {before:?}"
    );
    db.drop().await;
}
