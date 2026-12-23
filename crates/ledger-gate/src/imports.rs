//! Imports at the gate (milestone M7, task 6; design `m7-shared-services.md`, "Task 6 in detail"): what is read of a
//! batch. The steps themselves are commands (`handlers/imports.rs`).

use crate::module::Modules;
use crate::{Gate, Principal, database, dictionary};
use ledger_api::{ErrorBody, ErrorCode, Registry};
use ledger_control::imports::{
    HeldAccount, ImportKind, Mapping, Planner, RowPlan, Situation, Target, kind_in, missing,
    propose, row_key, spec_of, targets, value_of,
};
use serde_json::{Map, Value, json};
use sqlx::{Postgres, Row, Transaction};
use std::collections::{BTreeMap, BTreeSet};

/// What a batch of a kind this program does not carry proposes from: no synonyms, and no targets to match.
const UNMAPPED: ImportKind = ImportKind {
    kind: "",
    command: "",
    record: "record",
    key_target: None,
    update: None,
    synonyms: &[],
};

/// A batch as a step of the import reads it.
pub(crate) struct Batch {
    pub kind: String,
    pub headers: Vec<String>,
}

fn invalid(why: impl Into<String>) -> ErrorBody {
    ErrorBody::new(ErrorCode::Invalid, why)
}

/// The batch of a code, as the command's transaction sees it. What it reads here does not change once the file is in
/// (its kind, its header row); its state is checked again, under the batch's lock, where the step is written.
pub(crate) async fn batch_in(
    tx: &mut Transaction<'_, Postgres>,
    business: &str,
    code: &str,
) -> Result<Batch, ErrorBody> {
    let row = sqlx::query(
        "select b.kind, b.headers from control.import_batch b \
          where b.business_id = $1::uuid and b.code = $2",
    )
    .bind(business)
    .bind(code)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?
    .ok_or_else(|| invalid(format!("there is no import batch {code}")))?;
    Ok(Batch {
        kind: row.get(0),
        headers: texts(&row.get::<Value, _>(1)),
    })
}

fn texts(list: &Value) -> Vec<String> {
    list.as_array()
        .into_iter()
        .flatten()
        .map(|text| text.as_str().unwrap_or_default().to_string())
        .collect()
}

/// A kind of import among the gate's, the core's and its modules' (M8, task 2c); invalid input for any other: a batch
/// of a module this program does not carry.
pub(crate) fn kind_of<'a>(
    kinds: &'a [ImportKind],
    kind: &str,
) -> Result<&'a ImportKind, ErrorBody> {
    kind_in(kinds, kind).ok_or_else(|| invalid(format!("there is no kind of import {kind}")))
}

/// The targets of a kind as the command's own transaction sees the dictionary: the inputs of the command a row
/// becomes, the business's live fields among them.
pub(crate) async fn targets_in(
    tx: &mut Transaction<'_, Postgres>,
    business: &str,
    kind: &ImportKind,
    modules: &Modules,
) -> Result<Vec<Target>, ErrorBody> {
    let catalogue = modules.catalogue();
    let mut registry = Registry {
        version: String::new(),
        commands: Vec::new(),
        reads: Vec::new(),
    };
    let command = kind.command;
    if let Some(handler) = catalogue.command(command) {
        let mut info = handler.info();
        if let Some(target) = catalogue.dictionary_target(command) {
            let fields = dictionary::Dictionary::load_in(tx, business).await?;
            info = dictionary::extend(info, target, &fields);
        }
        registry.commands.push(info);
    }
    import_targets(tx, business, kind, modules, &registry).await
}

/// The same columns for describe, map, preview and apply.
async fn import_targets(
    tx: &mut Transaction<'_, Postgres>,
    business: &str,
    kind: &ImportKind,
    modules: &Modules,
    registry: &Registry,
) -> Result<Vec<Target>, ErrorBody> {
    let mut fields = targets(kind, registry).map_err(invalid)?;
    if let Some(columns) = modules.import_columns(kind) {
        columns.targets(tx, business, &mut fields).await?;
    }
    Ok(fields)
}

/// Whether a text of a file is a value of a target, as the command itself judges the form of its inputs.
pub(crate) fn fits(target: &Target, text: &str) -> bool {
    value_of(target, text).is_ok_and(|value| {
        let mut spec = spec_of(target);
        spec.required = true;
        crate::validate(
            &[spec],
            &Map::from_iter([(target.field.clone(), value)]),
            "",
        )
        .is_ok()
    })
}

