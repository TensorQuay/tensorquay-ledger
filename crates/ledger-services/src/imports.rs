//! Import's steps that are more than one command (milestone M7, task 6b; design `m7-shared-services.md`, "Task 6b in
//! detail"). One command makes one event: a mapping that brings a new field is `field.add` for each field, then
//! `import.map`, each its own command with its own event, by the person, under their own permissions. This module runs
//! them in order, as the installer runs a pack's steps.

use ledger_api::{CommandRequest, ErrorBody, ErrorCode, Reply, Source};
use ledger_control::imports::RowPlan;
use ledger_control::rules::RECORDED_FOR_ANOTHER_DAY;
use ledger_gate::{Gate, ImportPlan, Principal};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

/// `import.map`, with the fields it brings.
///
/// - **The mapping is checked first, as a preview,** with the new fields taken as if they were there: a mapping that
///   would be refused adds no field.
/// - **Each field is added by `field.add`,** key `<key>:field:<name>`: who may not add a field cannot add one through
///   an import.
/// - **Then the mapping itself,** with the caller's key. Sent again with its key, every step is a replay.
pub async fn map(
    gate: &Gate,
    principal: &Principal,
    request: &CommandRequest,
    key: Option<&str>,
    dry_run: bool,
) -> Reply {
    let fields: Vec<Value> = request
        .inputs
        .get("new_fields")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if fields.is_empty() {
        return gate
            .run_as(principal, "import.map", request, key, dry_run)
            .await;
    }
    let would = gate
        .run_as(principal, "import.map", request, None, true)
        .await;
    if !would.is_ok() {
        // a request already done is answered from its key, whatever the batch has become since: only a replay can
        // stand where the preview did not, as the command itself takes no field for granted
        if let Some(key) = key.filter(|_| !dry_run) {
            let stored = gate
                .run_as(principal, "import.map", request, Some(key), false)
                .await;
            if stored.is_ok() {
                return stored;
            }
        }
        return would;
    }
    let record = would
        .result_value()
        .and_then(|result| result["kind"].as_str())
        .and_then(|kind| ledger_control::imports::kind_in(gate.modules().import_kinds(), kind))
        .map(|kind| kind.record);
    for field in &fields {
        let name = field["name"].as_str().unwrap_or_default();
        let mut inputs = field.as_object().cloned().unwrap_or_default();
        inputs.insert("record_type".into(), json!(record));
        let step = CommandRequest {
            inputs,
            reason: request.reason.clone(),
            source: request.source.clone(),
            state_token: None,
        };
        let step_key = key.map(|key| format!("{key}:field:{name}"));
        let added = gate
            .run_as(principal, "field.add", &step, step_key.as_deref(), dry_run)
            .await;
        if !added.is_ok() {
            return added;
        }
    }
    if dry_run {
        return would;
    }
    gate.run_as(principal, "import.map", request, key, false)
        .await
}

