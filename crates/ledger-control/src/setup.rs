//! The guided set-up (milestone M7, task 7b; design `m7-shared-services.md`, "Task 7b in detail"): the questions of a
//! first day as data, the answers read and checked, and what they become: a company profile (applied by
//! `profile.apply`, task 7a) and the opening balances (each a `journal.post`).

use crate::files::{Fault, digest};
use ledger_expr::Date;
use serde_json::{Map, Value as Json, json};
use toml::{Table, Value};

/// The formats of an answers file this build reads.
pub const FORMAT: i64 = 1;

/// The shape of an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// One of the currencies the set-up knows.
    Currency,
    /// A date, `YYYY-MM-DD`.
    Date,
    /// Places, each a code and a name.
    Places,
    /// Codes, at least one.
    Codes,
    /// Some of the starting roles.
    Roles,
    /// An amount of the currency for each place money is kept.
    Amounts,
}

impl Shape {
    /// The shape's word, as `setup.questions` gives it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Currency => "currency",
            Self::Date => "date",
            Self::Places => "places",
            Self::Codes => "codes",
            Self::Roles => "roles",
            Self::Amounts => "amounts",
        }
    }
}

/// What an answer is when none is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Given {
    /// Nothing: it must be answered.
    Nothing,
    /// These words.
    Text(&'static str),
    /// Tomorrow by the business's clock, offered when the questions are asked; in a file the date is given.
    Tomorrow,
}

/// One question of the guided set-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Question {
    pub code: &'static str,
    pub asked: &'static str,
    pub shape: Shape,
    pub default: Given,
    /// How one line answers it, when the questions are asked (`tql setup --ask`, the agent): the service's words.
    pub form: &'static str,
}

/// The questions, in the order they are asked.
pub const QUESTIONS: &[Question] = &[
    Question {
        code: "currency",
        asked: "Which currency does the business keep its money in?",
        shape: Shape::Currency,
        default: Given::Text("SGD"),
        form: "A currency's code, such as SGD",
    },
    Question {
        code: "first_day",
        asked: "What is the first day of trading on the ledger (YYYY-MM-DD)?",
        shape: Shape::Date,
        default: Given::Tomorrow,
        form: "A date, such as 2026-12-14",
    },
    Question {
        code: "locations",
        asked: "Where is stock kept? Each place's code (capital letters, digits and dashes) and its name.",
        shape: Shape::Places,
        default: Given::Nothing,
        form: "Each place's code, then its name, separated by semicolons: BUGIS Bugis shop; ORCHARD Orchard Road",
    },
    Question {
        code: "money",
        asked: "Where is money kept? Each place's code, such as CASH or BANK.",
        shape: Shape::Codes,
        default: Given::Text("CASH"),
        form: "Codes separated by commas: CASH, BANK",
    },
    Question {
        code: "roles",
        asked: "Which roles do the people hold who work with you: manager (runs a shop), staff (sells in one), or both?",
        shape: Shape::Roles,
        default: Given::Text("manager, staff"),
        form: "Roles separated by commas: manager, staff",
    },
    Question {
        code: "opening_cash",
        asked: "How much money is in each place where money is kept, on the first morning?",
        shape: Shape::Amounts,
        default: Given::Text("0"),
        form: "Each place's code, then its amount, separated by semicolons: CASH 200.00; BANK 0 (one amount when money is kept in one place)",
    },
];

/// The currencies the set-up knows, each with its minor digits (ISO 4217): the ledger's own table.
pub use crate::currencies::{CURRENCIES, digits_of};

/// A role the set-up offers. The core ships both in every business (`control.ship_roles`), and the packs of stock, sales and
/// customers say what each may do there: the set-up makes no role of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartingRole {
    pub code: &'static str,
    /// Who holds it, as the last words of the set-up say it.
    pub who: &'static str,
    /// Whether it is held at one place, not in the whole business.
    pub at_a_place: bool,
}

