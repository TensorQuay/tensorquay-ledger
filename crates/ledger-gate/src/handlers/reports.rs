//! The business's own measures (milestone M7, task 5b; design `m7-shared-services.md`, "Task 5b in detail").
//!
//! Defining a measure is configuration. Its expression is checked by `ledger-control` against the base measures of
//! the model, in the command's own transaction, before anything is written: it reads base measures and nothing else,
//! and never reaches SQL. A base measure is the installer's: these commands take no aggregate and no column.

use super::*;
use ledger_api::ErrorCode;

const GROUP: &str = "configuration";

/// What a page writes over its column (M8).
fn label() -> InputSpec {
    text(
        "label",
        false,
        "What a page calls it, such as In stock: at most 40 characters; made from its code when not given",
    )
}

/// How a page writes its values (M8). Money needs none: it has its currency.
fn unit() -> InputSpec {
    InputSpec::new(
        "unit",
        InputKind::Choice,
        false,
        "What its values are: percent writes a share of 0.67 as 67 %; none unless given",
    )
    .choices(&["pieces", "percent", "none"])
}

/// `measure.define`: version 1 of a business measure, or its next version.
pub(super) struct DefineMeasure;

impl Handler for DefineMeasure {
    fn info(&self) -> CommandInfo {
        info_measure_define()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let invalid = |why: String| ErrorBody::new(ErrorCode::Invalid, why);
            let code = inputs["code"].as_str().unwrap_or_default();
            let expression = inputs["expression"].as_str().unwrap_or_default();
            if expression.trim().is_empty() {
                return Err(invalid(
                    "a measure needs an expression, such as amount_total / line_count".into(),
                ));
            }
            let (model, _) = crate::reports::model(step.tx, step.business).await?;
            let checked = ledger_control::reports::check_measure(&model, code, expression)
                .map_err(|why| invalid(format!("measure {code}: {why}")))?;
            let mut defined = inputs.clone();
            defined["subject"] = json!(checked.subject);
            let mut done = kernel_call(step.tx, "select control.define_named_measure($1)", defined)
                .await
                .map(Done::of)?;
            // a share worked out times 100 already, and times 100 again on the page
            let plain: String = expression.split_whitespace().collect();
            if inputs["unit"] == "percent" && (plain.contains("100*") || plain.contains("*100")) {
                done.warnings.push(json!({
                    "warning": "measure.percent-of-a-share",
                    "message": format!(
                        "{code} is worked out times 100, and percent writes a share times 100 again: leave out the 100"
                    ),
                }));
            }
            Ok(done)
        })
    }
}

/// `measure.retire`: the live version of a business measure is retired.
pub(super) fn measure_retire() -> Call {
    Call::new(
        info_measure_retire,
        GROUP,
        "select control.retire_measure($1)",
    )
}

/// `measure.install` (task 5e): a base measure of a pack, the installer's own. Over a column of its subject, or over
/// a number field of the line. With its own filter and window (M8, task 8a; decision 0017): read by
/// `ledger-control` against the subject's groupings, in the command's own transaction, and refused in words before
/// anything is written.
pub(super) struct InstallMeasure;

impl Handler for InstallMeasure {
    fn info(&self) -> CommandInfo {
        info_measure_install()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let code = inputs["code"].as_str().unwrap_or_default();
            if inputs.get("filter").is_some() || inputs.get("window").is_some() {
                let (model, _) = crate::reports::model(step.tx, step.business).await?;
                ledger_control::reports::check_filter_and_window(
                    &model,
                    inputs["subject"].as_str().unwrap_or_default(),
                    inputs["filter"].as_str(),
                    inputs["window"].as_str(),
                )
                .map_err(|why| {
                    ErrorBody::new(ErrorCode::Invalid, format!("measure {code}: {why}"))
                })?;
            }
            kernel_call(
                step.tx,
                "select control.install_named_measure($1)",
                inputs.clone(),
            )
            .await
            .map(Done::of)
        })
    }
}

/// `measure.uninstall` (task 5e): a pack's measure retired, the installer's own.
pub(super) fn measure_uninstall() -> Call {
    Call::new(
        info_measure_uninstall,
        GROUP,
        "select control.uninstall_measure($1)",
    )
}

fn info_measure_install() -> CommandInfo {
    CommandInfo {
        name: "measure.install".into(),
        summary: "Install a base measure of a pack (the installer's own command)".into(),
        inputs: vec![
            code("code", true, "The measure's code"),
            code(
                "subject",
                true,
                "The subject it measures, such as journal_line",
            ),
            InputSpec::new("aggregate", InputKind::Choice, true, "How it adds up")
                .choices(&["sum", "count", "min", "max", "avg"]),
            code("column", false, "The column of the subject it reads"),
            text(
                "field",
                false,
                "The field of the line it reads instead of a column, such as line.unit_cost",
            ),
            InputSpec::new(
                "sign",
                InputKind::Choice,
                false,
                "Which values count: any unless given",
            )
            .choices(&["any", "positive", "negative"]),
            InputSpec::new("value_kind", InputKind::Choice, true, "What its value is")
                .choices(&["money", "quantity", "number"]),
            text(
                "filter",
                false,
                "Its own filter, on a grouping of its subject, such as account = BND-CUSTOMERS: added to a question's filters, never in their place",
            ),
            text(
                "window",
                false,
                "Its own days: period (unless given), before_period (the days before the period's first), or trailing:<n>d (the n days to the period's last, or to today while it is running)",
            ),
            label(),
            unit(),
        ],
    }
}

