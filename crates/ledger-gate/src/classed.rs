//! What a reader of an answer may not read is left out of it (milestone M8). A command says which parts of its answer are of a
//! field class, beside its inputs (`Handler::classed`), and the gate leaves them out at the one place an answer leaves it,
//! for whoever may not read that class now: first, tried, or sent again. The event keeps them all.

use crate::handlers::{Catalogue, Classed, Moves};
use ledger_api::{ErrorBody, Reply};
use serde_json::Value;
use std::collections::BTreeSet;

/// What goods cost.
pub const COST: &str = "cost";

/// What the kernel adds to the event of any command that moves valued goods: their whole value, before and after. An answer
/// sent again is the event's, so this is a part of every command's answer.
pub(crate) const VALUATION: Classed = Classed {
    class: COST,
    path: "valuation",
};

/// The parts of a command's answer that are of a class. A decision answers with what the held command answered, whichever it
/// is: the parts of them all.
fn parts(catalogue: &Catalogue, command: &str) -> Vec<Classed> {
    let mut parts = vec![VALUATION];
    match catalogue.command(command) {
        Some(handler) if handler.decision().is_some() => {
            parts.extend(catalogue.every_command().flat_map(|held| held.classed()));
        }
        Some(handler) => parts.extend(handler.classed()),
        None => {}
    }
    parts
}

/// Whether an error names what a command moved in money: over a limit, or by a rule of the business on the amount, whichever of
/// its rules that is.
fn names_the_amount(error: &ErrorBody) -> bool {
    let read = |facts: &Value| facts["fact"] == AMOUNT;
    error
        .rule
        .as_ref()
        .is_some_and(|rule| rule.id == ledger_control::LIMIT_AMOUNT)
        || error.facts.get("fact").is_some_and(|fact| fact == AMOUNT)
        || error
            .facts
            .get("rules")
            .and_then(Value::as_array)
            .is_some_and(|rules| rules.iter().any(|rule| read(&rule["facts"])))
}

/// The fact of a rule on an amount.
const AMOUNT: &str = "amount_minor";

/// The amount goes from what a rule read, the bound stays: in the first rule's facts, and in those of each.
fn without_what_rules_read(error: &mut ErrorBody) {
    if error.facts.get("fact").is_some_and(|fact| fact == AMOUNT) {
        error.facts.remove("value");
    }
    for rule in error
        .facts
        .get_mut("rules")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        if rule["facts"]["fact"] == AMOUNT {
            leave_out(&mut rule["facts"], "value");
        }
    }
}

/// Whether an error names an amount with a cost in it: that of the entries written, where the goods' cost stands beside their
/// price.
fn tells_a_cost(catalogue: &Catalogue, command: &str, error: &ErrorBody) -> bool {
    names_the_amount(error)
        && catalogue
            .command(command)
            .is_none_or(|handler| handler.decision().is_some() || handler.moves() == Moves::Written)
}

/// Whether anything in this answer is of a class, so that its reader's classes must be asked.
pub(crate) fn has_some(catalogue: &Catalogue, command: &str, reply: &Reply) -> bool {
    reply
        .error_body()
        .is_some_and(|error| tells_a_cost(catalogue, command, error))
        || reply
            .error_body()
            .is_some_and(|error| error.facts.contains_key(KNOWN))
        || reply.warnings().iter().any(|said| !said[WITHOUT].is_null())
        || reply.result_value().is_some_and(|result| {
            parts(catalogue, command)
                .iter()
                .any(|part| holds(result, part.path))
        })
}

/// The answer without what its reader may not read: left out, not emptied.
pub(crate) fn for_reader(
    catalogue: &Catalogue,
    command: &str,
    mut reply: Reply,
    classes: &BTreeSet<String>,
) -> Reply {
    if let Some(result) = reply.result_mut() {
        for part in parts(catalogue, command) {
            if !classes.contains(part.class) {
                leave_out(result, part.path);
            }
        }
    }
    if let Some(error) = reply.error_mut() {
        say_known(error, classes);
    }
    for said in reply.warnings_mut() {
        reword(said, classes);
    }
    if !classes.contains(COST)
        && let Some(error) = reply.error_mut()
        && tells_a_cost(catalogue, command, error)
    {
        if error
            .rule
            .as_ref()
            .is_some_and(|rule| rule.id == ledger_control::LIMIT_AMOUNT)
        {
            *error = ledger_control::without_the_amount(error);
        }
        without_what_rules_read(error);
    }
    reply
}