/// The roles a business may start with.
pub const STARTING_ROLES: &[StartingRole] = &[
    StartingRole {
        code: "manager",
        who: "A manager of the whole business (of one place: its code after --units)",
        at_a_place: false,
    },
    StartingRole {
        code: STAFF,
        who: "Somebody who sells",
        at_a_place: true,
    },
];

const STAFF: &str = "staff";

/// What `staff` was called in an answers file until 25 December 2026, when the set-up made a role of its own for a till. That
/// role could post any journal and read every account's balance, and once the sales pack was there it couldn't sell. A file
/// that says it is read as `staff`; the digest goes on saying the old word, so that a file already applied, with the old word,
/// the new one or none, is the same answers: its money is not opened twice.
const STAFF_BEFORE: &str = "cashier";

/// The accounts every set-up makes besides its places: (code, name, kind, in the currency, may go below zero).
const ALWAYS: &[(&str, &str, &str, bool, bool)] = &[
    ("BND-OPENING", "Before the ledger", "boundary", false, true),
    ("BND-CUSTOMERS", "Customers", "boundary", false, true),
    ("BND-SUPPLIERS", "Suppliers", "boundary", false, true),
    ("SALES", "Sales", "money", true, true),
    ("OPENING", "Opening balances", "money", true, true),
];

/// A code of capital letters, digits and dashes, beginning with a letter.
fn is_code(code: &str) -> bool {
    code.chars()
        .next()
        .is_some_and(|first| first.is_ascii_uppercase())
        && code
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
}

/// A place stock is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub code: String,
    pub name: String,
}

/// The answers, read and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answers {
    pub currency: String,
    pub first_day: String,
    pub locations: Vec<Place>,
    pub money: Vec<String>,
    pub roles: Vec<String>,
    /// Each place money is kept with its amount on the first morning, as written.
    pub opening_cash: Vec<(String, String)>,
    /// The SHA-512 of the answers in one order, in hexadecimal: the same answers give the same digest.
    pub digest: String,
}

