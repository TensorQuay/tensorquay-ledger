//! What would satisfy a rule (milestone M5, task 6: RUL-006's "the facts that would satisfy it"). A rule refuses, holds
//! or warns when its condition is true; for a condition of one comparison, or several joined by `&&`, the words say
//! what would make it false. Written before the code.

mod support;

use support::checked;

#[test]
fn rul_006_one_comparison_says_its_opposite() {
    for (condition, satisfy) in [
        (
            "amount > 500.00",
            "the amount would have to be at most SGD 500.00",
        ),
        (
            "amount >= 500.00",
            "the amount would have to be under SGD 500.00",
        ),
        ("quantity < 3", "the quantity would have to be at least 3"),
        ("quantity <= 3", "the quantity would have to be over 3"),
        (
            r#"unit_name == "Bugis""#,
            "the unit name would have to be other than \"Bugis\"",
        ),
        (
            "lines.count() > 100",
            "the number of lines would have to be at most 100",
        ),
    ] {
        assert_eq!(
            checked(condition).to_satisfy().as_deref(),
            Some(satisfy),
            "{condition}"
        );
    }
}

#[test]
fn rul_006_comparisons_joined_by_and_say_that_any_one_would_do() {
    assert_eq!(
        checked("amount > 500.00 && quantity >= 3")
            .to_satisfy()
            .as_deref(),
        Some(
            "the amount would have to be at most SGD 500.00, or the quantity would have to be under 3"
        )
    );
}

#[test]
fn rul_006_other_conditions_say_nothing_they_cannot_say_plainly() {
    for condition in [
        "amount > 500.00 || quantity > 3",
        "lines.any(l, l.amount > 100.00)",
        "!(quantity > 3)",
    ] {
        assert_eq!(checked(condition).to_satisfy(), None, "{condition}");
    }
}
