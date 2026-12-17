//! Tests of evaluation's bounds (milestone M5, task 3): the step limit (EXP-004), every expression ends (EXP-006),
//! the same value every time (RUL-010 and CAL-002 at unit level), and the guard that evaluation does no input or
//! output. Written before the code.

mod support;

use std::collections::BTreeMap;

use ledger_expr::{EvalErrorKind, Facts, Limits, Value, check};
use support::{checked, facts, line, money, number, rows, schema, text};

fn steps(max_steps: usize) -> Limits {
    Limits {
        max_steps,
        ..Limits::default()
    }
}

fn with_lines(count: usize) -> Facts {
    let mut given = facts();
    let lines = (0..count)
        .map(|index| {
            line(
                "tea",
                &format!("{}", index % 7 + 1),
                &format!("{}.25", index % 50),
            )
        })
        .collect();
    given.insert("lines".to_string(), Value::Records(lines));
    given
}

// ---------------------------------------------------------------- EXP-004: the step limit

#[test]
fn exp_004_each_node_is_a_step() {
    let tree = checked("1 + 2");
    assert!(tree.evaluate(&facts(), &rows(), &steps(3)).is_ok());
    let error = tree.evaluate(&facts(), &rows(), &steps(2)).unwrap_err();
    assert_eq!(error.kind, EvalErrorKind::Steps);
    assert!(error.to_string().contains("2 steps"), "{error}");
}

#[test]
fn exp_004_each_line_visited_is_a_step() {
    // The sum, its list, and for each of ten lines: the visit, `l.amount` and `l`. 2 + 3 × 10 = 32.
    let tree = checked("lines.sum(l, l.amount)");
    let given = with_lines(10);
    assert!(tree.evaluate(&given, &rows(), &steps(32)).is_ok());
    let error = tree.evaluate(&given, &rows(), &steps(31)).unwrap_err();
    assert_eq!(error.kind, EvalErrorKind::Steps);
}

#[test]
fn exp_004_each_item_compared_by_in_is_a_step() {
    // `in`, its two sides, the list's three items as nodes, and three items compared: 3 + 3 + 3 = 9.
    let tree = checked("quantity in [1, 2, 3]");
    assert!(tree.evaluate(&facts(), &rows(), &steps(9)).is_ok());
    assert_eq!(
        tree.evaluate(&facts(), &rows(), &steps(8))
            .unwrap_err()
            .kind,
        EvalErrorKind::Steps
    );
}

#[test]
fn exp_004_a_sum_over_sixty_thousand_lines_is_over_the_default_limit() {
    let tree = checked("lines.sum(l, l.amount)");
    let error = tree
        .evaluate(&with_lines(60_000), &rows(), &Limits::default())
        .unwrap_err();
    assert_eq!(error.kind, EvalErrorKind::Steps);
    assert!(error.to_string().contains("100000 steps"), "{error}");
    assert!(
        tree.evaluate(&with_lines(30_000), &rows(), &Limits::default())
            .is_ok()
    );
}

#[test]
fn exp_004_a_function_over_lines_inside_another_is_counted_inside() {
    // Each of 400 lines counts over all 400: 160,000 visits before any node is counted.
    let tree = checked("lines.count(l, lines.count(m, m.amount > l.amount) > 0)");
    let error = tree
        .evaluate(&with_lines(400), &rows(), &Limits::default())
        .unwrap_err();
    assert_eq!(error.kind, EvalErrorKind::Steps);
}

// ---------------------------------------------------------------- EXP-006: every expression ends

/// A small, seeded generator: the same expressions on every run.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len() as u64) as usize]
    }
}

#[derive(Clone, Copy)]
enum Want {
    Bool,
    Number,
    Money,
    Text,
    Date,
}

/// A number that fits beside SGD: at most two places.
fn money_literal(random: &mut Random) -> String {
    match random.below(3) {
        0 => format!("{}", random.below(1000)),
        1 => format!("{}.{:02}", random.below(1000), random.below(100)),
        _ => String::from("0"),
    }
}

fn literal(random: &mut Random) -> String {
    match random.below(4) {
        0 => format!("{}", random.below(1000)),
        1 => format!("{}.{:02}", random.below(1000), random.below(100)),
        2 => String::from("0"),
        _ => format!("0.{:018}", random.below(1_000_000_000_000_000_000)),
    }
}