impl Answers {
    /// Read an answers file: every fault found, each named by its question.
    pub fn parse(text: &str) -> Result<Self, Vec<Fault>> {
        let table: Table = text.parse().map_err(|problem: toml::de::Error| {
            vec![Fault::new(
                "the file",
                "",
                format!("it is not TOML: {}", problem.message()),
            )]
        })?;
        let mut faults = Vec::new();
        for key in table.keys() {
            if !["setup", "locations", "opening_cash"].contains(&key.as_str()) {
                faults.push(Fault::new(
                    "the file",
                    "",
                    format!("{key} is not a question of the set-up"),
                ));
            }
        }
        let empty = Table::new();
        let head = match table.get("setup") {
            Some(Value::Table(head)) => head,
            _ => {
                faults.push(Fault::new(
                    "setup",
                    "",
                    "there is no [setup]: an answers file begins with its header",
                ));
                &empty
            }
        };
        for key in head.keys() {
            if !["format", "currency", "first_day", "money", "roles"].contains(&key.as_str()) {
                faults.push(Fault::new(
                    "setup",
                    "",
                    format!("{key}: the header has format, currency, first_day, money and roles, nothing else"),
                ));
            }
        }
        // the format, when there is a header to hold it
        if matches!(table.get("setup"), Some(Value::Table(_))) {
            let format = head.get("format").and_then(Value::as_integer);
            if format != Some(FORMAT) {
                faults.push(Fault::new(
                    "setup",
                    "",
                    format!(
                        "format: {} is not a format this build reads ({FORMAT})",
                        format.map_or("nothing".to_string(), |format| format.to_string())
                    ),
                ));
            }
        }

        // the currency
        let currency = match head.get("currency") {
            None => "SGD".to_string(),
            Some(Value::String(code)) if digits_of(code).is_some() => code.clone(),
            Some(other) => {
                let known: Vec<&str> = CURRENCIES.iter().map(|(code, _)| *code).collect();
                faults.push(Fault::new(
                    "currency",
                    "",
                    format!(
                        "{} is not a currency the set-up knows: {}",
                        other
                            .as_str()
                            .map_or_else(|| other.to_string(), str::to_string),
                        known.join(", ")
                    ),
                ));
                String::new()
            }
        };

        // the first day: given in a file
        let first_day = match head.get("first_day") {
            None => {
                faults.push(Fault::new(
                    "first_day",
                    "",
                    "the first day is given in a file, such as first_day = \"2026-12-14\"",
                ));
                String::new()
            }
            Some(Value::String(day)) if Date::parse(day).is_ok() => day.clone(),
            Some(other) => {
                faults.push(Fault::new(
                    "first_day",
                    "",
                    format!(
                        "{} is not a date (YYYY-MM-DD)",
                        other
                            .as_str()
                            .map_or_else(|| other.to_string(), str::to_string)
                    ),
                ));
                String::new()
            }
        };

        // the places stock is kept
        let mut locations: Vec<Place> = Vec::new();
        match table.get("locations") {
            None => faults.push(Fault::new(
                "locations",
                "",
                "at least one place where stock is kept: [[locations]] with its code and name",
            )),
            Some(Value::Array(places)) => {
                if places.is_empty() {
                    faults.push(Fault::new(
                        "locations",
                        "",
                        "at least one place where stock is kept",
                    ));
                }
                for (number, place) in places.iter().enumerate() {
                    let entry = format!("#{}", number + 1);
                    let Some(place) = place.as_table() else {
                        faults.push(Fault::new(
                            "locations",
                            &entry,
                            "a place is its code and its name",
                        ));
                        continue;
                    };
                    let code = place
                        .get("code")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let name = place
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if !is_code(code) {
                        faults.push(Fault::new(
                            "locations",
                            &entry,
                            format!(
                                "{code:?}: a place's code is capital letters, digits and dashes"
                            ),
                        ));
                    } else if code == "ROOT" {
                        faults.push(Fault::new(
                            "locations",
                            &entry,
                            "ROOT is the business itself, not a place",
                        ));
                    } else if locations.iter().any(|seen| seen.code == code) {
                        faults.push(Fault::new(
                            "locations",
                            &entry,
                            format!("{code} is given twice"),
                        ));
                    }
                    if name.trim().is_empty() {
                        faults.push(Fault::new("locations", &entry, "a place has a name"));
                    }
                    for key in place.keys() {
                        if key != "code" && key != "name" {
                            faults.push(Fault::new(
                                "locations",
                                &entry,
                                format!("{key}: a place is its code and its name, nothing else"),
                            ));
                        }
                    }
                    locations.push(Place {
                        code: code.to_string(),
                        name: name.trim().to_string(),
                    });
                }
            }
            Some(_) => faults.push(Fault::new(
                "locations",
                "",
                "the places are a list: write [[locations]]",
            )),
        }
        locations.sort_by(|a, b| a.code.cmp(&b.code));

        // where money is kept
        let mut money: Vec<String> = match head.get("money") {
            None => vec!["CASH".to_string()],
            Some(Value::Array(codes)) => codes
                .iter()
                .map(|code| code.as_str().unwrap_or_default().to_string())
                .collect(),
            Some(_) => {
                faults.push(Fault::new(
                    "money",
                    "",
                    "a list of codes, such as [\"CASH\", \"BANK\"]",
                ));
                Vec::new()
            }
        };
        if money.is_empty() && head.contains_key("money") {
            faults.push(Fault::new(
                "money",
                "",
                "at least one place where money is kept",
            ));
        }
        for code in &money {
            let taken = ALWAYS.iter().any(|(always, ..)| always == code)
                || code.starts_with("LOC-")
                || code.starts_with("BND-");
            if !is_code(code) {
                faults.push(Fault::new(
                    "money",
                    "",
                    format!("{code:?}: a code is capital letters, digits and dashes"),
                ));
            } else if taken {
                faults.push(Fault::new(
                    "money",
                    "",
                    format!("{code} is an account the set-up makes itself, or the name of a kind of account"),
                ));
            }
        }
        money.sort();
        let before = money.len();
        money.dedup();
        if money.len() != before {
            faults.push(Fault::new("money", "", "a code is given twice"));
        }

        // the roles
        let asked: Vec<String> = match head.get("roles") {
            None => STARTING_ROLES
                .iter()
                .map(|role| role.code.to_string())
                .collect(),
            Some(Value::Array(roles)) => roles
                .iter()
                .map(|role| role.as_str().unwrap_or_default().to_string())
                .collect(),
            Some(_) => {
                faults.push(Fault::new(
                    "roles",
                    "",
                    "a list, such as [\"manager\", \"staff\"]",
                ));
                Vec::new()
            }
        };
        if asked.is_empty() && head.contains_key("roles") {
            faults.push(Fault::new("roles", "", "at least one role"));
        }
        let asked: Vec<String> = asked
            .into_iter()
            .map(|role| {
                if role == STAFF_BEFORE {
                    STAFF.to_string()
                } else {
                    role
                }
            })
            .collect();
        for role in &asked {
            if !STARTING_ROLES.iter().any(|offered| offered.code == role) {
                faults.push(Fault::new(
                    "roles",
                    "",
                    format!("{role} is not a role the set-up offers: manager, staff"),
                ));
            }
        }
        let roles: Vec<String> = STARTING_ROLES
            .iter()
            .filter(|offered| asked.iter().any(|role| role == offered.code))
            .map(|offered| offered.code.to_string())
            .collect();

        // the money on the first morning
        let mut opening_cash: Vec<(String, String)> = Vec::new();
        match table.get("opening_cash") {
            None => {}
            Some(Value::Table(amounts)) => {
                for (account, amount) in amounts {
                    let Some(written) = amount.as_str() else {
                        faults.push(Fault::new(
                            "opening_cash",
                            account,
                            format!(
                                "{account}: an amount is written in quotes, such as \"200.00\""
                            ),
                        ));
                        continue;
                    };
                    if !money.contains(account) {
                        faults.push(Fault::new(
                            "opening_cash",
                            account,
                            format!(
                                "{account} is not among the places money is kept ({})",
                                money.join(", ")
                            ),
                        ));
                        continue;
                    }
                    if currency.is_empty() {
                        // the currency is refused already: an amount of it is not judged
                        continue;
                    }
                    // an amount of 0 is kept as written: `openings_of` posts none for it (SET-010)
                    match minor_of(written, &currency) {
                        Ok(_) => opening_cash.push((account.clone(), written.to_string())),
                        Err(why) => faults.push(Fault::new("opening_cash", account, why)),
                    }
                }
            }
            Some(_) => faults.push(Fault::new(
                "opening_cash",
                "",
                "the amounts are a table: write [opening_cash] with each place's amount",
            )),
        }
        opening_cash.sort();

        if !faults.is_empty() {
            return Err(faults);
        }
        // the digest of the answers as they were read, in one order whatever the file's
        let canonical = json!({
            "format": FORMAT,
            "currency": currency,
            "first_day": first_day,
            "locations": locations.iter().map(|place| json!([place.code, place.name])).collect::<Vec<_>>(),
            "money": money,
            "roles": roles.iter().map(|role| if role == STAFF { STAFF_BEFORE } else { role }).collect::<Vec<&str>>(),
            "opening_cash": opening_cash,
        });
        Ok(Self {
            digest: digest(canonical.to_string().as_bytes()),
            currency,
            first_day,
            locations,
            money,
            roles,
            opening_cash,
        })
    }
}

