//! Rate tables and calculations (milestone M5, task 8; design sections 5.4, 6.6 and "Task 8 in detail").
//!
//! Defining a table, a row or a calculation is configuration. Posting a calculation writes an entry, as a journal
//! does: `calculation.post` reads what the calculation declares as of a day, computes it with `ledger-control`,
//! posts the value, and keeps the derivation of where it came from.

use super::*;
use ledger_api::ErrorCode;

const GROUP: &str = "configuration";
/// `calculation.post` writes an entry: it is a journal's command, as holds and moved documents are.
const POSTING: &str = "journal";

pub(super) fn ratetable_define() -> Call {
    Call::new(
        info_ratetable_define,
        GROUP,
        "select control.define_rate_table($1)",
    )
}

pub(super) fn raterow_set() -> Call {
    Call::new(info_raterow_set, GROUP, "select control.set_rate_row($1)")
}

/// `calculation.define`: a version of a calculation, its formula checked against only what it declares (CAL-010).
pub(super) struct DefineCalculation;

fn names(list: &Value) -> Vec<String> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

impl Handler for DefineCalculation {
    fn info(&self) -> CommandInfo {
        info_calculation_define()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let fields = names(&inputs["fields"]);
            let tables = names(&inputs["tables"]);
            let found = kernel_call(
                step.tx,
                "select control.calculation_schema($1)",
                json!({"record_type": inputs["record_type"], "fields": fields, "tables": tables}),
            )
            .await?;
            let invalid = |why: String| ErrorBody::new(ErrorCode::Invalid, why);
            let schema =
                ledger_control::calculations::schema(&fields, &tables, &found).map_err(invalid)?;
            ledger_control::calculations::check_formula(
                inputs["formula"].as_str().unwrap_or_default(),
                &schema,
            )
            .map_err(invalid)?;
            kernel_call(
                step.tx,
                "select control.define_calculation($1)",
                inputs.clone(),
            )
            .await
            .map(Done::of)
        })
    }
}

/// `calculation.post`: a calculation run for a party as of a day, its value posted as an entry, and its derivation
/// kept (CAL-003).
pub(super) struct PostCalculation;

impl Handler for PostCalculation {
    fn info(&self) -> CommandInfo {
        info_calculation_post()
    }

    fn group(&self) -> &'static str {
        POSTING
    }

    fn moves(&self) -> super::Moves {
        super::Moves::Written
    }

    /// The balances it moves: the account credited, under the party, and the one it comes from.
    fn reads(&self, inputs: &Value) -> ReadSet {
        let mut reads = ReadSet::default();
        let sku = inputs["sku"].as_str();
        if let Some(to) = inputs["to"].as_str() {
            reads.balance(to, sku, None, inputs["for"].as_str());
        }
        if let Some(from) = inputs["from"].as_str() {
            reads.balance(from, sku, None, None);
        }
        reads
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let (context, computed) = computed_for(
                step.tx,
                &inputs["calculation"],
                &inputs["for"],
                &inputs["as_of"],
            )
            .await?;
            let posting = json!({"to": inputs["to"], "from": inputs["from"], "sku": inputs["sku"]});
            let value = (
                computed.value.to_string(),
                computed.value.negated().to_string(),
            );
            let (posted, derivation) =
                post_value(step.tx, &context, &computed, &value, &posting, None).await?;
            let calculation = &context["calculation"];
            Ok(Done::of(json!({
                "value": computed.value.to_string(),
                "entry_id": posted["entry_id"],
                "derivation": {
                    "id": derivation["derivation"],
                    "calculation": calculation["code"],
                    "version": calculation["version"],
                    "party": context["party"]["code"],
                    "party_version": context["party"]["version_then"],
                    "as_of": context["as_of"],
                    "rows": computed.rows.iter().map(|row| json!({
                        "table": row["table"], "keys": row["keys"], "valid_from": row["valid_from"],
                    })).collect::<Vec<_>>(),
                },
            })))
        })
    }

    fn lands_first<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        let accounts = ["from", "to"]
            .iter()
            .filter_map(|name| inputs[*name].as_str())
            .collect();
        Box::pin(entry_lands(step, None, accounts))
    }
}