/// `import.preview` (task 6c): what each row of a page would do. The gate plans the page (`Gate::import_plan`); each
/// row that becomes a command is run as a dry run, as the caller, under their permissions and the business's rules;
/// nothing a row would do is written. When the page reaches the last row and this is not a dry run, the gate's own
/// `import.preview` marks the batch, with the caller's key.
///
/// - **A row's command says where it came from:** its source is the import, with the batch and the row.
/// - **The reasons of a parties file** are given to who holds the class `personal`; to anyone else every reason is
///   null and a note says why.
/// - **Not replayed from its key:** a preview is worked out again each time; the key keeps the mark from being
///   written twice. A page before the last writes nothing and needs no key; the mark, as every command, needs one.
pub async fn preview(
    gate: &Gate,
    principal: &Principal,
    request: &CommandRequest,
    key: Option<&str>,
    dry_run: bool,
) -> Reply {
    let correlation = correlation_id("import.preview");
    let key = key.filter(|key| !key.is_empty());
    let plan = match gate
        .import_plan(principal, "import.preview", &request.inputs)
        .await
    {
        Ok(plan) => plan,
        Err(error) => return Reply::error(&correlation, error),
    };
    let mut rows = Vec::with_capacity(plan.rows.len());
    for (row, what) in &plan.rows {
        let outcome = match what {
            RowPlan::Done => json!({"row": row, "outcome": "done"}),
            RowPlan::Held(request) => json!({"row": row, "outcome": "held", "request": request}),
            RowPlan::Skipped(why) => json!({"row": row, "outcome": "skipped", "reason": why}),
            RowPlan::DuplicateOfRow(of) => {
                json!({"row": row, "outcome": "duplicate_of_row", "of": of})
            }
            RowPlan::DuplicateOfRecord(of) => {
                json!({"row": row, "outcome": "duplicate_of_record", "of": of})
            }
            RowPlan::Fault(fault) => {
                json!({"row": row, "outcome": "invalid", "column": fault.column, "header": fault.header,
                       "field": fault.field, "reason": fault.why})
            }
            RowPlan::Command(command) => {
                // a variant of an earlier row's item is checked as that item with this variant alone
                let (checked, inputs) = match &command.check_as {
                    Some(check) => check.clone(),
                    None => (command.command.clone(), command.inputs.clone()),
                };
                let step = CommandRequest {
                    inputs,
                    reason: None,
                    source: Some(source_of(&plan.batch, *row)),
                    state_token: None,
                };
                let would = gate.run_as(principal, &checked, &step, None, true).await;
                match would.error_body() {
                    None => {
                        let mut one = json!({"row": row, "outcome": "would_be_done", "command": command.command});
                        if let Some(of) = command.item_of_row {
                            one["item_of_row"] = json!(of);
                        }
                        warned(&mut one, &would);
                        one
                    }
                    Some(error) => {
                        let mut one = json!({"row": row, "outcome": error.code.as_str(),
                                             "command": command.command, "reason": error.message});
                        if let Some(rule) = &error.rule {
                            one["rule"] = json!(rule.id);
                        }
                        one
                    }
                }
            }
        };
        rows.push(grouped(&plan, *row, outcome));
    }
    let counts = counted(&rows);
    let warned = warned_of(&rows);
    let note = hidden(&mut rows, plan.reasons_shown, &plan.kind);
    let note = held_back(&mut rows, plan.kept_by.as_deref(), note);
    // the last row looked at, and not a dry run: the batch is marked, with the mapping the rows were looked at with
    let (mut state, mut replayed) = (plan.state.clone(), false);
    if plan.through == plan.total_rows && !dry_run {
        let mut inputs = request.inputs.clone();
        inputs.insert("mapping_digest".into(), json!(plan.mapping_digest));
        let mark = CommandRequest {
            inputs,
            reason: request.reason.clone(),
            source: request.source.clone(),
            state_token: None,
        };
        let marked = gate
            .run_as(principal, "import.preview", &mark, key, false)
            .await;
        let Some(result) = marked.result_value() else {
            return marked;
        };
        state = result["state"].as_str().unwrap_or_default().to_string();
        replayed = marked.is_replayed();
    }
    let mut answer = json!({"batch": plan.batch, "kind": plan.kind, "state": state, "mapping_digest": plan.mapping_digest,
                        "total_rows": plan.total_rows, "from": plan.from, "through": plan.through, "more": plan.more,
                        "counts": counts, "rows": rows, "note": note,
                        "uploaded_by": plan.uploaded_by, "mapped_by": plan.mapped_by});
    if !plan.groups.is_empty() {
        answer["groups"] = json!(plan.groups.len());
    }
    if !warned.is_empty() {
        answer["warned"] = json!(warned);
    }
    if !plan.warnings.is_empty() {
        answer["warnings"] = json!(plan.warnings);
    }
    for (name, asks) in &plan.asks {
        answer[*name] = asks.clone();
    }
    if !dry_run {
        let mut reply = Reply::result(&correlation, answer);
        if let Some(key) = key {
            reply = reply.with_key(key);
        }
        return if replayed { reply.replayed() } else { reply };
    }
    Reply::preview(&correlation, answer)
}

