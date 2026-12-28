//! An import's steps (milestone M7, task 6; design `m7-shared-services.md`, "Task 6 in detail").
//!
//! The service never sees a file: `tql import upload` reads it on the person's machine and sends its rows, in parts.
//! Bringing records in is master data: who may add the records may bring them in. An event of an upload keeps which
//! rows its part carried, and no cell: rows hold names and phone numbers.

use super::*;
use ledger_api::ErrorCode;
use ledger_control::imports::{ImportKind, Mapping, Target, check, misfit, propose, target_of};

const GROUP: &str = "master-data";

/// The most columns a file may have, the most rows, and the longest value, in characters: `tql` reads to the same.
const MAX_COLUMNS: usize = 200;
const MAX_ROWS: i64 = 100_000;
const MAX_CELL: usize = 10_000;

/// What only the first part of an upload says.
const OF_THE_FIRST_PART: [&str; 5] = ["kind", "file_name", "file_digest", "headers", "total_rows"];

/// `import.upload`: a part of a file's rows. The first part makes the batch; a further part names it.
pub(super) fn import_upload(kinds: &[ImportKind]) -> Call {
    Call::new(
        || info_import_upload(kinds),
        GROUP,
        "select control.upload_import($1)",
    )
    .checked(check_upload)
    // the first part's, which makes the batch
    .showing(&["kind", "file_name", "file_digest", "headers", "total_rows"])
    .keeping(kept_of_upload)
}

/// `import.preview` (task 6c): the batch is previewed, once the last row has been looked at. The rows themselves are
/// looked at by `ledger-services` (`Gate::import_plan`, then each row's command as a dry run); this command marks the
/// batch, and is refused for a page that does not reach the last row. Its event keeps the batch, the mapping's digest
/// and the number of rows: no cell, no reason, no count of outcomes.
pub(super) fn import_preview() -> Call {
    Call::new(
        info_import_preview,
        GROUP,
        "select control.preview_import($1)",
    )
    .checked(|request| crate::imports::page_of(&request.inputs).map(|_| ()))
    .keeping(|inputs, result| {
        json!({"batch": inputs["batch"], "mapping_digest": result["mapping_digest"],
               "total_rows": result["total_rows"]})
    })
}

fn info_import_preview() -> CommandInfo {
    CommandInfo {
        name: "import.preview".into(),
        summary: "What each row of a mapped batch would do, a page at a time (tql import preview --batch <batch>)"
            .into(),
        inputs: vec![
            text("batch", true, "The batch"),
            InputSpec::new("after", InputKind::Integer, false, "The rows after this one; 0 when not given"),
            InputSpec::new("limit", InputKind::Integer, false, "How many rows: 1000 when not given, 1000 at most"),
            text(
                "mapping_digest",
                false,
                "The digest of the mapping the rows were looked at with: the batch is marked only if it is still that",
            ),
        ],
    }
}

/// `profile.apply` (task 7a): the record of a company profile applied, after its steps, which `ledger-services` runs,
/// each the person's own command. The event keeps the profile's name and digest, not the profile.
pub(super) fn profile_apply() -> Call {
    Call::new(
        info_profile_apply,
        "configuration",
        "select control.applied_profile($1)",
    )
    .keeping(|_inputs, result| json!({"name": result["name"], "digest": result["digest"]}))
}

fn info_profile_apply() -> CommandInfo {
    CommandInfo {
        name: "profile.apply".into(),
        summary: "Set the business up from a company profile: each entry its own command (tql profile apply <file>)"
            .into(),
        inputs: vec![
            text("profile", true, "The profile, as the TOML of tql profile export"),
            text("name", false, "Its name (given by the service)"),
            text("digest", false, "Its digest (given by the service)"),
        ],
    }
}

/// `import.cancel` (task 6e): a batch none of whose rows is applied yet is cancelled; every step after refuses it.
pub(super) fn import_cancel() -> Call {
    Call::new(
        info_import_cancel,
        GROUP,
        "select control.cancel_import($1)",
    )
}

fn info_import_cancel() -> CommandInfo {
    CommandInfo {
        name: "import.cancel".into(),
        summary: "Cancel a batch before any of it is applied".into(),
        inputs: vec![text("batch", true, "The batch")],
    }
}