/// One opening balance: the key it is sent with and `journal.post`'s inputs.
#[derive(Debug, Clone, PartialEq)]
pub struct Opening {
    pub key: String,
    pub inputs: Map<String, Json>,
}

/// An amount in the currency's minor units: refused when negative, or with more places than the currency has.
fn minor_of(written: &str, currency: &str) -> Result<i64, String> {
    crate::currencies::minor_of(written, currency)
}

/// The day before a date.
fn day_before(day: &str) -> String {
    let Ok(date) = Date::parse(day) else {
        return day.to_string();
    };
    let (year, month, day) = date.ymd();
    let before = if day > 1 {
        Date::from_ymd(year, month, day - 1)
    } else if month > 1 {
        (28..=31)
            .rev()
            .find_map(|last| Date::from_ymd(year, month - 1, last))
    } else {
        Date::from_ymd(year - 1, 12, 31)
    };
    before.map_or_else(|| date.to_string(), |before| before.to_string())
}

/// The profile the answers make, as TOML, under the business's name.
pub fn profile_of(answers: &Answers, name: &str) -> String {
    profile_in(answers, name, &Found::default())
}

/// What the set-up finds in the business (M8): the packs that change what the answers come to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// The stock pack: a place is a location.
    pub stock: bool,
    /// The sales pack: the accounts of a sale and the ways to pay are settings.
    pub sales: bool,
    /// The settings of its packs that have no default and that nobody has set.
    pub unset: Vec<Unset>,
    /// The file of its country's papers, where they are a pack of their own that isn't there, and it may be registered for tax.
    pub papers: Option<&'static str>,
}