/// `import.apply` (task 6d): a page applied. The gate plans the page; each row that becomes a command is run for real,
/// in order, as the caller, with the row's key and the import as its source; a failing row does not stop the others.
/// Then the gate's own `import.apply` records the page as the database finds it, with the caller's key.
///
/// - **No dry run:** the preview is the dry run.
/// - **The key is asked for first:** rows are committed before the page is recorded, and the record needs a key; a
///   request without one runs no row.
/// - **A row done before** (its key's event, or its own) is not run again: `done`.
pub async fn apply(
    gate: &Gate,
    principal: &Principal,
    request: &CommandRequest,
    key: Option<&str>,
    dry_run: bool,
) -> Reply {
    let correlation = correlation_id("import.apply");
    // asked before anything is said of the request, that it has no dry run too (M8)
    if let Err(error) = gate
        .may_begin(principal, "import.apply", &request.inputs)
        .await
    {
        return Reply::error(&correlation, error);
    }
    let Some(key) = key.filter(|key| !key.is_empty()).filter(|_| !dry_run) else {
        let why = if dry_run {
            "import.apply has no dry run: the preview is the dry run (import.preview)"
        } else {
            "a command needs an Idempotency-Key: apply commits rows before it records the page"
        };
        return Reply::error(&correlation, ErrorBody::new(ErrorCode::Invalid, why));
    };
    let plan = match gate
        .import_plan(principal, "import.apply", &request.inputs)
        .await
    {
        Ok(plan) => plan,
        Err(error) => return Reply::error(&correlation, error),
    };
    // an agent's page of other days (M8): each of its rows would wait for a person by itself, a thousand requests for one
    // page. Refused before any row of this page runs; pages of today applied before it stand. The batch stays as it is,
    // and a person applies it: a row done before is not run again.
    if principal.kind == "agent" {
        let commands: Vec<&Map<String, Value>> = plan
            .rows
            .iter()
            .filter_map(|(_, what)| match what {
                RowPlan::Command(command) => Some(&command.inputs),
                _ => None,
            })
            .collect();
        match gate.rows_of_other_days(&commands).await {
            Ok(None) => {}
            Ok(Some((count, earliest))) => {
                let batch = &plan.batch;
                return Reply::error(
                    &correlation,
                    ErrorBody::new(
                        ErrorCode::Refused,
                        format!(
                            "{count} of this page's {} rows are for another day than today, the earliest for {}: a person \
                             applies this file (tql import apply --batch {batch})",
                            plan.rows.len(),
                            earliest.said()
                        ),
                    )
                    .with_rule(ledger_control::rules::OTHER_DAY, "gate")
                    .with_fact("batch", batch.as_str())
                    .with_fact("rows", count),
                );
            }
            Err(error) => return Reply::error(&correlation, error),
        }
    }
    let mut rows = Vec::with_capacity(plan.rows.len());
    for (row, what) in &plan.rows {
        let outcome = match what {
            RowPlan::Done => json!({"row": row, "outcome": "done"}),
            RowPlan::Held(request) => json!({"row": row, "outcome": "held", "request": request}),
            RowPlan::Skipped(why) => json!({"row": row, "outcome": "skipped", "reason": why}),
            RowPlan::DuplicateOfRow(of) => json!({"row": row, "outcome": "skipped", "of": of}),
            RowPlan::DuplicateOfRecord(of) => json!({"row": row, "outcome": "skipped", "of": of}),
            RowPlan::Fault(fault) => {
                json!({"row": row, "outcome": "failed", "column": fault.column, "header": fault.header,
                       "field": fault.field, "reason": fault.why})
            }
            RowPlan::Command(command) => {
                let step = CommandRequest {
                    inputs: command.inputs.clone(),
                    reason: None,
                    source: Some(source_of(&plan.batch, *row)),
                    state_token: None,
                };
                let own_key = plan.key(*row);
                let ran = gate
                    .run_as(principal, &command.command, &step, Some(&own_key), false)
                    .await;
                match ran.error_body() {
                    // the same row's command, committed by another apply at the same moment (task 6e)
                    None if ran.is_replayed() => json!({"row": row, "outcome": "done"}),
                    None => {
                        let mut one =
                            json!({"row": row, "outcome": "applied", "command": command.command});
                        warned(&mut one, &ran);
                        one
                    }
                    Some(error) if error.code == ErrorCode::NeedsApproval => {
                        json!({"row": row, "outcome": "held", "command": command.command,
                               "request": error.facts.get("request")})
                    }
                    Some(error) => {
                        json!({"row": row, "outcome": "failed", "command": command.command,
                                          "code": error.code.as_str(), "reason": error.message,
                                          "rule": error.rule.as_ref().map(|rule| rule.id.as_str())})
                    }
                }
            }
        };
        rows.push(grouped(&plan, *row, outcome));
    }
    let counts = counted(&rows);
    let warned = warned_of(&rows);
    let note = hidden(&mut rows, plan.reasons_shown, &plan.kind);
    let note = held_back(&mut rows, plan.kept_by.as_deref(), note);
    // the page recorded as the database finds it, with the caller's key
    let mut asked = request.inputs.clone();
    asked.insert("mapping_digest".into(), json!(plan.mapping_digest));
    let record = CommandRequest {
        inputs: asked,
        reason: request.reason.clone(),
        source: request.source.clone(),
        state_token: None,
    };
    let recorded = gate
        .run_as(principal, "import.apply", &record, Some(key), false)
        .await;
    let Some(result) = recorded.result_value() else {
        return recorded;
    };
    let mut answer = json!({"batch": plan.batch, "kind": plan.kind, "state": result["state"],
                        "mapping_digest": plan.mapping_digest, "total_rows": plan.total_rows, "from": plan.from,
                        "through": plan.through, "more": plan.more, "counts": counts, "rows": rows, "note": note});
    if !plan.groups.is_empty() {
        answer["groups"] = json!(plan.groups.len());
    }
    if !warned.is_empty() {
        answer["warned"] = json!(warned);
    }
    // the page was recorded under this key before, and more is done now: its record doesn't know it, and keeps the cells of rows that
    // are done (M8)
    let left = |counts: &Value| {
        ["held", "failed"]
            .iter()
            .filter_map(|name| counts[*name].as_i64())
            .sum::<i64>()
    };
    let behind = recorded.is_replayed() && left(&answer["counts"]) < left(&result["counts"]);
    if behind {
        answer["warnings"] = json!([format!(
            "this key recorded these rows of {} before, as they stood then: apply it once more under another key, and the file is \
             recorded as it stands now",
            plan.batch
        )]);
    }
    let reply = Reply::result(&correlation, answer).with_key(key);
    if recorded.is_replayed() {
        reply.replayed()
    } else {
        reply
    }
}