/// `import.close` (M8): a batch partly applied is ended as it is, and its rows go. Every row is looked at once more in this
/// transaction, so the answer says what is left undone now: rows that failed, and rows that wait for approval, whose
/// requests go on by themselves.
pub(super) struct CloseImport;

impl Handler for CloseImport {
    fn info(&self) -> CommandInfo {
        CommandInfo {
            name: "import.close".into(),
            summary: "End a file some of whose rows are applied: the rest is left undone, and its rows are deleted"
                .into(),
            inputs: vec![text("batch", true, "The batch")],
        }
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let code = inputs["batch"].as_str().unwrap_or_default();
            let mut rows = Vec::new();
            let total: Option<i32> = sqlx::query_scalar(
                "select b.total_rows from control.import_batch b where b.business_id = $1::uuid and b.code = $2",
            )
            .bind(step.business)
            .bind(code)
            .fetch_optional(&mut **step.tx)
            .await
            .map_err(database)?;
            // page by page of the file: a group's rows come with its first, so what a page answers is no measure of how far it is.
            // What is ended without having been booked asks nobody and marks nothing
            let (total, mut after) = (i64::from(total.unwrap_or_default()), 0);
            while after < total {
                rows.extend(
                    crate::imports::outcomes_in(
                        step.tx,
                        step.modules,
                        step.business,
                        code,
                        (after, 1000),
                        false,
                    )
                    .await?,
                );
                after += 1000;
            }
            kernel_call(
                step.tx,
                "select control.close_import($1)",
                json!({"batch": code, "rows": rows}),
            )
            .await
            .map(Done::of)
        })
    }
}

/// `import.apply` (task 6d): the record of a page applied. The rows themselves are run by `ledger-services`, each its
/// own command as the caller; this command does not take the service's word for what came of them. In its own
/// transaction it plans the page again and records each row as the database finds it: applied (with the event that
/// makes it done), held, skipped or failed. The last page decides the batch: applied, or partly applied. Its event
/// keeps the batch, the mapping's digest, the page and its counts: no cell, no reason.
pub(super) struct ApplyImport;

impl Handler for ApplyImport {
    fn info(&self) -> CommandInfo {
        info_import_apply()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn check(&self, request: &CommandRequest) -> Result<(), String> {
        crate::imports::page_of(&request.inputs).map(|_| ())
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            if step.preview {
                return Err(ErrorBody::new(
                    ErrorCode::Invalid,
                    "import.apply has no dry run: the preview is the dry run (import.preview)",
                ));
            }
            let asked = inputs.as_object().cloned().unwrap_or_default();
            let (after, limit) = crate::imports::page_of(&asked)
                .map_err(|why| ErrorBody::new(ErrorCode::Invalid, why))?;
            let code = inputs["batch"].as_str().unwrap_or_default();
            let rows = crate::imports::outcomes_in(
                step.tx,
                step.modules,
                step.business,
                code,
                (after, limit),
                true,
            )
            .await?;
            let done = kernel_call(
                step.tx,
                "select control.apply_import($1)",
                json!({"batch": code, "after": after, "limit": limit, "mapping_digest": inputs["mapping_digest"],
                       "rows": rows}),
            )
            .await?;
            Ok(Done::of(done))
        })
    }

    fn recorded(&self, inputs: &Value, result: &Value) -> Value {
        json!({"batch": inputs["batch"], "from": result["from"], "through": result["through"],
               "mapping_digest": result["mapping_digest"], "counts": result["counts"]})
    }
}

fn info_import_apply() -> CommandInfo {
    CommandInfo {
        name: "import.apply".into(),
        summary: "Apply a previewed batch, a page at a time: each row its own command (tql import apply --batch <batch>)"
            .into(),
        inputs: vec![
            text("batch", true, "The batch"),
            InputSpec::new("after", InputKind::Integer, false, "The rows after this one; 0 when not given"),
            InputSpec::new("limit", InputKind::Integer, false, "How many rows: 1000 when not given, 1000 at most"),
            text(
                "mapping_digest",
                false,
                "The digest of the mapping the batch was previewed with: it is applied only if it is still that",
            ),
        ],
    }
}