/// A country's pack, the pack of its papers for who is registered for tax, and that one's file.
pub const PAPERS: &[(&str, &str, &str)] =
    &[("sg", "sg-papers", "packs/country/sg-papers-1.0.toml")];

/// A setting that has no value yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unset {
    pub code: String,
    pub label: String,
    /// `text`, `flag`, `choice:..` and so on.
    pub shape: String,
    /// It holds from a day, which has to be given.
    pub from_a_date: bool,
}

/// The settings of the sales pack that the answers settle: each with the account it names, if the set-up makes it.
const SALES_SETTINGS: &[(&str, &str)] = &[
    ("sales.sales_account", "SALES"),
    ("sales.shipping_account", "SALES"),
    ("sales.customers_boundary", "BND-CUSTOMERS"),
    ("sales.method.cash", "CASH"),
    ("sales.method.bank", "BANK"),
];

/// Whether the answers settle this setting of the sales pack: the account it takes is one the set-up makes.
fn settles(answers: &Answers, code: &str) -> bool {
    SALES_SETTINGS.iter().any(|(setting, account)| {
        *setting == code
            && (answers.money.iter().any(|money| money == account)
                || ALWAYS.iter().any(|(always, ..)| always == account))
    })
}

/// The profile the answers make in a business as it is found.
pub fn profile_in(answers: &Answers, name: &str, found: &Found) -> String {
    fn entry(pairs: &[(&str, Value)]) -> Value {
        Value::Table(
            pairs
                .iter()
                .map(|(key, value)| (key.to_string(), value.clone()))
                .collect(),
        )
    }
    let text = |words: &str| Value::String(words.to_string());
    let mut head = Table::new();
    head.insert("name".into(), text(name));
    head.insert("format".into(), Value::Integer(1));
    let units: Vec<Value> = answers
        .locations
        .iter()
        .map(|place| {
            entry(&[
                ("code", text(&place.code)),
                ("name", text(&place.name)),
                ("under", text("ROOT")),
            ])
        })
        .collect();
    let places: Vec<Value> = answers
        .locations
        .iter()
        .map(|place| {
            entry(&[
                ("code", text(&format!("LOC-{}", place.code))),
                ("name", text(&place.name)),
                ("kind", text(if found.stock { "shop" } else { "quantity" })),
                ("unit", text(&place.code)),
            ])
        })
        .collect();
    let (locations, mut accounts) = if found.stock {
        (places, Vec::new())
    } else {
        (Vec::new(), places)
    };
    for code in &answers.money {
        accounts.push(entry(&[
            ("code", text(code)),
            ("name", text(code)),
            ("kind", text("money")),
            ("currency", text(&answers.currency)),
        ]));
    }
    for (code, name, kind, in_currency, negative) in ALWAYS {
        let mut pairs = vec![
            ("code", text(code)),
            ("name", text(name)),
            ("kind", text(kind)),
        ];
        if *in_currency {
            pairs.push(("currency", text(&answers.currency)));
        }
        if *negative {
            pairs.push(("allow_negative", Value::Boolean(true)));
        }
        accounts.push(entry(&pairs));
    }
    let mut table = Table::new();
    table.insert("profile".into(), Value::Table(head));
    table.insert("units".into(), Value::Array(units));
    if found.sales {
        let made = |code: &str| {
            accounts
                .iter()
                .any(|account| account.get("code").and_then(Value::as_str) == Some(code))
        };
        let settings: Vec<Value> = SALES_SETTINGS
            .iter()
            .filter(|(_, account)| made(account))
            .map(|(code, account)| entry(&[("code", text(code)), ("value", text(account))]))
            .collect();
        table.insert("setting_values".into(), Value::Array(settings));
    }
    if !locations.is_empty() {
        let mut stock = Table::new();
        stock.insert("locations".into(), Value::Array(locations));
        table.insert("stock".into(), Value::Table(stock));
    }
    table.insert("accounts".into(), Value::Array(accounts));
    toml::to_string(&table).unwrap_or_default()
}