/// The first value of a column when none of its values fits its target; nothing when one fits, or the column is empty.
pub(crate) async fn first_misfit(
    tx: &mut Transaction<'_, Postgres>,
    business: &str,
    batch: &str,
    column: usize,
    target: &Target,
) -> Result<Option<String>, ErrorBody> {
    let (mut after, mut first) = (0_i32, None);
    loop {
        let rows = sqlx::query(
            "select r.row_no, r.cells ->> $3::int from control.import_row r \
              where r.business_id = $1::uuid and r.batch_code = $2 and r.row_no > $4 \
                and coalesce(r.cells ->> $3::int, '') <> '' \
              order by r.row_no limit 2000",
        )
        .bind(business)
        .bind(batch)
        .bind(column as i32 - 1)
        .bind(after)
        .fetch_all(&mut **tx)
        .await
        .map_err(database)?;
        if rows.is_empty() {
            return Ok(first);
        }
        for row in &rows {
            let value: String = row.get(1);
            if fits(target, &value) {
                return Ok(None);
            }
            first.get_or_insert(value);
            after = row.get(0);
        }
    }
}

impl Gate {
    /// `import.list`: the batches, the newest first. The file's name and digest, how much of it is held, its state.
    /// Never a header or a cell: those are read by the steps of the import only.
    pub(crate) async fn import_batches(&self, principal: &Principal) -> Result<Value, ErrorBody> {
        let mut listing = self.session(principal).await?;
        let batches: Value = sqlx::query_scalar(
            "select coalesce(jsonb_agg(jsonb_build_object( \
                      'batch', b.code, 'kind', b.kind, 'file_name', b.file_name, 'file_digest', b.file_digest, \
                      'hash_alg', b.hash_alg, 'columns', jsonb_array_length(b.headers), 'total_rows', b.total_rows, \
                      'rows_held', (select count(*) from control.import_row r \
                                     where r.business_id = b.business_id and r.batch_code = b.code), \
                      'state', b.state, 'uploaded_by', a.code, \
                      'uploaded_at', to_char(b.uploaded_at at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')) \
                    order by substr(b.code, 5)::bigint desc), '[]'::jsonb) \
               from control.import_batch b \
               join foundation.actor a on a.business_id = b.business_id and a.id = b.uploaded_by \
              where b.business_id = $1::uuid",
        )
        .bind(&self.business)
        .fetch_one(&mut *listing)
        .await
        .map_err(database)?;
        listing.rollback().await.map_err(database)?;
        Ok(json!({"batches": batches}))
    }

