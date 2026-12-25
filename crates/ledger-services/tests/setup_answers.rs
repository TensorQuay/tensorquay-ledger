//! The guided set-up's questions and answers, without the database (milestone M7, task 7b). Written before the code,
//! from `docs/design/m7-shared-services.md`, "Task 7b in detail", and SET-007 to SET-011.
//!
//! As these tests use it:
//!   `QUESTIONS` are the questions in order, each with its code, words, shape and default; `CURRENCIES` the currencies
//!   known with their minor digits. `Answers::parse(text)` reads an answers file, or gives every fault, each named by
//!   its question. `profile_of(answers, name)` is the profile they make (TOML, read by `Profile::parse`);
//!   `openings_of(answers, offset)` the opening balances, each `journal.post`'s inputs and its key.
//!   Part 2 (SET-022 without the database): each question says how one line answers it (`form`);
//!   `answer_line(file, question, line, tomorrow)` adds a line's answer to the answers so far, or gives this question's
//!   faults; `plan_of(file, name, offset)` is what whole answers come to: digest, profile, openings, next steps.

use ledger_services::packs::{Fault, Installed, Plan};
use ledger_services::profiles::Profile;
use ledger_services::setup::{
    Answers, CURRENCIES, Given, QUESTIONS, STARTING_ROLES, Shape, answer_line, openings_of,
    plan_of, profile_of,
};
use serde_json::{Value, json};

const ANSWERS: &str = r#"
[setup]
format = 1
currency = "SGD"
first_day = "2026-12-14"
money = ["CASH"]
roles = ["manager", "staff"]

[[locations]]
code = "BUGIS"
name = "Bugis shop"

[opening_cash]
CASH = "200.00"
"#;

fn answers() -> Answers {
    Answers::parse(ANSWERS).unwrap_or_else(|faults| panic!("the fixture's answers: {faults:#?}"))
}

/// Every fault is of this question, and together they say each of these words.
fn only_of(faults: &[Fault], question: &str, words: &[&str]) {
    assert!(!faults.is_empty(), "refused, naming {question}");
    for fault in faults {
        assert_eq!(
            fault.section, question,
            "each fault names its question: {fault}"
        );
    }
    let said: String = faults.iter().map(|fault| format!("{fault} ")).collect();
    for word in words {
        assert!(said.contains(word), "{question}: {said:?} says {word:?}");
    }
}

#[test]
fn set_007_the_questions_are_data() {
    let codes: Vec<&str> = QUESTIONS.iter().map(|question| question.code).collect();
    assert_eq!(
        codes,
        [
            "currency",
            "first_day",
            "locations",
            "money",
            "roles",
            "opening_cash"
        ]
    );
    for question in QUESTIONS {
        assert!(
            question.asked.trim().ends_with('?') || question.asked.trim().len() > 10,
            "{} has its words",
            question.code
        );
    }
    let of = |code: &str| {
        *QUESTIONS
            .iter()
            .find(|question| question.code == code)
            .unwrap()
    };
    assert_eq!(of("currency").shape, Shape::Currency);
    assert_eq!(of("currency").default, Given::Text("SGD"));
    assert_eq!(of("first_day").shape, Shape::Date);
    assert_eq!(of("first_day").default, Given::Tomorrow);
    assert_eq!(of("locations").shape, Shape::Places);
    assert_eq!(of("locations").default, Given::Nothing);
    assert_eq!(of("money").shape, Shape::Codes);
    assert_eq!(of("money").default, Given::Text("CASH"));
    assert_eq!(of("roles").shape, Shape::Roles);
    assert_eq!(of("roles").default, Given::Text("manager, staff"));
    assert_eq!(of("opening_cash").shape, Shape::Amounts);
    assert_eq!(of("opening_cash").default, Given::Text("0"));
    // the currencies known, with their minor digits
    for (code, digits) in [("SGD", 2), ("MYR", 2), ("VND", 0), ("JPY", 0), ("USD", 2)] {
        assert!(
            CURRENCIES.contains(&(code, digits)),
            "{code} with {digits} digits"
        );
    }
    // the starting roles offered are the core's own, by the service's words
    let roles: Vec<&str> = STARTING_ROLES.iter().map(|role| role.code).collect();
    assert_eq!(roles, ["manager", "staff"]);
}