/// Where a row's command came from: the import, its batch and the row.
fn source_of(batch: &str, row: i64) -> Source {
    Source {
        kind: "import".into(),
        reference: format!("{batch}:{row}"),
    }
}

/// A group's line of a page: with its name, its rows, what is said beside it and the question applying it asks.
fn grouped(plan: &ImportPlan, row: i64, mut outcome: Value) -> Value {
    if let Some(group) = plan.groups.get(&row) {
        outcome["name"] = json!(group.name);
        outcome["rows"] = json!(group.rows);
        if let Some(note) = &group.note {
            outcome["note"] = json!(note);
        }
        if let Some(asks) = group.would_ask() {
            outcome["asks"] = json!(asks);
        }
    }
    outcome
}

/// How many rows of each outcome: a group's line counts each of its rows.
fn counted(rows: &[Value]) -> Map<String, Value> {
    let mut counts = Map::new();
    for one in rows {
        let name = one["outcome"].as_str().unwrap_or_default().to_string();
        let so_far = counts.get(&name).and_then(Value::as_i64).unwrap_or(0);
        let rows = one["rows"].as_array().map_or(1, Vec::len) as i64;
        counts.insert(name, json!(so_far + rows));
    }
    counts
}

/// What a row's command warned of, beside its line: a person who may do what others ask for is warned and not stopped, and in a file
/// they read it here, before they say yes to it. That a row is of another day is no news in a file: every one is, and would hide the rest.
fn warned(one: &mut Value, reply: &Reply) {
    let said: Vec<Value> = reply
        .warnings()
        .iter()
        .filter(|warning| {
            warning["message"].is_string() && warning["rule"] != RECORDED_FOR_ANOTHER_DAY
        })
        .map(|warning| {
            let of = warning["warning"].as_str().or(warning["rule"].as_str());
            json!({"of": of, "message": warning["message"]})
        })
        .collect();
    if !said.is_empty() {
        one["warnings"] = json!(said);
    }
}

/// How many lines of a page warn of the same thing, by what it is of: a sale of four articles without a cost is one.
fn warned_of(rows: &[Value]) -> BTreeMap<String, i64> {
    let mut lines = BTreeMap::new();
    for one in rows {
        let of: BTreeSet<&str> = one["warnings"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|warning| warning["of"].as_str())
            .collect();
        for name in of {
            *lines.entry(name.to_string()).or_insert(0) += 1;
        }
    }
    lines
}

/// The reasons of a file with people in it are given to who holds the class `personal`: to anyone else every reason is null,
/// and the note says why.
fn hidden(rows: &mut [Value], shown: bool, kind: &str) -> Value {
    if shown {
        return Value::Null;
    }
    for one in rows.iter_mut() {
        if one.get("reason").is_some() {
            one["reason"] = Value::Null;
        }
    }
    json!(format!(
        "the reasons of a {kind} file may quote personal values: they are given to who holds the class personal"
    ))
}

/// The reasons and the notes of a file with values of the business's own fields the reader may not read: they may quote one (M8). The
/// row, its column and what comes of it stay.
fn held_back(rows: &mut [Value], class: Option<&str>, note: Value) -> Value {
    let Some(class) = class else {
        return note;
    };
    for one in rows.iter_mut().filter_map(Value::as_object_mut) {
        one.remove("note");
        if let Some(reason) = one.get_mut("reason") {
            *reason = Value::Null;
        }
    }
    if note.is_null() {
        return json!(format!(
            "the reasons may quote values of a field of the class {class}: they are given to who holds that class"
        ));
    }
    note
}

/// An id for one request, unique enough to follow it through the logs.
fn correlation_id(name: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    format!("{name}-{nanos:x}")
}