    /// `import.describe` (task 6b): the headers, three sample values of each column, and the proposal that matches
    /// each header to a field by its name or a synonym. The samples of a parties file are personal: they are given
    /// to who holds the class, and the read is logged; to anyone else they are left out, and a note says why.
    pub(crate) async fn import_described(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        let code = inputs
            .get("batch")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let mut reading = self.session(principal).await?;
        let row = sqlx::query(
            "select b.kind, b.file_name, b.state, b.total_rows, b.headers, b.mapping, b.mapping_digest, \
                    (select count(*) from control.import_row r \
                      where r.business_id = b.business_id and r.batch_code = b.code and r.cells is not null), \
                    foundation.holds_class('personal') \
               from control.import_batch b where b.business_id = $1::uuid and b.code = $2",
        )
        .bind(&self.business)
        .bind(code)
        .fetch_optional(&mut *reading)
        .await
        .map_err(database)?
        .ok_or_else(|| invalid(format!("there is no import batch {code}")))?;
        let kind: String = row.get(0);
        let headers = texts(&row.get::<Value, _>(4));
        let mut note = None;
        // the targets as the business has them now; a kind that is not mapped here has none, and says why
        let registry = self.registry_now().await?;
        let known = kind_in(self.modules().import_kinds(), &kind);
        let fields = if let Some(known) = known {
            import_targets(
                &mut reading,
                &self.business,
                known,
                self.modules(),
                &registry,
            )
            .await?
        } else {
            note = Some(format!("there is no kind of import {kind}"));
            Vec::new()
        };
        let proposal = propose(known.unwrap_or(&UNMAPPED), &headers, &fields);
        // A batch of a module no longer in the program may also contain personal values.
        let personal = known.is_none_or(|known| known.record == "party");
        let may_see = !personal || row.get::<bool, _>(8);
        let samples: Vec<Value> = if may_see {
            sqlx::query_scalar(
                "select coalesce((select jsonb_agg(s.value order by s.row_no) \
                                    from (select r.row_no, r.cells ->> (k.n - 1) as value from control.import_row r \
                                           where r.business_id = $1::uuid and r.batch_code = $2 \
                                             and coalesce(r.cells ->> (k.n - 1), '') <> '' \
                                           order by r.row_no limit 3) s), '[]'::jsonb) \
                   from generate_series(1, $3::int) k(n) order by k.n",
            )
            .bind(&self.business)
            .bind(code)
            .bind(headers.len() as i32)
            .fetch_all(&mut *reading)
            .await
            .map_err(database)?
        } else {
            note = Some(format!(
                "the sample values of a {kind} file are personal: they are shown to who holds the class personal"
            ));
            vec![Value::Null; headers.len()]
        };
        let state: String = row.get(2);
        if ["applied", "cancelled", "closed"].contains(&state.as_str()) {
            note = Some(format!(
                "the batch is {state}: the file's rows are deleted; its counts, and each row's outcome, stay"
            ));
        }
        if personal && may_see {
            // a read that returns personal values is logged: who, which batch, when
            log_personal(&mut reading, code).await?;
            reading.commit().await.map_err(database)?;
        } else {
            reading.rollback().await.map_err(database)?;
        }
        let columns: Vec<Value> = proposal
            .iter()
            .zip(samples)
            .map(|(column, samples)| {
                json!({"column": column.column, "header": column.header, "samples": samples,
                       "proposed": column.proposed, "by": column.by})
            })
            .collect();
        let listed: Vec<Value> = fields
            .iter()
            .map(|target| {
                let mut one = json!({"field": target.field, "kind": target.kind, "required": target.required,
                                     "custom": target.custom});
                if !target.choices.is_empty() {
                    one["choices"] = json!(target.choices);
                }
                one
            })
            .collect();
        Ok(json!({
            "batch": code, "kind": kind, "file_name": row.get::<String, _>(1), "state": state,
            "total_rows": row.get::<i32, _>(3), "rows_held": row.get::<i64, _>(7), "columns": columns,
            "targets": listed, "missing": missing(&proposal, &fields),
            "mapping": row.get::<Option<Value>, _>(5), "mapping_digest": row.get::<Option<String>, _>(6),
            "note": note,
        }))
    }
}

/// A page of a batch as its preview looks at it (task 6c): what each row is, and whether the caller is given the
/// reasons of this file.
#[derive(Debug, Clone)]
pub struct ImportPlan {
    pub batch: String,
    pub kind: String,
    pub state: String,
    pub mapping_digest: String,
    /// The file's digest: with the mapping's, it makes each row's key (`row_key`).
    pub file_digest: String,
    pub total_rows: i64,
    pub from: i64,
    pub through: i64,
    pub more: bool,
    /// The reasons of any file of parties are personal: given to who holds the class, and the read is logged.
    pub reasons_shown: bool,
    /// Column warnings without cell values, once per preview page.
    pub warnings: BTreeSet<String>,
    pub rows: Vec<(i64, ledger_control::imports::RowPlan)>,
}

/// A read of a batch that gives personal values, logged: who, which batch, when (the class `personal`, M3 task 7).
async fn log_personal(
    reading: &mut Transaction<'_, Postgres>,
    code: &str,
) -> Result<(), ErrorBody> {
    sqlx::query("select control.log_read($1, 'personal')")
        .bind(format!("import {code}"))
        .execute(&mut **reading)
        .await
        .map_err(database)?;
    Ok(())
}

/// The page a preview asks for: the rows after `after` (0 when not given), `limit` of them (1000 when not given, 1000
/// at most). Checked before the batch is read; whether `after` is within the batch is the batch's to say.
pub(crate) fn page_of(inputs: &Map<String, Value>) -> Result<(i64, i64), String> {
    let after = inputs.get("after").and_then(Value::as_i64).unwrap_or(0);
    let limit = inputs.get("limit").and_then(Value::as_i64).unwrap_or(1000);
    if after < 0 {
        return Err(format!(
            "after: {after} is not a row: rows are numbered from 1"
        ));
    }
    if !(1..=1000).contains(&limit) {
        return Err(format!("limit: {limit} is not from 1 to 1000"));
    }
    Ok((after, limit))
}