/// A calculation computed for a party as of a day: what the database read, and the value. An error of the formula
/// refuses the command, naming the calculation, the party and the day (exit 2).
async fn computed_for(
    tx: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    calculation: &Value,
    party: &Value,
    as_of: &Value,
) -> Result<(Value, ledger_control::calculations::Computed), ErrorBody> {
    let context = kernel_call(
        tx,
        "select control.calculation_context($1)",
        json!({"calculation": calculation, "for": party, "as_of": as_of}),
    )
    .await?;
    let computed = ledger_control::calculations::compute(&context).map_err(|why| {
        ErrorBody::new(
            ErrorCode::Refused,
            format!(
                "{} could not be computed for {} on {}: {why}",
                context["calculation"]["code"].as_str().unwrap_or_default(),
                context["party"]["code"].as_str().unwrap_or_default(),
                context["as_of"].as_str().unwrap_or_default(),
            ),
        )
        .with_rule("calculation.evaluate", "kernel")
    })?;
    Ok((context, computed))
}

/// A value posted as an entry between the posting's accounts (`to` under the party), and its derivation kept: what it
/// read (each version of the party, each row), what it posted, the values read, and for an adjustment the value it
/// adjusts and its cause.
async fn post_value(
    tx: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    context: &Value,
    computed: &ledger_control::calculations::Computed,
    value: &(String, String),
    posting: &Value,
    adjusting: Option<(&Value, &Value)>,
) -> Result<(Value, Value), ErrorBody> {
    let party = &context["party"];
    let posted = kernel_call(
        tx,
        "select kernel.post_entry($1)",
        json!({
            "kind": "quantity",
            "effective_at": context["effective_at"],
            "lines": [
                {"account": posting["from"], "sku": posting["sku"], "quantity": value.1},
                {"account": posting["to"], "sku": posting["sku"], "quantity": value.0, "party": party["code"]},
            ],
        }),
    )
    .await?;
    // what it read: each version of the party it used, and each row
    let mut reads: Vec<Value> = computed
        .versions
        .iter()
        .map(|version| json!({"kind": "party_version", "id": party["id"], "version": version}))
        .collect();
    reads.extend(
        computed
            .rows
            .iter()
            .map(|row| json!({"kind": "rate_row", "id": row["id"]})),
    );
    let (adjusts, cause) = adjusting.unwrap_or((&Value::Null, &Value::Null));
    let derivation = kernel_call(
        tx,
        "select control.record_derivation($1)",
        json!({
            "calculation": context["calculation"]["code"], "version": context["calculation"]["version"],
            "party_id": party["id"], "as_of": context["as_of"], "value": value.0, "reads": reads,
            "posting": posting,
            "inputs": computed.inputs,
            "adjusts": adjusts, "cause": cause,
        }),
    )
    .await?;
    Ok((posted, derivation))
}

/// `calculation.recheck`: each value whose inputs may have changed computed again, and by its calculation's policy
/// adjusted (the difference posted, naming its cause), kept, or flagged for a person (CAL-004 to 007, 011, 012, 015).
/// The job runs it after a command that changed an input; a person may run it, or preview it with a dry run.
pub(super) struct RecheckCalculations;

impl Handler for RecheckCalculations {
    fn info(&self) -> CommandInfo {
        info_calculation_recheck()
    }

    fn group(&self) -> &'static str {
        POSTING
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let found =
                kernel_call(step.tx, "select control.recheck_values($1)", inputs.clone()).await?;
            let mut done = Vec::new();
            for value in found["values"].as_array().into_iter().flatten() {
                // the value locked until this transaction ends, and what was posted for it read after the lock, so
                // that two rechecks at once adjust it once
                let locked = kernel_call(
                    step.tx,
                    "select control.lock_value($1)",
                    value["first"].clone(),
                )
                .await?;
                let (context, computed) = computed_for(
                    step.tx,
                    &value["calculation"],
                    &value["party"],
                    &value["as_of"],
                )
                .await?;
                let posted: Vec<Value> = locked["posted"].as_array().cloned().unwrap_or_default();
                let change = ledger_control::calculations::difference(computed.value, &posted)
                    .map_err(|why| ErrorBody::new(ErrorCode::Error, why))?;
                let what = if change.zero {
                    "unchanged"
                } else {
                    match value["policy"].as_str() {
                        Some("adjust") => {
                            post_value(
                                step.tx,
                                &context,
                                &computed,
                                &(change.difference.clone(), change.negated.clone()),
                                &value["posting"],
                                Some((&value["first"], &value["cause"])),
                            )
                            .await?;
                            "adjusted"
                        }
                        Some("flag") => {
                            kernel_call(
                                step.tx,
                                "select control.flag_value($1)",
                                json!({
                                    "derivation": value["first"], "calculation": value["calculation"],
                                    "party": value["party"], "as_of": value["as_of"],
                                    "posted": change.posted, "now": computed.value.to_string(),
                                }),
                            )
                            .await?;
                            "flagged"
                        }
                        _ => "kept",
                    }
                };
                done.push(json!({
                    "derivation": value["first"], "calculation": value["calculation"], "party": value["party"],
                    "as_of": value["as_of"], "posted": change.posted, "now": computed.value.to_string(),
                    "difference": change.difference, "done": what, "cause": value["cause"],
                }));
            }
            Ok(Done::of(json!({ "values": done })))
        })
    }
}

