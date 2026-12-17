//! Tests of the expression language (milestone M5, task 2: cases EXP-004 (the size), EXP-005 (the words), EXP-007
//! (order of operations), parse errors with their position, the whole grammar, a property test, and the guard that
//! no floating point is in the crate). Written before the code.
//!
//! A tree prints back fully bracketed, so the printed form of a parse shows how it was grouped: `2 + 3 * 4` prints
//! `(2 + (3 * 4))`.

use ledger_expr::{Kind, Limits, Node, Span, parse, words};

fn tree(text: &str) -> Node {
    parse(text, &Limits::default())
        .unwrap_or_else(|error| panic!("{text:?} does not parse: {error}"))
}

fn grouped(text: &str) -> String {
    tree(text).to_string()
}

fn refused(text: &str) -> String {
    match parse(text, &Limits::default()) {
        Ok(node) => panic!("{text:?} parsed as {node}"),
        Err(error) => error.to_string(),
    }
}

// ---------------------------------------------------------------- EXP-007: order of operations

#[test]
fn exp_007_times_before_plus_and_brackets_first() {
    assert_eq!(grouped("2 + 3 * 4"), "(2 + (3 * 4))");
    assert_eq!(grouped("(2 + 3) * 4"), "((2 + 3) * 4)");
    assert_eq!(grouped("2 - 3 - 4"), "((2 - 3) - 4)", "left to right");
    assert_eq!(grouped("8 / 4 / 2"), "((8 / 4) / 2)", "left to right");
    assert_eq!(
        grouped("1 < 2 + 3"),
        "(1 < (2 + 3))",
        "sums before comparisons"
    );
}

#[test]
fn exp_007_and_before_or_and_not_over_a_comparison() {
    assert_eq!(grouped("a || b && c"), "(a || (b && c))");
    assert_eq!(grouped("a && b || c"), "((a && b) || c)");
    assert_eq!(
        grouped("!a == b"),
        "!(a == b)",
        "! takes the whole comparison"
    );
    assert_eq!(grouped("x in [1, 2] && y"), "((x in [1, 2]) && y)");
}

#[test]
fn exp_007_minus_takes_a_member_and_the_choice_is_lowest() {
    assert_eq!(grouped("-a.b"), "-a.b");
    assert_eq!(grouped("-a * b"), "(-a * b)");
    assert_eq!(grouped("a && b ? 1 : 2"), "((a && b) ? 1 : 2)");
    assert_eq!(
        grouped("a ? b : c ? d : e"),
        "(a ? b : (c ? d : e))",
        "a choice in a choice groups to the right"
    );
}

// ---------------------------------------------------------------- EXP-004: the size limits

#[test]
fn exp_004_two_thousand_characters_and_no_more() {
    let at_limit = format!("\"{}\"", "a".repeat(1_998));
    assert_eq!(at_limit.chars().count(), 2_000);
    assert!(parse(&at_limit, &Limits::default()).is_ok());
    let over = format!("\"{}\"", "a".repeat(1_999));
    let error = refused(&over);
    assert!(error.contains("2001") && error.contains("2000"), "{error}");
}

#[test]
fn exp_004_characters_are_counted_not_bytes() {
    let wide = format!("\"{}\"", "é".repeat(1_998));
    assert!(wide.len() > 2_000);
    assert!(
        parse(&wide, &Limits::default()).is_ok(),
        "2,000 characters in more bytes"
    );
}

#[test]
fn exp_004_two_hundred_nodes_and_no_more() {
    // a list and its items are each a node
    let at_limit = format!("[{}]", vec!["1"; 199].join(", "));
    assert_eq!(tree(&at_limit).count(), 200);
    let over = format!("[{}]", vec!["1"; 200].join(", "));
    let error = refused(&over);
    assert!(error.contains("201") && error.contains("200"), "{error}");
}

// ---------------------------------------------------------------- EXP-005: the words