/// An event as its reader may read it, in a list of events: what is stored, and its hash, stay as they are.
pub(crate) fn event_for(
    catalogue: &Catalogue,
    mut event: Value,
    classes: &BTreeSet<String>,
) -> Value {
    if event["command"] == RECONCILED && !classes.contains(COST) {
        for difference in event["inputs"]["differences"]
            .as_array_mut()
            .into_iter()
            .flatten()
        {
            without_its_money(difference);
        }
    }
    // a request is of the command it holds: its inputs are that one's
    let command = match event["command"].as_str() {
        Some("approval.request") => &event["result"]["command"],
        _ => &event["command"],
    };
    let command = command.as_str().unwrap_or_default().to_string();
    for part in parts(catalogue, &command) {
        if !classes.contains(part.class) {
            leave_out(&mut event["result"], part.path);
        }
    }
    let given = catalogue
        .command(&command)
        .map(|handler| handler.classed_inputs())
        .unwrap_or_default();
    for part in given {
        if !classes.contains(part.class) {
            leave_out(&mut event["inputs"], part.path);
        }
    }
    // what a held command knew, kept with its request
    if let Some(known) = event["result"].get_mut(KNOWN).and_then(Value::as_array_mut) {
        known.retain(|fact| may_read(fact, classes));
    }
    event
}

/// The nightly comparison's event.
const RECONCILED: &str = "reconcile.report";

/// A difference in money without its figures. Not only of the accounts that value stock: what is received and not billed, and
/// what was lost, stand at cost too. How many pieces differ is no cost.
fn without_its_money(difference: &mut Value) -> bool {
    let of_money = difference["currency"].is_string();
    if of_money {
        for figure in ["balance", "lines", "balance_words", "lines_words"] {
            leave_out(difference, figure);
        }
    }
    of_money
}

/// A task as its reader may read it: one of the nightly comparison names both figures.
pub(crate) fn task_for(mut task: Value, classes: &BTreeSet<String>) -> Value {
    if task["kind"] != "reconcile" || classes.contains(COST) {
        return task;
    }
    if without_its_money(&mut task["subject"]) {
        let named = |name: &str| task["subject"][name].as_str().unwrap_or_default();
        let party = match named("party") {
            "" => String::new(),
            party => format!(" for {party}"),
        };
        let of = match named("sku") {
            "" => named("currency"),
            sku => sku,
        };
        if named("figure") == "worth" {
            let said = format!(
                "What the books hold {of} at doesn't fit what is there. A person finds out why."
            );
            task["sentence"] = Value::from(said);
            return task;
        }
        task["sentence"] = Value::from(format!(
            "The {} balance of {} in {of}{party} isn't what its entries add up to. A person finds out why.",
            named("figure").replace('_', "-"),
            named("account"),
        ));
    }
    task
}

/// Where an error and a request keep what the command knew: `[{"fact", "value", "class", "words"}]`.
pub(crate) const KNOWN: &str = "known";

/// The words of what a command knew that this reader may read.
pub(crate) fn known_to(known: &Value, classes: &BTreeSet<String>) -> Vec<String> {
    known
        .as_array()
        .into_iter()
        .flatten()
        .filter(|fact| may_read(fact, classes))
        .filter_map(|fact| fact["words"].as_str().map(String::from))
        .collect()
}

fn may_read(fact: &Value, classes: &BTreeSet<String>) -> bool {
    fact["class"]
        .as_str()
        .is_none_or(|class| classes.contains(class))
}

/// A refusal or a hold says what its rules read of what the command knew; who may not read an amount is told none.
fn say_known(error: &mut ErrorBody, classes: &BTreeSet<String>) {
    let Some(known) = error.facts.remove(KNOWN) else {
        return;
    };
    let words = known_to(&known, classes);
    if !words.is_empty() {
        error.message = format!("{}; {}", error.message, words.join("; "));
        error.facts.insert(KNOWN.into(), words.into());
    }
    for fact in known.as_array().into_iter().flatten() {
        if !may_read(fact, classes)
            && let Some(name) = fact["fact"].as_str()
            && let Some(rules) = error.facts.get_mut("rules")
        {
            leave_out(rules, &format!("facts.{name}"));
        }
    }
}

/// The name in a warning under which it says how it reads for who may not read a class: `{"class", "message", "fields"}`,
/// with the fields that go. It never leaves the gate.
pub const WITHOUT: &str = "without";

fn reword(said: &mut Value, classes: &BTreeSet<String>) {
    let Some(said) = said.as_object_mut() else {
        return;
    };
    let Some(without) = said.remove(WITHOUT) else {
        return;
    };
    if without["class"]
        .as_str()
        .is_some_and(|class| classes.contains(class))
    {
        return;
    }
    said.insert("message".into(), without["message"].clone());
    for field in without["fields"].as_array().into_iter().flatten() {
        if let Some(field) = field.as_str() {
            said.remove(field);
        }
    }
}

/// A part by its path: names joined by dots, through every record of a list.
fn holds(value: &Value, path: &str) -> bool {
    match value {
        Value::Array(records) => records.iter().any(|record| holds(record, path)),
        Value::Object(fields) => match path.split_once('.') {
            Some((name, rest)) => fields.get(name).is_some_and(|inner| holds(inner, rest)),
            None => fields.contains_key(path),
        },
        _ => false,
    }
}