/// When the openings take effect: the start of the day before the first day, at this offset (`+08:00`).
fn opening_time(answers: &Answers, offset: &str) -> String {
    format!("{}T00:00:00{offset}", day_before(&answers.first_day))
}

/// The openings the answers make, each taking effect at the start of the day before the first day, at this offset
/// (`+08:00`).
pub fn openings_of(answers: &Answers, offset: &str) -> Vec<Opening> {
    let at = opening_time(answers, offset);
    answers
        .opening_cash
        .iter()
        .filter_map(|(account, written)| {
            let minor = minor_of(written, &answers.currency).ok()?;
            (minor != 0).then(|| {
                let inputs = json!({
                    "kind": "money",
                    "effective_at": at,
                    "lines": [
                        {"account": "OPENING", "amount_minor": -minor, "currency": answers.currency},
                        {"account": account, "amount_minor": minor, "currency": answers.currency},
                    ],
                });
                Opening {
                    key: format!("setup:{}:opening:{account}", &answers.digest[..32]),
                    inputs: inputs.as_object().cloned().unwrap_or_default(),
                }
            })
        })
        .collect()
}

/// One line's answer to one question, added to the answers so far (`setup.answer`, part 2): the file with it, and the
/// answer as read. An empty line takes the question's default; `tomorrow` is the first day's, by the business's clock.
/// Refused, with this question's faults only, when the line does not answer it: the questions after it may be
/// unanswered still.
pub fn answer_line(
    file: &str,
    question: &str,
    line: &str,
    tomorrow: &str,
) -> Result<(String, Json), Vec<Fault>> {
    let Some(asked) = QUESTIONS.iter().find(|asked| asked.code == question) else {
        let codes: Vec<&str> = QUESTIONS.iter().map(|asked| asked.code).collect();
        return Err(vec![Fault::new(
            "question",
            "",
            format!(
                "{question} is not a question of the set-up: {}",
                codes.join(", ")
            ),
        )]);
    };
    let fault = |what: String| vec![Fault::new(question, "", what)];
    let mut table: Table = if file.trim().is_empty() {
        Table::new()
    } else {
        file.parse().map_err(|problem: toml::de::Error| {
            vec![Fault::new(
                "the file",
                "",
                format!("it is not TOML: {}", problem.message()),
            )]
        })?
    };
    let line = match (line.trim(), asked.default) {
        ("", Given::Nothing) => {
            return Err(fault(format!(
                "{question} has no default: an answer is required ({})",
                asked.form
            )));
        }
        ("", Given::Text(words)) => words.to_string(),
        ("", Given::Tomorrow) => tomorrow.to_string(),
        (given, _) => given.to_string(),
    };
    let words = |line: &str| -> Vec<Value> {
        line.split(|c: char| c == ',' || c.is_whitespace())
            .filter(|word| !word.is_empty())
            .map(|word| Value::String(word.to_string()))
            .collect()
    };
    let value = match asked.shape {
        Shape::Currency | Shape::Date => Value::String(line),
        Shape::Codes | Shape::Roles => Value::Array(words(&line)),
        Shape::Places => Value::Array(
            line.split(';')
                .map(str::trim)
                .filter(|place| !place.is_empty())
                .map(|place| {
                    let (code, name) = place.split_once(char::is_whitespace).unwrap_or((place, ""));
                    let mut entry = Table::new();
                    entry.insert("code".into(), Value::String(code.to_string()));
                    entry.insert("name".into(), Value::String(name.trim().to_string()));
                    Value::Table(entry)
                })
                .collect(),
        ),
        Shape::Amounts => {
            let money: Vec<String> = match table.get("setup").and_then(|head| head.get("money")) {
                Some(Value::Array(codes)) => codes
                    .iter()
                    .filter_map(|code| code.as_str().map(str::to_string))
                    .collect(),
                _ => vec!["CASH".to_string()],
            };
            let mut amounts = Table::new();
            for entry in line
                .split(';')
                .map(str::trim)
                .filter(|entry| !entry.is_empty())
            {
                let parts: Vec<&str> = entry.split_whitespace().collect();
                let (code, amount) = match parts[..] {
                    [code, amount] => (code.to_string(), amount),
                    [amount] if money.len() == 1 => (money[0].clone(), amount),
                    [_] => {
                        return Err(fault(format!(
                            "one amount only when money is kept in one place: name each place, such as CASH 200.00; \
                             {} 0",
                            money.last().map_or("BANK", String::as_str)
                        )));
                    }
                    _ => {
                        return Err(fault(format!(
                            "{entry:?}: a place's code, then its amount, such as CASH 200.00"
                        )));
                    }
                };
                amounts.insert(code, Value::String(amount.to_string()));
            }
            Value::Table(amounts)
        }
    };
    // the questions of the header are in [setup]; the places and the amounts are sections of their own
    if matches!(asked.shape, Shape::Places | Shape::Amounts) {
        table.insert(question.into(), value.clone());
    } else {
        let head = table
            .entry("setup")
            .or_insert_with(|| Value::Table(Table::new()));
        let Value::Table(head) = head else {
            return Err(vec![Fault::new(
                "setup",
                "",
                "[setup] is the answers' header, a table",
            )]);
        };
        head.insert(question.into(), value.clone());
    }
    // a first answer begins the file: its header names its format
    if let Some(Value::Table(head)) = table.get_mut("setup") {
        head.entry("format").or_insert(Value::Integer(FORMAT));
    } else {
        let mut head = Table::new();
        head.insert("format".into(), Value::Integer(FORMAT));
        table.insert("setup".into(), Value::Table(head));
    }
    let text = toml::to_string(&table).unwrap_or_default();
    if let Err(faults) = Answers::parse(&text) {
        let own: Vec<Fault> = faults
            .into_iter()
            .filter(|fault| fault.section == question)
            .collect();
        if !own.is_empty() {
            return Err(own);
        }
    }
    let read = serde_json::to_value(&value).unwrap_or(Json::Null);
    Ok((text, read))
}