#[test]
fn exp_005_each_kind_of_node_says_what_it_does() {
    let set = [
        ("amount > 500.00", "the amount is over 500.00"),
        ("amount >= 500", "the amount is at least 500"),
        ("amount < 5", "the amount is under 5"),
        ("amount <= 5", "the amount is at most 5"),
        ("grade == \"B\"", "the grade is \"B\""),
        ("grade != \"B\"", "the grade is not \"B\""),
        (
            "unit in [\"BUGIS\", \"ORCHARD\"]",
            "the unit is \"BUGIS\" or \"ORCHARD\"",
        ),
        ("unit in units", "the unit is one of the units"),
        ("a && b", "the a and the b"),
        ("a || b", "the a or the b"),
        ("!(amount > 5)", "it is not so that the amount is over 5"),
        ("-amount", "minus the amount"),
        ("amount + tax", "the amount plus the tax"),
        ("amount - tax", "the amount minus the tax"),
        ("amount * 2", "the amount times 2"),
        ("amount / 2", "the amount divided by 2"),
        ("vip ? 0.05 : 0", "0.05 if the vip, otherwise 0"),
        ("employee.grade", "the grade of the employee"),
        ("join_date", "the join date"),
        ("true", "true"),
        ("date(\"2027-01-01\")", "2027-01-01"),
        (
            "years_between(join_date, date(\"2027-01-01\"))",
            "the full years from the join date to 2027-01-01",
        ),
        (
            "days_between(start, end)",
            "the days from the start to the end",
        ),
        (
            "lookup(leave_table, grade)",
            "the row of the leave table for the grade",
        ),
        ("round(rate, 2)", "the rate rounded to 2 places"),
        ("min(a, b)", "the smaller of the a and the b"),
        ("max(a, b)", "the larger of the a and the b"),
        (
            "lines.sum(l, l.amount)",
            "the sum over the lines of the line's amount",
        ),
        ("lines.count()", "the number of lines"),
        ("lines.count() >= 3", "the number of lines is at least 3"),
        (
            "lines.count(l, l.qty > 1)",
            "the number of lines where the line's qty is over 1",
        ),
        (
            "lines.min(l, l.price)",
            "the smallest over the lines of the line's price",
        ),
        (
            "lines.max(l, l.price)",
            "the largest over the lines of the line's price",
        ),
        (
            "lines.all(l, l.qty > 0)",
            "for every line, the line's qty is over 0",
        ),
        (
            "lines.any(l, l.qty > 9)",
            "for some line, the line's qty is over 9",
        ),
        (
            "changed.any(f, f == \"grade\")",
            "for some changed field, the field is \"grade\"",
        ),
    ];
    for (text, sentence) in set {
        assert_eq!(words(&tree(text)), sentence, "the words of {text}");
    }
}

// ---------------------------------------------------------------- parse errors, with their position

#[test]
fn a_parse_error_names_its_line_and_column() {
    let cases = [
        ("", "line 1, column 1: expected a value, found the end"),
        ("+", "line 1, column 1: expected a value, found `+`"),
        (
            "1 +",
            "line 1, column 4: expected a value after `+`, found the end",
        ),
        ("(1 + 2", "line 1, column 7: expected `)`, found the end"),
        ("\"abc", "line 1, column 1: the text is not closed"),
        ("1 # 2", "line 1, column 3: an unknown character `#`"),
        ("1 2", "line 1, column 3: expected the end, found `2`"),
        (
            "1 +\n * 2",
            "line 2, column 2: expected a value after `+`, found `*`",
        ),
        ("f(1,", "line 1, column 5: expected a value, found the end"),
        (
            "a.",
            "line 1, column 3: expected a name after `.`, found the end",
        ),
        ("[1, 2", "line 1, column 6: expected `]`, found the end"),
        ("a ? b", "line 1, column 6: expected `:`, found the end"),
        ("1.", "line 1, column 3: expected a digit after `.`"),
        (
            "0.1234567890123456789",
            "line 1, column 1: a number has at most 18 decimals",
        ),
        ("é +", "line 1, column 1: an unknown character `é`"),
    ];
    for (text, error) in cases {
        assert_eq!(refused(text), error, "the error of {text:?}");
    }
}

#[test]
fn a_comparison_is_not_chained() {
    assert_eq!(
        refused("1 < 2 < 3"),
        "line 1, column 7: expected the end, found `<`"
    );
}

// ---------------------------------------------------------------- the whole grammar

#[test]
fn numbers_keep_their_digits_and_their_scale() {
    assert_eq!(
        tree("12.50").kind,
        Kind::Number {
            units: 1_250,
            scale: 2
        }
    );
    assert_eq!(tree("0.1").kind, Kind::Number { units: 1, scale: 1 });
    assert_eq!(
        tree("500").kind,
        Kind::Number {
            units: 500,
            scale: 0
        }
    );
    assert_eq!(grouped("12.50"), "12.50", "the scale is kept when printed");
}