/// A column of the mapping, or the value every row takes, for a field: as `control.import_page` takes it.
fn place(mapping: &Mapping, field: &str, column: &str, fixed: &str) -> Map<String, Value> {
    let mut place = Map::new();
    if let Some((number, _)) = mapping.columns.iter().find(|(_, mapped)| *mapped == field) {
        place.insert(column.into(), json!(number));
    } else if let Some(value) = mapping.fixed.get(field) {
        place.insert(fixed.into(), json!(value));
    }
    place
}

/// The business's accounts as an opening's row is checked against them: each code with what it holds and its currency
/// (M7, task 7b).
async fn accounts_in(
    reading: &mut Transaction<'static, Postgres>,
    business: &str,
) -> Result<BTreeMap<String, HeldAccount>, ErrorBody> {
    let rows = sqlx::query(
        "select a.code, a.kind, a.currency from kernel.account a where a.business_id = $1::uuid",
    )
    .bind(business)
    .fetch_all(&mut **reading)
    .await
    .map_err(database)?;
    Ok(rows
        .iter()
        .map(|row| {
            (
                row.get::<String, _>(0),
                HeldAccount {
                    kind: row.get(1),
                    currency: row.get(2),
                },
            )
        })
        .collect())
}

/// What a page of a batch is planned from.
struct Page<'a> {
    code: &'a str,
    kind: &'a ImportKind,
    headers: &'a [String],
    mapping: &'a Mapping,
    mapping_digest: &'a str,
    file_digest: &'a str,
    fields: &'a [Target],
    update: &'a [String],
    /// The business's accounts, for an opening's row; empty for every other kind (M7, task 7b).
    accounts: &'a BTreeMap<String, HeldAccount>,
    after: i64,
    limit: i64,
    through: i64,
}

/// A row of a page as planned: its number, what it is, and the event that makes it done, if it is.
struct Planned {
    row: i64,
    what: RowPlan,
    event: Option<String>,
    /// The row's key and its item's code, as the business writes them: they stay when its cells go (M8).
    key: Value,
    item: Value,
}

/// The plan of a page, in the transaction given: what the batch and the record say about each row
/// (`control.import_page`), and what each row is (`Planner::row`). One function for the preview's plan and for the
/// command that records an apply (task 6d).
async fn plan_rows(
    reading: &mut Transaction<'static, Postgres>,
    asked_page: Page<'_>,
) -> Result<Vec<Planned>, ErrorBody> {
    let Page {
        code,
        kind,
        headers,
        mapping,
        mapping_digest,
        file_digest,
        fields,
        update,
        accounts,
        after,
        limit,
        through,
    } = asked_page;
    let keys: Vec<String> = (after + 1..=through)
        .map(|row| row_key(file_digest, mapping_digest, row))
        .collect();
    let mut asked = Map::from_iter([
        ("batch".to_string(), json!(code)),
        ("after".to_string(), json!(after)),
        ("limit".to_string(), json!(limit)),
        ("keys".to_string(), json!(keys)),
    ]);
    asked.extend(place(
        mapping,
        kind.key_target.unwrap_or("code"),
        "key_column",
        "key_fixed",
    ));
    if kind.kind == "items" {
        asked.extend(place(mapping, "code", "item_column", "item_fixed"));
    }
    // import_page checks existing records only for the core's own kinds. For another
    // import of parties match the same key on the returned page, once for all its rows.
    let sql = if kind.record == "party" && kind.kind != "parties" {
        "select coalesce(jsonb_agg(r.data || jsonb_build_object('record', p.code) order by r.n), '[]'::jsonb) \
           from jsonb_array_elements(control.import_page($1)) with ordinality r(data, n) \
           left join kernel.party p on foundation.session_business_is(p.business_id) \
            and upper(p.code) = upper(btrim(coalesce($1 ->> 'key_fixed', \
                r.data ->> 'key')))"
    } else {
        "select control.import_page($1)"
    };
    let page: Value = sqlx::query_scalar(sql)
        .bind(Value::Object(asked))
        .fetch_one(&mut **reading)
        .await
        .map_err(database)?;
    let planner = Planner {
        kind,
        mapping,
        targets: fields,
        update,
        headers,
        fits: &fits,
        accounts,
    };
    Ok(page
        .as_array()
        .into_iter()
        .flatten()
        .map(|one| {
            let situation = Situation {
                done: one["done"].as_bool().unwrap_or(false),
                first_row: one["first_row"].as_i64(),
                record: one["record"].as_str().map(str::to_string),
                item_held: one["item_held"].as_str().map(str::to_string),
                item_row: one["item_row"]
                    .as_i64()
                    .map(|row| (row, texts(&one["item_cells"]))),
                held: one["held"].as_str().map(str::to_string),
            };
            let number = one["row"].as_i64().unwrap_or_default();
            let event = one["event"].as_str().map(str::to_string);
            // a row whose cells are gone (M8) is done, or repeats another: its key says which, before its cells are asked
            let what = planner.row(&texts(&one["cells"]), &situation);
            Planned {
                row: number,
                what,
                event,
                key: one["key"].clone(),
                item: one["item"].clone(),
            }
        })
        .collect())
}