/// `subject.install` (M8, task 6b): a module's report subject, from its domain pack's `subjects` section; the
/// installer's own. Its view is the module's (made by its migration, in the schema `reporting`); the row says which of
/// the view's columns are the day, the units, the party and the item, and which columns it groups by. Run again by an
/// upgrade, it sets the subject anew.
pub(super) fn subject_install() -> Call {
    Call::new(
        info_subject_install,
        GROUP,
        "select control.install_named_subject($1)",
    )
}

/// `subject.retire` (M8, task 6b): a pack's subject taken away with its measures and groupings, unless the business's
/// own measures or saved reports read it; the installer's own.
pub(super) fn subject_retire() -> Call {
    Call::new(
        info_subject_retire,
        GROUP,
        "select control.retire_subject($1)",
    )
}

fn info_subject_install() -> CommandInfo {
    CommandInfo {
        name: "subject.install".into(),
        summary: "Install a report subject of a pack over its module's view (the installer's own command)".into(),
        inputs: vec![
            code("code", true, "The subject's code"),
            code("view", true, "The view it reads, in the schema reporting"),
            code("day_column", true, "The view's column that is a row's day"),
            code("unit_column", true, "The view's column of the unit codes, from the root down"),
            code("party_column", false, "The view's column of the party's id: its fields group"),
            code("item_column", false, "The view's column of the item's id: its fields group"),
            code("variant_column", false, "The view's column of the variant's id: its fields group"),
            code("read_group", true, "The group of the reads that may ask it"),
            InputSpec::new(
                "groupings",
                InputKind::Records,
                true,
                "What it groups by: each code, its kind and the column it reads",
            )
            .fields(vec![
                code("code", true, "The grouping's code"),
                InputSpec::new("kind", InputKind::Choice, true, "What the column is")
                    .choices(&["column", "unit", "day", "month", "year"]),
                code("column", true, "The view's column"),
                label(),
            ]),
        ],
    }
}

fn info_subject_retire() -> CommandInfo {
    CommandInfo {
        name: "subject.retire".into(),
        summary: "Retire a pack's report subject (the installer's own command)".into(),
        inputs: vec![code("code", true, "The subject's code")],
    }
}

fn info_measure_uninstall() -> CommandInfo {
    CommandInfo {
        name: "measure.uninstall".into(),
        summary: "Retire a pack's measure (the installer's own command)".into(),
        inputs: vec![code("code", true, "The measure's code")],
    }
}

/// `report.save` (task 5f): a question kept under a code. It is checked against the model as it is, in the command's
/// own transaction, before anything is written: a report that could not be asked is not saved.
pub(super) struct SaveReport;

impl Handler for SaveReport {
    fn info(&self) -> CommandInfo {
        info_report_save()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let invalid =
                |faults: Vec<String>| ErrorBody::new(ErrorCode::Invalid, faults.join("; "));
            // the question is the inputs of report.query: everything but the report's own code and name
            let mut question = inputs.as_object().cloned().unwrap_or_default();
            question.remove("code");
            question.remove("name");
            let asked = ledger_control::reports::Question::parse(&question).map_err(invalid)?;
            let (model, _) = crate::reports::model(step.tx, step.business).await?;
            let today = crate::reports::today_of(step.tx, step.business).await?;
            ledger_control::reports::build(&model, &asked, step.business, &today)
                .map_err(invalid)?;
            kernel_call(
                step.tx,
                "select control.save_report($1)",
                json!({"code": inputs["code"], "name": inputs["name"], "question": question}),
            )
            .await
            .map(Done::of)
        })
    }
}

/// `report.retire` (task 5f): the live version of a saved report is retired.
pub(super) fn report_retire() -> Call {
    Call::new(
        info_report_retire,
        GROUP,
        "select control.retire_report($1)",
    )
}

fn info_report_save() -> CommandInfo {
    // a saved report keeps the inputs of report.query, under a code and a name
    let mut inputs = vec![
        text(
            "code",
            true,
            "The report's code: lower-case letters, digits, hyphens and underscores",
        ),
        text("name", false, "What the report is called"),
    ];
    inputs.extend(super::reads::question_inputs());
    CommandInfo {
        name: "report.save".into(),
        summary: "Save a question of the reporting model under a code, or its next version".into(),
        inputs,
    }
}

fn info_report_retire() -> CommandInfo {
    CommandInfo {
        name: "report.retire".into(),
        summary: "Retire a saved report".into(),
        inputs: vec![text("code", true, "The report's code")],
    }
}

fn info_measure_define() -> CommandInfo {
    CommandInfo {
        name: "measure.define".into(),
        summary: "Define a measure of the business's own, or its next version: arithmetic over base measures".into(),
        inputs: vec![
            code("code", true, "The measure's code: lower-case letters, digits and underscores"),
            text(
                "expression",
                true,
                "Arithmetic over base measures of one subject, such as amount_total / line_count; money is in minor units",
            ),
            InputSpec::new(
                "places",
                InputKind::Integer,
                false,
                "The decimal places of its value, 0 to 6: 2 unless given",
            ),
            text(
                "empty_note",
                false,
                "The words shown beside an empty value, when it divides by zero, such as No stock in the period",
            ),
            label(),
            unit(),
        ],
    }
}

fn info_measure_retire() -> CommandInfo {
    CommandInfo {
        name: "measure.retire".into(),
        summary: "Retire a measure of the business's own".into(),
        inputs: vec![code("code", true, "The measure's code")],
    }
}