/// `task.close`: an open task closed with a note.
pub(super) fn task_close() -> Call {
    Call::new(info_task_close, GROUP, "select control.close_task($1)")
}

/// `calculation.explain`: one value, or the chain behind a balance, each with its formula in words (CAL-008, 013,
/// 014).
pub(super) fn calculation_explain() -> super::reads::Read {
    super::reads::Read::new(
        info_calculation_explain,
        "journal-read",
        |gate, principal, inputs| {
            Box::pin(async move {
                let mut tx = gate.session(principal).await?;
                let found = kernel_call(
                    &mut tx,
                    "select control.explain($1)",
                    Value::Object(inputs.clone()),
                )
                .await?;
                if found.get("one").is_some() {
                    return Ok(in_words(&found["one"]));
                }
                Ok(json!({
                    "chain": found["chain"].as_array().into_iter().flatten().map(in_words).collect::<Vec<_>>(),
                    "total": found["total"],
                }))
            })
        },
    )
}

/// A value explained, its formula said in words, as the version that made it declares.
fn in_words(explained: &Value) -> Value {
    let mut out = explained.clone();
    let words = ledger_control::calculations::schema(
        &names(&explained["fields"]),
        &names(&explained["tables"]),
        &explained["schema"],
    )
    .and_then(|schema| {
        ledger_control::calculations::check_formula(
            explained["formula"].as_str().unwrap_or_default(),
            &schema,
        )
    })
    .map(|checked| checked.words())
    .unwrap_or_else(|_| {
        explained["formula"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    });
    if let Some(object) = out.as_object_mut() {
        object.remove("schema");
        object.insert("words".into(), json!(words));
    }
    out
}

/// `raterow.find`: the row of a table and keys on a day, or none (CAL-001).
pub(super) fn raterow_find() -> super::reads::Read {
    super::reads::Read::new(
        info_raterow_find,
        "master-data-read",
        |gate, principal, inputs| {
            Box::pin(async move {
                let mut tx = gate.session(principal).await?;
                let row = kernel_call(
                    &mut tx,
                    "select control.find_rate_row($1)",
                    Value::Object(inputs.clone()),
                )
                .await?;
                Ok(json!({ "row": row }))
            })
        },
    )
}

fn info_ratetable_define() -> CommandInfo {
    CommandInfo {
        name: "ratetable.define".into(),
        summary: "Define a rate table: its keys and values, each named with a type (text, number or date)".into(),
        inputs: vec![
            code(
                "code",
                true,
                "The table's code: lower-case letters, digits and underscores, as a formula names it",
            ),
            text("name", true, "What it holds, in words"),
            InputSpec::new(
                "keys",
                InputKind::Pairs,
                true,
                "Its keys, each a name and a type, such as {\"grade\": \"text\"}",
            ),
            InputSpec::new(
                "values",
                InputKind::Pairs,
                true,
                "Its values, each a name and a type, such as {\"days\": \"number\"}",
            ),
        ],
    }
}

fn info_raterow_set() -> CommandInfo {
    CommandInfo {
        name: "raterow.set".into(),
        summary: "A row of a rate table from a day: the open row of the same keys ends the day before; rows never overlap".into(),
        inputs: vec![
            code("table", true, "The rate table"),
            InputSpec::new("keys", InputKind::Pairs, true, "The row's keys, by name"),
            InputSpec::new("values", InputKind::Pairs, true, "The row's values, by name, written as text"),
            InputSpec::new("valid_from", InputKind::Date, true, "Its first day"),
            InputSpec::new("valid_to", InputKind::Date, false, "Its last day; open when not given"),
        ],
    }
}

fn info_raterow_find() -> CommandInfo {
    CommandInfo {
        name: "raterow.find".into(),
        summary: "The row of a rate table for some keys on a day, or none".into(),
        inputs: vec![
            code("table", true, "The rate table"),
            InputSpec::new("keys", InputKind::Pairs, true, "The keys, by name"),
            InputSpec::new("on", InputKind::Date, true, "The day"),
        ],
    }
}

/// `calculation.retire`: the installer's, when a pack is removed (M8).
pub(super) fn calculation_retire() -> Call {
    Call::new(
        info_calculation_retire,
        GROUP,
        "select control.retire_calculation($1)",
    )
}

fn info_calculation_retire() -> CommandInfo {
    CommandInfo {
        name: "calculation.retire".into(),
        summary:
            "The installer's: a pack's calculation goes with the pack, refused once it gave a value"
                .into(),
        inputs: vec![code("code", true, "The calculation")],
    }
}

fn info_calculation_define() -> CommandInfo {
    CommandInfo {
        name: "calculation.define".into(),
        summary: "Define a calculation, or its next version from a later day: a formula that reads only the fields and tables it declares".into(),
        inputs: vec![
            code("code", true, "The calculation's code: lower-case letters, digits and underscores"),
            text("formula", true, "The expression: reads record.<field>, period.start, period.end, as_of and lookup(<table>, ...)"),
            InputSpec::new("record_type", InputKind::Choice, true, "What it is computed for").choices(&["party"]),
            InputSpec::new("fields", InputKind::Codes, false, "The fields of the record it reads"),
            InputSpec::new("tables", InputKind::Codes, false, "The rate tables it reads"),
            InputSpec::new("period", InputKind::Choice, true, "The period it computes for").choices(&["year"]),
            InputSpec::new("output_scale", InputKind::Integer, true, "The decimal places of its value, 0 to 4"),
            InputSpec::new("on_input_change", InputKind::Choice, true, "When an input changes after a value is posted: adjust, keep or flag")
                .choices(&["adjust", "keep", "flag"]),
            InputSpec::new("valid_from", InputKind::Date, true, "The first day this version is in force"),
        ],
    }
}

fn info_calculation_post() -> CommandInfo {
    CommandInfo {
        name: "calculation.post".into(),
        summary: "Run a calculation for a party as of a day and post its value as an entry, with where it came from".into(),
        inputs: vec![
            code("calculation", true, "The calculation"),
            code("for", true, "The party it is computed for"),
            InputSpec::new("as_of", InputKind::Date, true, "The day it is computed as of"),
            code("to", true, "The account credited, under the party"),
            code("from", true, "The account it comes from"),
            code("sku", true, "The variant counted, such as LEAVE-DAY"),
        ],
    }
}

fn info_calculation_recheck() -> CommandInfo {
    CommandInfo {
        name: "calculation.recheck".into(),
        summary: "Compute values again whose inputs may have changed; adjust, keep or flag each by its calculation's policy (--dry-run to preview)".into(),
        inputs: vec![
            text("cause", false, "The event that changed an input: its parties' values, or those of the tables it closed a row of"),
            code("party", false, "Only this party's values"),
            code("calculation", false, "Only this calculation's values"),
        ],
    }
}

fn info_task_close() -> CommandInfo {
    CommandInfo {
        name: "task.close".into(),
        summary: "Close an open task with a note".into(),
        inputs: vec![
            text("task", true, "The task's id"),
            text("note", true, "What was decided"),
        ],
    }
}

fn info_calculation_explain() -> CommandInfo {
    CommandInfo {
        name: "calculation.explain".into(),
        summary: "Explain a value: its formula, version and the values it read; or the chain of values behind a balance".into(),
        inputs: vec![
            text("derivation", false, "One value, by its derivation's id"),
            code("account", false, "A balance: its account"),
            code("party", false, "A balance: its party"),
            code("sku", false, "A balance: its variant"),
        ],
    }
}