#[test]
fn set_008_answers_are_checked_by_their_question() {
    let answers = answers();
    assert_eq!(answers.currency, "SGD");
    assert_eq!(answers.first_day, "2026-12-14");
    assert_eq!(answers.locations.len(), 1);
    assert_eq!(answers.locations[0].code, "BUGIS");
    assert_eq!(answers.locations[0].name, "Bugis shop");
    assert_eq!(answers.money, ["CASH"]);
    assert_eq!(answers.roles, ["manager", "staff"]);
    assert_eq!(
        answers.opening_cash,
        [("CASH".to_string(), "200.00".to_string())]
    );
    // what is left out takes its default, but for the places and the first day
    let short = Answers::parse(
        "[setup]\nformat = 1\nfirst_day = \"2026-12-14\"\n\n[[locations]]\ncode = \"BUGIS\"\nname = \"Bugis shop\"\n",
    )
    .unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert_eq!(short.currency, "SGD");
    assert_eq!(short.money, ["CASH"]);
    assert_eq!(short.roles, ["manager", "staff"]);
    assert!(short.opening_cash.is_empty(), "no opening of 0");

    let without_places = ANSWERS.replace(
        "[[locations]]\ncode = \"BUGIS\"\nname = \"Bugis shop\"\n",
        "",
    );
    only_of(
        &Answers::parse(&without_places).unwrap_err(),
        "locations",
        &["at least one"],
    );
    let without_day = ANSWERS.replace("first_day = \"2026-12-14\"\n", "");
    only_of(
        &Answers::parse(&without_day).unwrap_err(),
        "first_day",
        &["given"],
    );
    let bad_currency = ANSWERS.replace("\"SGD\"", "\"SG\"");
    only_of(
        &Answers::parse(&bad_currency).unwrap_err(),
        "currency",
        &["SG"],
    );
    let bad_day = ANSWERS.replace("2026-12-14", "2026-11-31");
    only_of(
        &Answers::parse(&bad_day).unwrap_err(),
        "first_day",
        &["2026-11-31"],
    );
    let twice = ANSWERS.replace(
        "name = \"Bugis shop\"\n",
        "name = \"Bugis shop\"\n\n[[locations]]\ncode = \"BUGIS\"\nname = \"Bugis again\"\n",
    );
    only_of(
        &Answers::parse(&twice).unwrap_err(),
        "locations",
        &["BUGIS", "twice"],
    );
    let lower = ANSWERS.replace("code = \"BUGIS\"", "code = \"bugis\"");
    only_of(
        &Answers::parse(&lower).unwrap_err(),
        "locations",
        &["bugis", "capital"],
    );
    let owner = ANSWERS.replace("\"manager\", \"staff\"", "\"owner\"");
    only_of(&Answers::parse(&owner).unwrap_err(), "roles", &["owner"]);
    let fine = ANSWERS.replace("\"200.00\"", "\"12.345\"");
    only_of(
        &Answers::parse(&fine).unwrap_err(),
        "opening_cash",
        &["12.345", "SGD"],
    );
    let elsewhere = ANSWERS.replace("CASH = \"200.00\"", "BANK = \"200.00\"");
    only_of(
        &Answers::parse(&elsewhere).unwrap_err(),
        "opening_cash",
        &["BANK"],
    );
    let later = ANSWERS.replace("format = 1", "format = 2");
    only_of(&Answers::parse(&later).unwrap_err(), "setup", &["format"]);
    let unknown = ANSWERS.replace("format = 1", "format = 1\ntax = \"GST\"");
    only_of(&Answers::parse(&unknown).unwrap_err(), "setup", &["tax"]);
}