/// The outcome of each row of a page, for the command that records an apply (task 6d), planned in its own
/// transaction: a row done is `applied`, with its event; held, `held`; a duplicate, `skipped`; every other row,
/// `failed`: a row whose command did not commit is not applied. What a row's command would be does not change its
/// outcome, so the record plans with no targets. A batch with no mapping, or a page beyond it, has no rows here:
/// `control.apply_import` refuses it, saying why.
pub(crate) async fn outcomes_in(
    tx: &mut Transaction<'static, Postgres>,
    kinds: &[ImportKind],
    business: &str,
    code: &str,
    after: i64,
    limit: i64,
) -> Result<Vec<Value>, ErrorBody> {
    let row = sqlx::query(
        "select b.kind, b.total_rows, b.headers, b.mapping, b.mapping_digest, b.file_digest \
           from control.import_batch b where b.business_id = $1::uuid and b.code = $2",
    )
    .bind(business)
    .bind(code)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?;
    let Some(row) = row else {
        return Ok(Vec::new());
    };
    let total = i64::from(row.get::<i32, _>(1));
    let Some(mapping) = row
        .get::<Option<Value>, _>(3)
        .as_ref()
        .and_then(Mapping::from_json)
    else {
        return Ok(Vec::new());
    };
    if after >= total {
        return Ok(Vec::new());
    }
    let kind = kind_of(kinds, &row.get::<String, _>(0))?;
    let headers = texts(&row.get::<Value, _>(2));
    let mapping_digest: String = row.get::<Option<String>, _>(4).unwrap_or_default();
    let file_digest: String = row.get(5);
    let planned = plan_rows(
        tx,
        Page {
            code,
            kind,
            headers: &headers,
            mapping: &mapping,
            mapping_digest: &mapping_digest,
            file_digest: &file_digest,
            fields: &[],
            update: &[],
            accounts: &BTreeMap::new(),
            after,
            limit,
            through: (after + limit).min(total),
        },
    )
    .await?;
    Ok(planned
        .into_iter()
        .map(|planned| {
            let outcome = match planned.what {
                RowPlan::Done => "applied",
                RowPlan::Held(_) => "held",
                RowPlan::DuplicateOfRow(_) | RowPlan::DuplicateOfRecord(_) => "skipped",
                RowPlan::Fault(_) | RowPlan::Command(_) => "failed",
            };
            json!({"row": planned.row, "outcome": outcome, "event": planned.event,
                   "key": planned.key, "item": planned.item})
        })
        .collect())
}