#[test]
fn text_takes_escaped_quotes_and_backslashes() {
    assert_eq!(
        tree(r#""say \"hi\"""#).kind,
        Kind::Text(String::from("say \"hi\""))
    );
    assert_eq!(tree(r#""a\\b""#).kind, Kind::Text(String::from("a\\b")));
    assert_eq!(grouped(r#""say \"hi\"""#), r#""say \"hi\"""#);
    assert!(refused(r#""a\qb""#).contains("an unknown escape"));
}

#[test]
fn lists_calls_member_calls_and_members() {
    assert_eq!(grouped("[]"), "[]");
    assert_eq!(grouped("[1, 2, 3]"), "[1, 2, 3]");
    assert_eq!(grouped("lines.count()"), "lines.count()");
    assert_eq!(
        grouped("lines.sum(l, l.amount * 2)"),
        "lines.sum(l, (l.amount * 2))"
    );
    assert_eq!(grouped("employee.unit.code"), "employee.unit.code");
    assert_eq!(grouped("max(1, min(2, 3))"), "max(1, min(2, 3))");
    assert_eq!(grouped("true && false"), "(true && false)");
}

#[test]
fn every_node_keeps_the_span_of_its_text() {
    let node = tree("a + bb * 3");
    assert_eq!(node.span, Span { start: 0, end: 10 });
    let Kind::Binary { right, .. } = &node.kind else {
        panic!("{node}")
    };
    assert_eq!(right.span, Span { start: 4, end: 10 }, "bb * 3");
}

// ---------------------------------------------------------------- a property test

/// A small generator of our own: the crate takes nothing from outside the standard library.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn random_tree(r: &mut Random, depth: u32) -> String {
    let leaf = depth == 0 || r.below(3) == 0;
    if leaf {
        return match r.below(5) {
            0 => format!("{}", r.below(1_000)),
            1 => format!("{}.{:02}", r.below(100), r.below(100)),
            2 => String::from(["amount", "grade", "unit", "join_date"][r.below(4) as usize]),
            3 => String::from(["\"BUGIS\"", "\"a \\\"b\\\"\"", "\"\""][r.below(3) as usize]),
            _ => String::from(if r.below(2) == 0 { "true" } else { "false" }),
        };
    }
    let d = depth - 1;
    match r.below(8) {
        0 => format!("!{}", random_tree(r, d)),
        1 => format!("-{}", random_tree(r, d)),
        2 => format!(
            "({} ? {} : {})",
            random_tree(r, d),
            random_tree(r, d),
            random_tree(r, d)
        ),
        3 => format!("[{}, {}]", random_tree(r, d), random_tree(r, d)),
        4 => format!("max({}, {})", random_tree(r, d), random_tree(r, d)),
        5 => format!("lines.sum(l, {})", random_tree(r, d)),
        _ => {
            let op = [
                "||", "&&", "==", "!=", "<", "<=", ">", ">=", "in", "+", "-", "*", "/",
            ][r.below(13) as usize];
            format!("({} {op} {})", random_tree(r, d), random_tree(r, d))
        }
    }
}

#[test]
fn a_thousand_random_trees_print_and_parse_back_the_same() {
    let mut r = Random(0x5EED_1EDE_0005);
    let mut checked = 0;
    for _ in 0..1_000 {
        let text = random_tree(&mut r, 4);
        // a text the grammar refuses (`!` before `!`, a comparison of comparisons) is not a tree; it is skipped
        let Ok(first) = parse(&text, &Limits::default()) else {
            continue;
        };
        let printed = first.to_string();
        let again = parse(&printed, &Limits::default()).unwrap_or_else(|error| {
            panic!("{text} printed as {printed}, which does not parse: {error}")
        });
        assert_eq!(again, first, "{text} -> {printed}");
        assert_eq!(again.to_string(), printed, "the printed form is stable");
        checked += 1;
    }
    assert!(checked > 500, "most random trees are trees: {checked}");
}

#[test]
fn a_thousand_random_strings_never_panic_and_name_a_place_in_the_text() {
    let alphabet: Vec<char> = "abl12 .,()[]\"?:!-+*/<>=&|in\\\n#é".chars().collect();
    let mut r = Random(0xBAD_5EED_0005);
    for _ in 0..1_000 {
        let length = r.below(80) as usize;
        let text: String = (0..length)
            .map(|_| alphabet[r.below(alphabet.len() as u64) as usize])
            .collect();
        if let Err(error) = parse(&text, &Limits::default()) {
            let lines: Vec<&str> = text.split('\n').collect();
            assert!(
                error.at.line >= 1 && error.at.line <= lines.len(),
                "{text:?}: {error}"
            );
            let width = lines[error.at.line - 1].chars().count();
            assert!(
                error.at.column >= 1 && error.at.column <= width + 1,
                "{text:?}: {error}"
            );
        }
    }
}

// ---------------------------------------------------------------- the guard: no floating point in the crate

/// The lines of a text that name a floating-point type, as a word (not as part of a longer name).
fn floats_in(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    for (number, line) in text.lines().enumerate() {
        for word in line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if word == "f32" || word == "f64" {
                found.push(number + 1);
            }
        }
    }
    found
}

#[test]
fn exp_003_the_guard_sees_both_floating_point_types() {
    let sample = "let a: f32 = 0;\nlet b: f64 = 0;\nlet f64_rate = 1;\nlet c: u128 = 0;";
    assert_eq!(
        floats_in(sample),
        [1, 2],
        "both types, and not a longer name"
    );
}

#[test]
fn exp_003_guard_no_floating_point_type_in_the_crate() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&source).unwrap() {
        let path = entry.unwrap().path();
        for line in floats_in(&std::fs::read_to_string(&path).unwrap()) {
            found.push(format!("{}:{line}", path.display()));
        }
    }
    assert!(found.is_empty(), "floating point in the crate: {found:?}");
}