/// `import.map` (task 6b): which field each column fills, and the values every row takes. It is checked against the
/// fields of the record as they are in this transaction, and against the columns' values: a column none of whose
/// values fits its field is refused. A refused mapping changes nothing.
///
/// It adds no field itself. `new_fields` names fields that `field.add` adds first (`ledger-services` runs both, in
/// order): in a preview they are taken as there; for real they must be there by now.
pub(super) struct MapImport;

impl Handler for MapImport {
    fn info(&self) -> CommandInfo {
        info_import_map()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let invalid = |why: String| ErrorBody::new(ErrorCode::Invalid, why);
            let code = inputs["batch"].as_str().unwrap_or_default();
            let batch = crate::imports::batch_in(step.tx, step.business, code).await?;
            let kind = crate::imports::kind_of(step.modules.import_kinds(), &batch.kind)?;
            let mut targets =
                crate::imports::targets_in(step.tx, step.business, kind, step.modules).await?;
            let record = kind.record;
            // the fields the mapping brings: not a field of the record's own; taken as there in a preview only
            let mut added: Vec<String> = Vec::new();
            for field in inputs["new_fields"].as_array().into_iter().flatten() {
                let name = field["name"].as_str().unwrap_or_default();
                if added.iter().any(|earlier| earlier == name) {
                    return Err(invalid(format!("new_fields: {name} is given twice")));
                }
                match targets.iter().find(|target| target.field == name) {
                    Some(there) if !there.custom => {
                        return Err(invalid(format!(
                            "new_fields: {name} is already a field of the {record}: it is not a new one"
                        )));
                    }
                    Some(_) => {}
                    None if step.preview => targets.push(new_target(field)),
                    None => {
                        return Err(invalid(format!(
                            "the field {name} is not in the dictionary yet: import.map adds no field itself. \
                             field.add does, and ledgerd runs it first when a mapping brings a new field"
                        )));
                    }
                }
                added.push(name.to_string());
            }
            let offered = crate::imports::offered(step.modules, Some(kind), &targets);
            let proposal = propose(kind, &batch.headers, &offered);
            let asked = inputs.as_object().cloned().unwrap_or_default();
            let mapping =
                Mapping::parse(&asked, &proposal).map_err(|faults| invalid(faults.join("; ")))?;
            let mut faults = check(
                kind,
                &mapping,
                &targets,
                &batch.headers,
                &crate::imports::fits,
            );
            if let Some(columns) = step.modules.import_columns(kind) {
                for field in mapping
                    .fixed
                    .keys()
                    .filter(|field| columns.column_only(field))
                {
                    faults.push(format!(
                        "{field}: map a column for this field, a fixed value cannot supply it"
                    ));
                }
            }
            if let Some(columns) = step.modules.import_columns(kind) {
                for (column, field) in &mapping.columns {
                    if columns.file_only(field) {
                        faults.push(format!("column {column}: {field} is one value for the whole file, not a column's"));
                    }
                }
                faults.extend(columns.mapped(&mapping));
            }
            // a column none of whose values fits its field; when some fit, the preview names the rows that do not
            for (column, field) in &mapping.columns {
                let Some(target) =
                    target_of(kind, &targets, field).filter(|_| *column <= batch.headers.len())
                else {
                    continue;
                };
                if target.kind == InputKind::Text {
                    continue;
                }
                if let Some((row, first)) =
                    crate::imports::first_misfit(step.tx, step.business, code, *column, &target)
                        .await?
                {
                    // a value is told to who holds the class of its column: of the field it is to fill, a new one too, of the one it
                    // filled until now, and of the one its header names, as when the file is described
                    let own =
                        crate::dictionary::Dictionary::load_in(step.tx, step.business).await?;
                    let classes = crate::imports::classes_in(step.tx).await?;
                    let until_now = batch
                        .mapping
                        .as_ref()
                        .and_then(|mapping| mapping.columns.get(column));
                    let class = [
                        Some(field),
                        until_now,
                        proposal[*column - 1].proposed.as_ref(),
                    ]
                    .into_iter()
                    .flatten()
                    .find_map(|name| {
                        crate::imports::kept_by(step.modules, kind, &own, &classes, name)
                    })
                    .or_else(|| kept_as_new(inputs, field, &classes));
                    faults.push(misfit(
                        *column,
                        &batch.headers[*column - 1],
                        &target,
                        row,
                        match &class {
                            Some(class) => Err(class.as_str()),
                            None => Ok(first.as_str()),
                        },
                    ));
                }
            }
            if !faults.is_empty() {
                return Err(invalid(faults.join("; ")));
            }
            let mut done = kernel_call(
                step.tx,
                "select control.map_import($1)",
                json!({"batch": code, "mapping": mapping.to_json()}),
            )
            .await?;
            done["fields_added"] = json!(added);
            Ok(Done::of(done))
        })
    }
}