/// An expression of the wanted type, over the shared schema; `inside` is the variable of an enclosing function over
/// lines, if any.
fn expression(random: &mut Random, want: Want, depth: u32, inside: Option<&str>) -> String {
    let leaf = depth == 0 || random.below(4) == 0;
    let go =
        |random: &mut Random, want: Want| expression(random, want, depth.saturating_sub(1), inside);
    match want {
        Want::Number if leaf => match (inside, random.below(3)) {
            (Some(variable), 0) => format!("{variable}.quantity"),
            (_, 1) => String::from(random.pick(&["quantity", "rate", "lines.count()"])),
            _ => literal(random),
        },
        Want::Number => match random.below(14) {
            0 => format!(
                "({} + {})",
                go(random, Want::Number),
                go(random, Want::Number)
            ),
            1 => format!(
                "({} - {})",
                go(random, Want::Number),
                go(random, Want::Number)
            ),
            2 => format!(
                "({} * {})",
                go(random, Want::Number),
                go(random, Want::Number)
            ),
            3 => format!(
                "({} / {})",
                go(random, Want::Number),
                go(random, Want::Number)
            ),
            4 => format!("-({})", go(random, Want::Number)),
            5 => format!("round({}, {})", go(random, Want::Number), random.below(19)),
            6 => format!(
                "min({}, {})",
                go(random, Want::Number),
                go(random, Want::Number)
            ),
            7 => format!(
                "max({}, {})",
                go(random, Want::Number),
                go(random, Want::Number)
            ),
            8 => format!(
                "years_between({}, {})",
                go(random, Want::Date),
                go(random, Want::Date)
            ),
            9 => format!(
                "days_between({}, {})",
                go(random, Want::Date),
                go(random, Want::Date)
            ),
            10 => format!("lines.sum(x, x.quantity * {})", literal(random)),
            11 => format!(
                "lines.count(x, {})",
                expression(random, Want::Bool, depth.saturating_sub(1), Some("x"))
            ),
            12 => format!("lookup(leave_days, {}).days", go(random, Want::Text)),
            _ => format!(
                "({} / {})",
                go(random, Want::Money),
                go(random, Want::Money)
            ),
        },
        Want::Money if leaf => match (inside, random.below(2)) {
            (Some(variable), 0) => format!("{variable}.amount"),
            _ => String::from("amount"),
        },
        Want::Money => match random.below(9) {
            0 => format!(
                "({} + {})",
                go(random, Want::Money),
                go(random, Want::Money)
            ),
            1 => format!("({} - {})", go(random, Want::Money), money_literal(random)),
            2 => format!(
                "({} * {})",
                go(random, Want::Money),
                go(random, Want::Number)
            ),
            3 => format!(
                "({} / {})",
                go(random, Want::Money),
                go(random, Want::Number)
            ),
            4 => format!("-({})", go(random, Want::Money)),
            5 => format!("round({}, 2)", go(random, Want::Money)),
            6 => format!(
                "min({}, {})",
                go(random, Want::Money),
                go(random, Want::Money)
            ),
            7 => format!(
                "lines.sum(y, {})",
                expression(random, Want::Money, depth.saturating_sub(1), Some("y"))
            ),
            _ => format!(
                "({} ? {} : {})",
                go(random, Want::Bool),
                go(random, Want::Money),
                go(random, Want::Money)
            ),
        },
        Want::Bool if leaf => String::from(random.pick(&["true", "false"])),
        Want::Bool => match random.below(10) {
            0 => format!(
                "({} < {})",
                go(random, Want::Number),
                go(random, Want::Number)
            ),
            1 => format!("({} >= {})", go(random, Want::Money), money_literal(random)),
            2 => format!("({} == {})", go(random, Want::Text), go(random, Want::Text)),
            3 => format!(
                "({} in [{}, {}])",
                go(random, Want::Text),
                go(random, Want::Text),
                go(random, Want::Text)
            ),
            4 => format!("({} <= {})", go(random, Want::Date), go(random, Want::Date)),
            5 => format!("!({})", go(random, Want::Bool)),
            6 => format!("({} && {})", go(random, Want::Bool), go(random, Want::Bool)),
            7 => format!("({} || {})", go(random, Want::Bool), go(random, Want::Bool)),
            8 => format!(
                "lines.all(z, {})",
                expression(random, Want::Bool, depth.saturating_sub(1), Some("z"))
            ),
            _ => format!(
                "lines.any(w, {})",
                expression(random, Want::Bool, depth.saturating_sub(1), Some("w"))
            ),
        },
        Want::Text if leaf => match (inside, random.below(4)) {
            (Some(variable), 0) => format!("{variable}.item"),
            (_, 1) => String::from("unit_name"),
            (_, 2) => String::from("grade"),
            _ => format!("\"{}\"", random.pick(&["A", "B", "C", "Z", "tea", "Bugis"])),
        },
        Want::Text => format!(
            "({} ? {} : {})",
            go(random, Want::Bool),
            go(random, Want::Text),
            go(random, Want::Text)
        ),
        Want::Date if leaf => match random.below(3) {
            0 => String::from("date"),
            1 => String::from("join_date"),
            _ => format!(
                "date(\"{:04}-{:02}-{:02}\")",
                1990 + random.below(50),
                1 + random.below(12),
                1 + random.below(28)
            ),
        },
        Want::Date => format!(
            "min({}, {})",
            go(random, Want::Date),
            go(random, Want::Date)
        ),
    }
}