fn leave_out(value: &mut Value, path: &str) {
    match value {
        Value::Array(records) => records
            .iter_mut()
            .for_each(|record| leave_out(record, path)),
        Value::Object(fields) => match path.split_once('.') {
            Some((name, rest)) => {
                if let Some(inner) = fields.get_mut(name) {
                    leave_out(inner, rest);
                }
            }
            None => {
                fields.remove(path);
            }
        },
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_part_goes_from_every_record_and_leaves_no_trace() {
        let mut answer =
            json!({"lines": [{"sku": "A", "cost_minor": 1}, {"sku": "B"}], "cost_minor": 2});
        assert!(holds(&answer, "lines.cost_minor"));
        leave_out(&mut answer, "lines.cost_minor");
        assert_eq!(
            answer,
            json!({"lines": [{"sku": "A"}, {"sku": "B"}], "cost_minor": 2})
        );
        assert!(!holds(&answer, "lines.cost_minor"));
        leave_out(&mut answer, "returns.cost_minor");
    }

    #[test]
    fn a_rule_s_amount_goes_and_its_bound_stays() {
        let rules = [
            json!({"code": "first", "layer": "module", "facts": {}}),
            json!({"code": "loss", "layer": "business", "fact": "amount_minor", "value": "2637", "over": "1000",
                   "currency": "SGD", "applies_to": "group:stock-losses"}),
        ];
        for order in [[0, 1], [1, 0]] {
            let rules: Vec<Value> = order.iter().map(|n| rules[*n].clone()).collect();
            for mut error in [
                ledger_control::rules::held(&rules),
                ledger_control::rules::refusal(&rules),
            ] {
                assert!(names_the_amount(&error));
                without_what_rules_read(&mut error);
                let said = json!(error.facts).to_string() + &error.message;
                assert!(!said.contains("2637"), "{said}");
                assert!(said.contains("1000"), "{said}");
            }
        }
    }

    #[test]
    fn a_difference_in_pieces_keeps_its_figures() {
        let task = |subject: Value| json!({"kind": "reconcile", "sentence": "says 554.77", "subject": subject});
        let money = task(
            json!({"account": "INVENTORY", "sku": "A", "currency": "SGD", "figure": "valuation", "balance": "55477", "lines": "55377"}),
        );
        let told = task_for(money.clone(), &BTreeSet::new());
        assert_eq!(
            told["sentence"],
            "The valuation balance of INVENTORY in A isn't what its entries add up to. A person finds out why."
        );
        assert!(told["subject"].get("balance").is_none(), "{told}");
        assert_eq!(task_for(money.clone(), &["cost".to_string()].into()), money);
        let worth = task(
            json!({"account": "INVENTORY", "sku": "A", "currency": "SGD", "figure": "worth", "balance": "-8000", "lines": "0"}),
        );
        let told = task_for(worth, &BTreeSet::new());
        assert_eq!(
            told["sentence"],
            "What the books hold A at doesn't fit what is there. A person finds out why."
        );
        assert!(told["subject"].get("balance").is_none(), "{told}");
        let pieces = task(
            json!({"account": "LOC-A", "sku": "A", "figure": "posted", "balance": "5", "lines": "4"}),
        );
        assert_eq!(task_for(pieces.clone(), &BTreeSet::new()), pieces);
    }

    #[test]
    fn a_warning_is_told_in_the_words_for_its_reader() {
        let said = json!({"message": "78.00 is missing", "missing_minor": 7800, "sku": "A",
                          "without": {"class": "cost", "message": "a cost is missing", "fields": ["missing_minor"]}});
        let (mut clerk, mut owner) = (said.clone(), said);
        reword(&mut clerk, &["public".to_string()].into());
        reword(&mut owner, &["cost".to_string()].into());
        assert_eq!(clerk, json!({"message": "a cost is missing", "sku": "A"}));
        assert_eq!(
            owner,
            json!({"message": "78.00 is missing", "missing_minor": 7800, "sku": "A"})
        );
    }

    #[test]
    fn a_warning_alone_is_reason_enough_to_ask_what_its_reader_may_read() {
        let catalogue = Catalogue::core();
        let answer = |warning: Value| Reply::result("c", json!({"sku": "A"})).with_warning(warning);
        assert!(!has_some(
            &catalogue,
            "item.add",
            &answer(json!({"message": "no price"}))
        ));
        let said = answer(json!({"message": "78.00 is missing",
                                 "without": {"class": "cost", "message": "a cost is missing", "fields": []}}));
        assert!(has_some(&catalogue, "item.add", &said));
        // no class at all: also what a reader has whose classes can't be asked
        let told = for_reader(&catalogue, "item.add", said, &BTreeSet::new());
        assert_eq!(told.warnings(), [json!({"message": "a cost is missing"})]);
    }
}