/// The class a mapping gives a new field, where who maps doesn't hold it.
fn kept_as_new(
    inputs: &Value,
    name: &str,
    classes: &std::collections::BTreeSet<String>,
) -> Option<String> {
    inputs["new_fields"]
        .as_array()?
        .iter()
        .find(|field| field["name"] == name)?["field_class"]
        .as_str()
        .filter(|class| *class != "public" && !classes.contains(*class))
        .map(str::to_string)
}

/// A field a mapping brings, as the target it will be once `field.add` has added it.
fn new_target(field: &Value) -> Target {
    let kind = match field["data_type"].as_str().unwrap_or_default() {
        "whole" => InputKind::Integer,
        "decimal" | "money" => InputKind::Decimal,
        "date" => InputKind::Date,
        "yes_no" => InputKind::Flag,
        "choice" => InputKind::Choice,
        _ => InputKind::Text,
    };
    Target {
        field: field["name"].as_str().unwrap_or_default().to_string(),
        kind,
        required: false,
        choices: field["allowed_values"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|value| value.as_str().map(str::to_string))
            .collect(),
        custom: true,
        within: None,
    }
}

fn info_import_map() -> CommandInfo {
    CommandInfo {
        name: "import.map".into(),
        summary: "Map an uploaded file's columns to the fields of its records".into(),
        inputs: vec![
            text("batch", true, "The batch"),
            InputSpec::new(
                "columns",
                InputKind::Pairs,
                false,
                "A column's number to the field it fills, such as 1:code;2:name; - for a column to leave out",
            ),
            InputSpec::new(
                "proposed",
                InputKind::Flag,
                false,
                "Take the proposal (tql describe import <batch>) for the columns not named",
            ),
            InputSpec::new(
                "fixed",
                InputKind::Pairs,
                false,
                "A field to the value every row takes, such as roles:customer",
            ),
            InputSpec::new(
                "new_fields",
                InputKind::Records,
                false,
                "Fields to add to the record first, each by field.add",
            )
            .fields(vec![
                code("name", true, "The field's name: lower-case letters, digits and underscores"),
                InputSpec::new("data_type", InputKind::Choice, true, "The kind of value it takes").choices(&[
                    "text", "whole", "decimal", "money", "date", "yes_no", "choice",
                ]),
                InputSpec::new("allowed_values", InputKind::Texts, false, "The values a choice allows"),
                InputSpec::new("field_class", InputKind::Choice, false, "Who sees its values; public when not given")
                    .choices(&["public", "internal", "personal", "cost", "bank"]),
            ]),
            InputSpec::new(
                "on_duplicate",
                InputKind::Choice,
                false,
                "What apply does with a code the business already holds: skip (the default) or update",
            )
            .choices(&["skip", "update"]),
        ],
    }
}