fn random_facts(random: &mut Random) -> Facts {
    let mut given = facts();
    let count = random.below(16) as usize;
    let lines = (0..count)
        .map(|_| {
            let item = random.pick(&["tea", "cake"]);
            let quantity = format!("{}", random.below(9));
            let amount = format!("{}.{:02}", random.below(500), random.below(100));
            line(item, &quantity, &amount)
        })
        .collect();
    given.insert("lines".to_string(), Value::Records(lines));
    given.insert(
        "quantity".to_string(),
        number(&format!("{}", random.below(40))),
    );
    given.insert(
        "amount".to_string(),
        money(
            "SGD",
            &format!("{}.{:02}", random.below(5000), random.below(100)),
        ),
    );
    given.insert(
        "grade".to_string(),
        text(random.pick(&["A", "B", "C", "Z"])),
    );
    given
}

#[test]
fn exp_006_thousands_of_random_expressions_each_end() {
    let mut random = Random(0x5EED_0005_0003);
    let wants = [
        Want::Bool,
        Want::Number,
        Want::Money,
        Want::Text,
        Want::Date,
    ];
    let (mut values, mut errors) = (0, BTreeMap::<String, usize>::new());
    let mut checked_count = 0;
    while checked_count < 3_000 {
        let want = wants[random.below(5) as usize];
        let text = expression(&mut random, want, 4, None);
        let tree = match check(&text, &schema(), &Limits::default()) {
            Ok(tree) => tree,
            Err(error) if error.to_string().contains("limit") => continue,
            Err(error) => panic!("the generator made a refused expression: {text}\n{error}"),
        };
        checked_count += 1;
        let given = random_facts(&mut random);
        match tree.evaluate(&given, &rows(), &Limits::default()) {
            Ok(_) => values += 1,
            Err(error) => {
                assert!(
                    matches!(
                        error.kind,
                        EvalErrorKind::DivisionByZero
                            | EvalErrorKind::OutOfRange
                            | EvalErrorKind::NoRow
                            | EvalErrorKind::NoRecords
                            | EvalErrorKind::Steps
                    ),
                    "{text}: an unexpected error {error}"
                );
                *errors.entry(format!("{:?}", error.kind)).or_default() += 1;
            }
        }
    }
    assert!(
        values > 2_000,
        "only {values} of 3000 gave a value: {errors:?}"
    );
}

// ---------------------------------------------------------------- RUL-010, CAL-002: the same every time

#[test]
fn rul_010_cal_002_the_same_tree_facts_and_rows_give_the_same_value_a_thousand_times() {
    let mut random = Random(0x5A3E_0010);
    let mut expressions: Vec<String> = include_str!("reference-set.txt")
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| line.split_once("=>").unwrap().0.trim().to_string())
        .collect();
    expressions.push(String::from("lookup(leave_days, \"Z\").days"));
    expressions.push(String::from("quantity / (quantity - 12)"));
    for _ in 0..40 {
        expressions.push(expression(&mut random, Want::Money, 4, None));
    }
    let given = random_facts(&mut random);
    for text in &expressions {
        let Ok(tree) = check(text, &schema(), &Limits::default()) else {
            continue;
        };
        let first = format!("{:?}", tree.evaluate(&given, &rows(), &Limits::default()));
        for _ in 0..1_000 {
            assert_eq!(
                format!("{:?}", tree.evaluate(&given, &rows(), &Limits::default())),
                first,
                "{text}"
            );
        }
    }
}

// ---------------------------------------------------------------- the guard: no input or output in evaluation

const FORBIDDEN: [&str; 9] = [
    "std::fs",
    "std::io",
    "std::net",
    "std::env",
    "std::time",
    "std::process",
    "std::thread",
    "HashMap",
    "HashSet",
];

/// The lines of a text that name a way to reach the world, a clock or an unordered map.
fn impure_in(text: &str) -> Vec<(usize, &'static str)> {
    let mut found = Vec::new();
    for (number, line) in text.lines().enumerate() {
        for name in FORBIDDEN {
            if line.contains(name) {
                found.push((number + 1, name));
            }
        }
    }
    found
}

#[test]
fn rul_010_the_guard_sees_each_way_out() {
    let sample = FORBIDDEN.join("\n");
    let found: Vec<&str> = impure_in(&sample)
        .into_iter()
        .map(|(_, name)| name)
        .collect();
    assert_eq!(found, FORBIDDEN, "every name, each on its own line");
    assert!(impure_in("use std::fmt;\nuse std::collections::BTreeMap;").is_empty());
}

#[test]
fn rul_010_guard_evaluation_does_no_input_or_output() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&source).unwrap() {
        let path = entry.unwrap().path();
        for (line, name) in impure_in(&std::fs::read_to_string(&path).unwrap()) {
            found.push(format!("{}:{line} {name}", path.display()));
        }
    }
    assert!(found.is_empty(), "the crate reaches out: {found:?}");
}