/// What whole answers come to (`setup.plan`, part 2).
#[derive(Debug, Clone, PartialEq)]
pub struct SetupPlan {
    /// The answers' digest.
    pub digest: String,
    /// The profile they make, as TOML.
    pub profile: String,
    /// The opening balances.
    pub openings: Vec<Opening>,
    /// The next steps, in `tql`'s words, with the business's own dates.
    pub next: Vec<String>,
}

/// The plan of whole answers, for the business of this name at this offset; or every fault, each named by its question.
pub fn plan_of(file: &str, name: &str, offset: &str) -> Result<SetupPlan, Vec<Fault>> {
    plan_in(file, name, offset, &Found::default())
}

/// The same, in a business as it is found (M8).
pub fn plan_in(
    file: &str,
    name: &str,
    offset: &str,
    found: &Found,
) -> Result<SetupPlan, Vec<Fault>> {
    let answers = Answers::parse(file)?;
    Ok(SetupPlan {
        digest: answers.digest.clone(),
        profile: profile_in(&answers, name, found),
        openings: openings_of(&answers, offset),
        next: next_steps(&answers, offset, found),
    })
}

/// What comes after the set-up, in `tql`'s words: the items, the stock counted before the first day, and the people.
fn next_steps(answers: &Answers, offset: &str, found: &Found) -> Vec<String> {
    let at = opening_time(answers, offset);
    let place = answers
        .locations
        .first()
        .map_or("ROOT", |place| place.code.as_str());
    let mut next = vec![
        "Bring in the items: tql import upload items.csv --kind items; then tql import map --batch <batch> --proposed, \
         tql import preview --batch <batch> and tql import apply --batch <batch>"
            .to_string(),
        // once stock is valued it comes in with its cost, never by a journal of quantities
        if found.stock {
            format!(
                "Bring in the stock on the shelves on the first day ({}), with its cost: tql stock open",
                answers.first_day
            )
        } else {
            format!(
            "Bring in the stock counted before the first day ({}): tql import upload stock.csv --kind \
             opening_balances; then tql import map --batch <batch> --proposed --fixed \"effective_at:{at}\", preview \
             and apply",
            answers.first_day
        )
        },
    ];
    // what the packs ask and these answers do not settle, whatever packs there are
    let settled = |code: &str| found.sales && settles(answers, code);
    for one in found.unset.iter().filter(|one| !settled(&one.code)) {
        let value = match one.shape.as_str() {
            "flag" => "<true or false>",
            _ => "<value>",
        };
        let day = if one.from_a_date {
            " --valid-from <day>"
        } else {
            ""
        };
        next.push(format!(
            "{}: tql setting set --code {} --value {value}{day}",
            one.label, one.code
        ));
    }
    if let Some(file) = found.papers {
        next.push(format!(
            "If the business is registered for tax, install the pack of its papers after the pack of sales: ledgerd pack install {file}. \
             Without it no invoice and no receipt shows the registration number"
        ));
    }
    if !(found.stock && found.sales) {
        next.push(
            "If packs for stock or sales are installed later, apply the same answers once more: tql setup --answers \
             <file> makes what is missing, and nothing twice"
                .to_string(),
        );
    }
    for role in STARTING_ROLES
        .iter()
        .filter(|role| answers.roles.iter().any(|code| code == role.code))
    {
        let (who, units) = if role.at_a_place {
            (format!("{} at {place}", role.who), place)
        } else {
            (role.who.to_string(), "ROOT")
        };
        // the core lets staff read and add customers; what sells comes with the pack of sales
        let who = if role.at_a_place && !found.sales {
            format!("{who}, once the pack of sales is there")
        } else {
            who
        };
        next.push(format!(
            "{who}: tql actor add --code <code> --kind person --display-name \"<name>\"; tql role grant --actor <code> \
             --role {} --units {units}; tql credential issue --actor <code>",
            role.code
        ));
    }
    next
}