/// The form of an upload beyond its inputs' kinds, checked before the transaction opens.
fn check_upload(request: &CommandRequest) -> Result<(), String> {
    let inputs = &request.inputs;
    let given = |name: &str| inputs.get(name).is_some_and(|value| !value.is_null());
    if given("batch") {
        if let Some(extra) = OF_THE_FIRST_PART.iter().find(|name| given(name)) {
            return Err(format!(
                "{extra}: a part after the first names its batch and carries rows; the rest is the first part's"
            ));
        }
    } else {
        if let Some(missing) = OF_THE_FIRST_PART.iter().find(|name| !given(name)) {
            return Err(format!(
                "{missing}: required in the first part of an upload"
            ));
        }
        let digest = text_of(inputs, "file_digest");
        if digest.len() != 128
            || !digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(
                "file_digest: the SHA-512 of the file, 128 hex digits in lower case".into(),
            );
        }
        let name = text_of(inputs, "file_name");
        if name.contains(['/', '\\']) || name.chars().count() > 255 {
            return Err(
                "file_name: the file's own name, without its folders, up to 255 characters".into(),
            );
        }
        let headers = inputs
            .get("headers")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        if headers.len() > MAX_COLUMNS {
            return Err(format!(
                "headers: {} columns; an import takes up to {MAX_COLUMNS}",
                headers.len()
            ));
        }
        if let Some(why) = not_text(headers) {
            return Err(format!("headers: the header row {why}"));
        }
        let total = inputs
            .get("total_rows")
            .and_then(Value::as_i64)
            .unwrap_or_default();
        if !(1..=MAX_ROWS).contains(&total) {
            return Err(format!("total_rows: {total} is not from 1 to {MAX_ROWS}"));
        }
    }
    for row in inputs
        .get("rows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let cells = row["cells"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if let Some(why) = not_text(cells) {
            return Err(format!("row {} {why}", row["n"]));
        }
    }
    Ok(())
}

/// An input that is text, or nothing: an input that is not there never stops the check itself.
fn text_of<'a>(inputs: &'a Map<String, Value>, name: &str) -> &'a str {
    inputs.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// Why a row's values cannot be kept as text, if they cannot.
fn not_text(cells: &[Value]) -> Option<String> {
    cells.iter().filter_map(Value::as_str).find_map(|cell| {
        if cell.contains('\0') {
            return Some("holds a character that is not text (NUL)".to_string());
        }
        let length = cell.chars().count();
        (length > MAX_CELL).then(|| {
            format!(
                "holds a value of {length} characters; the longest an import takes is {MAX_CELL}"
            )
        })
    })
}

/// What the event keeps of an upload: the file's name and digest, how many columns, and which rows the part carried.
/// No header and no cell.
fn kept_of_upload(inputs: &Value, _result: &Value) -> Value {
    let mut kept = Map::new();
    // not the file's name (M8): it may be a person's, and an event is for ever. The batch keeps it
    for name in ["batch", "kind", "file_digest", "total_rows"] {
        if let Some(value) = inputs.get(name).filter(|value| !value.is_null()) {
            kept.insert(name.into(), value.clone());
        }
    }
    if let Some(headers) = inputs.get("headers").and_then(Value::as_array) {
        kept.insert("columns".into(), json!(headers.len()));
    }
    let numbers: Vec<i64> = inputs
        .get("rows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| row["n"].as_i64())
        .collect();
    kept.insert(
        "rows".into(),
        json!({"count": numbers.len(), "first": numbers.iter().min(), "last": numbers.iter().max()}),
    );
    Value::Object(kept)
}

fn info_import_upload(kinds: &[ImportKind]) -> CommandInfo {
    CommandInfo {
        name: "import.upload".into(),
        summary: "Upload a part of a file's rows: the first part makes the batch (tql import upload <file> does this)".into(),
        inputs: vec![
            text("batch", false, "The batch, in every part after the first"),
            InputSpec::new("kind", InputKind::Choice, false, "What the file holds; in the first part")
                .choices(&kinds.iter().map(|kind| kind.kind).collect::<Vec<_>>()),
            text("file_name", false, "The file's own name, without its folders; in the first part"),
            text("file_digest", false, "The SHA-512 of the file's bytes, in hex; in the first part"),
            InputSpec::new("headers", InputKind::Texts, false, "The header row; in the first part"),
            InputSpec::new("total_rows", InputKind::Integer, false, "How many rows the file has; in the first part"),
            InputSpec::new("rows", InputKind::Records, true, "This part's rows").fields(vec![
                InputSpec::new("n", InputKind::Integer, true, "The row's number in the file, from 1"),
                InputSpec::new("cells", InputKind::Texts, true, "The row's values, one for each header, as text"),
            ]),
        ],
    }
}