/// Until 25 December 2026 `staff` was called `cashier` here, and meant another role. A file of before is read as today's, and
/// is the same answers whichever word it says, or none: the digest is in the keys of the openings, and a file already
/// applied must not open its money twice. The digest below was made by the version of before, from these answers.
#[test]
fn an_answers_file_of_before_is_the_same_answers() {
    const BEFORE: &str = "90c35b86f41d8a65e0534683600bc18efc309b1fe62e32ee9754cd397bdd9584\
        730fd4d0bd81e8fd10290056151083a031e5dd44fbef2a28ae7036e60fd0f83c";
    for said in [
        "roles = [\"manager\", \"staff\"]\n",
        "roles = [\"manager\", \"cashier\"]\n",
        "roles = [\"cashier\", \"manager\"]\n",
        "roles = [\"staff\", \"cashier\", \"manager\"]\n",
        "",
    ] {
        let file = ANSWERS.replace("roles = [\"manager\", \"staff\"]\n", said);
        let answers = Answers::parse(&file).unwrap_or_else(|faults| panic!("{faults:#?}"));
        assert_eq!(answers.roles, ["manager", "staff"], "{said}");
        assert_eq!(answers.digest, BEFORE, "{said}");
    }
    let one = Answers::parse(&ANSWERS.replace("\"manager\", \"staff\"", "\"staff\"")).unwrap();
    assert_ne!(one.digest, BEFORE, "other roles are other answers");
}

#[test]
fn set_009_the_answers_become_a_profile() {
    let text = profile_of(&answers(), "Bugis Shoes");
    let profile = Profile::parse(&text).unwrap_or_else(|faults| panic!("{faults:#?}\n{text}"));
    assert_eq!(profile.name, "Bugis Shoes");
    assert!(profile.requires.is_empty(), "no pack in M7's set-up");
    let entries = |name: &str| -> Vec<Value> {
        profile
            .sections
            .iter()
            .find(|section| section.name == name)
            .map(|section| {
                section
                    .entries
                    .iter()
                    .map(|entry| serde_json::to_value(entry).unwrap())
                    .collect()
            })
            .unwrap_or_default()
    };
    assert_eq!(
        entries("units"),
        [json!({"code": "BUGIS", "name": "Bugis shop", "under": "ROOT"})]
    );
    let mut accounts = entries("accounts");
    accounts.sort_by_key(|account| account["code"].as_str().unwrap_or_default().to_string());
    assert_eq!(
        accounts,
        [
            json!({"code": "BND-CUSTOMERS", "name": "Customers", "kind": "boundary", "allow_negative": true}),
            json!({"code": "BND-OPENING", "name": "Before the ledger", "kind": "boundary", "allow_negative": true}),
            json!({"code": "BND-SUPPLIERS", "name": "Suppliers", "kind": "boundary", "allow_negative": true}),
            json!({"code": "CASH", "name": "CASH", "kind": "money", "currency": "SGD"}),
            json!({"code": "LOC-BUGIS", "name": "Bugis shop", "kind": "quantity", "unit": "BUGIS"}),
            json!({"code": "OPENING", "name": "Opening balances", "kind": "money", "currency": "SGD", "allow_negative": true}),
            json!({"code": "SALES", "name": "Sales", "kind": "money", "currency": "SGD", "allow_negative": true}),
        ]
    );
    // both roles are the core's own: the set-up makes none, and gives none a permission
    assert_eq!(entries("roles"), Vec::<Value>::new());
    assert_eq!(entries("permissions"), Vec::<Value>::new());
    // and the profile plans, each entry as its command takes it
    let plan = Plan::for_profile(
        &profile,
        &Installed::default(),
        &ledger_gate::registry(),
        &ledger_gate::packs::Sections::core(),
    )
    .unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert_eq!(plan.steps.len(), 1 + 7);
}