impl Gate {
    /// The plan of a page of a batch, for its preview (task 6c) or its apply (task 6d): what each row is, as
    /// `Planner::row` decides from what the batch and the record say about it. For the services of this process: the
    /// inputs of a row's command hold its values; they go to the dry run or the command, never to the caller.
    ///
    /// The step is `import.preview` or `import.apply`. The inputs are those of that command, checked as the command
    /// checks them; then whether the caller may run it at all, before the batch is read; then whether the batch is in
    /// a state the step takes. The reasons of a parties file are personal: `reasons_shown` says whether the caller
    /// holds the class, and a plan that gives them is logged as a read.
    pub async fn import_plan(
        &self,
        principal: &Principal,
        step: &str,
        inputs: &Map<String, Value>,
    ) -> Result<ImportPlan, ErrorBody> {
        let takes: &[&str] = match step {
            "import.preview" => &["mapped", "previewed"],
            // applied again, every row is done and nothing is run (task 6e)
            "import.apply" => &["previewed", "partly_applied", "applied"],
            _ => {
                return Err(invalid(format!(
                    "{step} is not a step of an import that is planned"
                )));
            }
        };
        // asked before the inputs are looked at, as for every command
        self.authorize(principal, step, inputs).await?;
        if let Some(handler) = self.catalogue().command(step) {
            crate::validate(&handler.info().inputs, inputs, "").map_err(invalid)?;
        }
        let (after, limit) = page_of(inputs).map_err(invalid)?;
        let code = inputs
            .get("batch")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let mut reading = self.session(principal).await?;
        let row = sqlx::query(
            "select b.kind, b.state, b.total_rows, b.headers, b.mapping, b.mapping_digest, b.file_digest, \
                    foundation.holds_class('personal'), \
                    to_char(b.uploaded_at at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') \
               from control.import_batch b where b.business_id = $1::uuid and b.code = $2",
        )
        .bind(&self.business)
        .bind(code)
        .fetch_optional(&mut *reading)
        .await
        .map_err(database)?
        .ok_or_else(|| invalid(format!("there is no import batch {code}")))?;
        let kind: String = row.get(0);
        let state: String = row.get(1);
        let total = i64::from(row.get::<i32, _>(2));
        match state.as_str() {
            "uploading" | "uploaded" => {
                return Err(invalid(format!(
                    "the batch {code} is {state}: it has no mapping yet: map it first"
                )));
            }
            "mapped" if step == "import.apply" => {
                return Err(invalid(format!(
                    "the batch {code} is mapped: it is not previewed: preview it first"
                )));
            }
            taken if takes.contains(&taken) => {}
            _ => {
                return Err(invalid(format!(
                    "the batch {code} is {}: it is not {}",
                    state.replace('_', " "),
                    if step == "import.apply" {
                        "applied again"
                    } else {
                        "previewed"
                    }
                )));
            }
        }
        if after >= total {
            return Err(invalid(format!(
                "after: {after}: the batch {code} has {total} rows"
            )));
        }
        let mapping_digest: String = row.get::<Option<String>, _>(5).unwrap_or_default();
        if let Some(seen) = inputs.get("mapping_digest").and_then(Value::as_str)
            && seen != mapping_digest
        {
            return Err(ErrorBody::new(
                ErrorCode::Conflict,
                format!("the mapping of {code} changed while it was previewed: preview it again"),
            )
            .with_rule("import.mapping-changed", "kernel"));
        }
        let mapping = row
            .get::<Option<Value>, _>(4)
            .as_ref()
            .and_then(Mapping::from_json)
            .ok_or_else(|| {
                ErrorBody::new(
                    ErrorCode::Error,
                    format!("the mapping of {code} cannot be read"),
                )
            })?;
        let headers = texts(&row.get::<Value, _>(3));
        let file_digest: String = row.get(6);
        // the targets as the business has them now, and what its update takes
        let now = self.registry_now().await?;
        let known = kind_of(self.modules().import_kinds(), &kind)?;
        let fields =
            import_targets(&mut reading, &self.business, known, self.modules(), &now).await?;
        let update: Vec<String> = known
            .update
            .and_then(|command| now.command(command))
            .map(|info| info.inputs.iter().map(|spec| spec.name.clone()).collect())
            .unwrap_or_default();
        let through = (after + limit).min(total);
        let accounts = if kind == "opening_balances" {
            accounts_in(&mut reading, &self.business).await?
        } else {
            BTreeMap::new()
        };
        let mut rows: Vec<(i64, RowPlan)> = plan_rows(
            &mut reading,
            Page {
                code,
                kind: known,
                headers: &headers,
                mapping: &mapping,
                mapping_digest: &mapping_digest,
                file_digest: &file_digest,
                fields: &fields,
                update: &update,
                accounts: &accounts,
                after,
                limit,
                through,
            },
        )
        .await?
        .into_iter()
        .map(|planned| (planned.row, planned.what))
        .collect();
        let mut warnings = BTreeSet::new();
        if let Some(columns) = self.modules().import_columns(known) {
            let uploaded_at: String = row.get(8);
            for (_, what) in &mut rows {
                if let RowPlan::Command(command) = what {
                    columns.row(&mapping, &uploaded_at, &mut command.inputs, &mut warnings);
                }
            }
        }
        let shown = known.record != "party" || row.get::<bool, _>(7);
        if known.record == "party" && shown {
            // a plan whose reasons may quote personal values is logged as a read: who, which batch, when
            log_personal(&mut reading, code).await?;
            reading.commit().await.map_err(database)?;
        } else {
            reading.rollback().await.map_err(database)?;
        }
        Ok(ImportPlan {
            batch: code.to_string(),
            kind,
            state,
            mapping_digest,
            file_digest,
            total_rows: total,
            from: after + 1,
            through,
            more: through < total,
            reasons_shown: shown,
            warnings,
            rows,
        })
    }
}