#[test]
fn set_010_the_openings_are_postings_on_the_day_before() {
    let answers = answers();
    let openings = openings_of(&answers, "+08:00");
    assert_eq!(openings.len(), 1);
    let opening = &openings[0];
    assert_eq!(
        opening.key,
        format!("setup:{}:opening:CASH", &answers.digest[..32])
    );
    assert_eq!(
        Value::Object(opening.inputs.clone()),
        json!({
            "kind": "money",
            "effective_at": "2026-12-13T00:00:00+08:00",
            "lines": [
                {"account": "OPENING", "amount_minor": -20000, "currency": "SGD"},
                {"account": "CASH", "amount_minor": 20000, "currency": "SGD"},
            ],
        })
    );
    // the first of a month: the day before is the last of the one before; a currency without minor digits
    let first = Answers::parse(
        &ANSWERS
            .replace("2026-12-14", "2083-03-01")
            .replace("\"SGD\"", "\"VND\"")
            .replace("\"200.00\"", "\"5000000\""),
    )
    .unwrap();
    let opening = &openings_of(&first, "+07:00")[0];
    assert_eq!(
        opening.inputs["effective_at"],
        json!("2083-02-28T00:00:00+07:00")
    );
    assert_eq!(opening.inputs["lines"][1]["amount_minor"], json!(5000000));
    // none for an amount of 0
    let none = Answers::parse(&ANSWERS.replace("\"200.00\"", "\"0.00\"")).unwrap();
    assert!(openings_of(&none, "+08:00").is_empty());
}

#[test]
fn set_011_the_same_answers_give_the_same_digest() {
    let two = ANSWERS.replace(
        "name = \"Bugis shop\"\n",
        "name = \"Bugis shop\"\n\n[[locations]]\ncode = \"ORCHARD\"\nname = \"Orchard shop\"\n",
    );
    let other_order = ANSWERS.replace(
        "[[locations]]\ncode = \"BUGIS\"",
        "[[locations]]\ncode = \"ORCHARD\"\nname = \"Orchard shop\"\n\n[[locations]]\ncode = \"BUGIS\"",
    );
    let first = Answers::parse(&two).unwrap();
    let second = Answers::parse(&other_order).unwrap();
    assert_eq!(first.digest, second.digest);
    assert_eq!(first.digest.len(), 128, "SHA-512 in hexadecimal");
    assert_eq!(
        profile_of(&first, "Bugis Shoes"),
        profile_of(&second, "Bugis Shoes")
    );
    let a = Profile::parse(&profile_of(&first, "Bugis Shoes")).unwrap();
    let b = Profile::parse(&profile_of(&second, "Bugis Shoes")).unwrap();
    assert_eq!(a.digest, b.digest);
    // other answers, another digest
    let more = Answers::parse(&two.replace("\"200.00\"", "\"300.00\"")).unwrap();
    assert_ne!(first.digest, more.digest);
}

#[test]
fn set_022_a_line_answers_its_question() {
    let tomorrow = "2026-12-14";
    // each question says how one line answers it
    for question in QUESTIONS {
        assert!(!question.form.is_empty(), "{}", question.code);
    }
    let of = |code: &str| QUESTIONS.iter().find(|q| q.code == code).unwrap();
    assert!(of("locations").form.contains("BUGIS Bugis shop; "));
    assert!(of("opening_cash").form.contains("CASH 200.00; BANK 0"));
    assert_eq!(of("locations").shape.word(), "places");

    // the file grows answer by answer; an empty line takes the default
    let (file, read) = answer_line("", "currency", "SGD", tomorrow).unwrap();
    assert_eq!(read, json!("SGD"));
    let (file, read) = answer_line(&file, "first_day", "", tomorrow).unwrap();
    assert_eq!(
        read,
        json!("2026-12-14"),
        "tomorrow, by the business's clock"
    );
    let (file, read) = answer_line(
        &file,
        "locations",
        "BUGIS Bugis shop;  ORCHARD Orchard Road ",
        tomorrow,
    )
    .unwrap();
    assert_eq!(
        read,
        json!([{"code": "BUGIS", "name": "Bugis shop"}, {"code": "ORCHARD", "name": "Orchard Road"}])
    );
    let (file, read) = answer_line(&file, "money", "CASH, BANK", tomorrow).unwrap();
    assert_eq!(read, json!(["CASH", "BANK"]));
    let (file, read) = answer_line(&file, "roles", "", tomorrow).unwrap();
    assert_eq!(read, json!(["manager", "staff"]));
    let (file, read) = answer_line(&file, "opening_cash", "CASH 200.00; BANK 0", tomorrow).unwrap();
    assert_eq!(read, json!({"CASH": "200.00", "BANK": "0"}));
    // whole answers, as a file written by hand reads
    let answers = Answers::parse(&file).unwrap_or_else(|faults| panic!("{file}: {faults:#?}"));
    assert_eq!(answers.first_day, "2026-12-14");
    assert_eq!(answers.locations.len(), 2);
    assert_eq!(answers.money, ["BANK", "CASH"]);
    assert_eq!(
        openings_of(&answers, "+08:00").len(),
        1,
        "none for BANK's 0"
    );
    // an answer given again replaces the first
    let (again, _) = answer_line(&file, "currency", "MYR", tomorrow).unwrap();
    assert_eq!(Answers::parse(&again).unwrap().currency, "MYR");
    // one amount when money is kept in one place
    let cash_only = answer_line(&file, "money", "CASH", tomorrow).unwrap().0;
    let (_, read) = answer_line(&cash_only, "opening_cash", "200.00", tomorrow).unwrap();
    assert_eq!(read, json!({"CASH": "200.00"}));

    // a bad line: refused, naming its question and why; nothing else judged
    for (code, line, words) in [
        ("currency", "SG", &["SG is not a currency"][..]),
        ("first_day", "2026-11-31", &["not a date"]),
        ("locations", "", &["no default"]),
        ("locations", "bugis Bugis shop", &["capital letters"]),
        ("locations", "BUGIS", &["a place has a name"]),
        (
            "locations",
            "BUGIS Bugis; BUGIS Again",
            &["BUGIS is given twice"],
        ),
        ("money", "cash", &["capital letters"]),
        ("roles", "owner", &["owner is not a role the set-up offers"]),
        ("opening_cash", "CASH 12.345", &["more places"]),
        (
            "opening_cash",
            "SAFE 10",
            &["SAFE is not among the places money is kept"],
        ),
        (
            "opening_cash",
            "200.00",
            &["one amount only when money is kept in one place"],
        ),
    ] {
        let faults = answer_line(&file, code, line, tomorrow)
            .err()
            .unwrap_or_else(|| panic!("{code} {line:?} is refused"));
        only_of(&faults, code, words);
    }
    // the first questions alone: the later ones are not judged
    assert!(answer_line("", "currency", "SGD", tomorrow).is_ok());
    // a question that is not one
    let faults = answer_line("", "country", "SG", tomorrow).unwrap_err();
    assert!(
        faults[0]
            .to_string()
            .contains("country is not a question of the set-up"),
        "{faults:?}"
    );
}

#[test]
fn set_022_the_plan_of_whole_answers() {
    let plan =
        plan_of(ANSWERS, "Bugis Shoes", "+08:00").unwrap_or_else(|faults| panic!("{faults:#?}"));
    let answers = answers();
    assert_eq!(plan.digest, answers.digest);
    assert_eq!(plan.profile, profile_of(&answers, "Bugis Shoes"));
    assert_eq!(plan.openings, openings_of(&answers, "+08:00"));
    // the next steps, in tql's words, with the business's own dates
    let next = plan.next.join("\n");
    for words in [
        "tql import upload items.csv --kind items",
        "tql import upload stock.csv --kind opening_balances",
        "--fixed \"effective_at:2026-12-13T00:00:00+08:00\"",
        "tql actor add",
        "tql role grant",
        "Somebody who sells at BUGIS, once the pack of sales is there: tql actor add",
        "--role staff --units BUGIS",
        "A manager of the whole business (of one place: its code after --units): tql actor add",
        "--role manager --units ROOT",
        "tql credential issue",
    ] {
        assert!(next.contains(words), "{next}\nsays {words:?}");
    }
    // whole answers at fault: refused, naming each question at fault
    let faults = plan_of(
        &ANSWERS
            .replace("\"SGD\"", "\"SG\"")
            .replace("2026-12-14", "2026-11-31"),
        "Bugis Shoes",
        "+08:00",
    )
    .unwrap_err();
    let named: std::collections::BTreeSet<&str> =
        faults.iter().map(|fault| fault.section.as_str()).collect();
    assert_eq!(named, ["currency", "first_day"].into(), "{faults:#?}");
}
