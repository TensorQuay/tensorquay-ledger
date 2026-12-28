//! Imports at the gate (milestone M7, task 6; design `m7-shared-services.md`, "Task 6 in detail"): what is read of a
//! batch. The steps themselves are commands (`handlers/imports.rs`).

use crate::module::Modules;
use crate::{Gate, Principal, database, dictionary};
use ledger_api::{ErrorBody, ErrorCode, Registry};
use ledger_control::imports::{
    Group, GroupPlan, HeldAccount, ImportKind, Mapping, Planner, RowFault, RowPlan, Situation,
    Target, key_of, kind_in, missing, propose, spec_of, targets, value_of,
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
    group_by: None,
    outside_by: &[],
    open: None,
    keyed: false,
    personal: true,
};

/// A batch as a step of the import reads it.
pub(crate) struct Batch {
    pub kind: String,
    pub headers: Vec<String>,
    /// Its mapping until now, once it has one.
    pub mapping: Option<Mapping>,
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
        "select b.kind, b.headers, b.mapping from control.import_batch b \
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
        mapping: row
            .get::<Option<Value>, _>(2)
            .as_ref()
            .and_then(Mapping::from_json),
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

/// The class that keeps the values of a file's field from who holds these classes (M8): the field of the business's own they become.
pub(crate) fn kept_by(
    modules: &Modules,
    kind: &ImportKind,
    dictionary: &dictionary::Dictionary,
    classes: &BTreeSet<String>,
    field: &str,
) -> Option<String> {
    if let Some(name) = field.strip_prefix("attribute.") {
        return dictionary.kept_by("variant", name, classes);
    }
    if modules
        .import_columns(kind)
        .is_some_and(|columns| columns.of_a_variant(field))
    {
        return dictionary
            .kept("variant", classes)
            .next()
            .map(|kept| kept.field_class.clone());
    }
    match modules.catalogue().dictionary_target(kind.command)? {
        dictionary::Target::Record { record_type, .. } => {
            dictionary.kept_by(record_type, field, classes)
        }
        dictionary::Target::Lines => dictionary.kept_by("line", field, classes),
    }
}

/// The fields a header is matched to: not one that is a value of the whole file (M8, task 9a). A platform's own column `Source`
/// or `Location` is not the mapping's.
pub(crate) fn offered(
    modules: &Modules,
    kind: Option<&ImportKind>,
    fields: &[Target],
) -> Vec<Target> {
    let columns = kind.and_then(|kind| modules.import_columns(kind));
    fields
        .iter()
        .filter(|target| !columns.is_some_and(|columns| columns.file_only(&target.field)))
        .cloned()
        .collect()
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

/// The classes the session of a command holds.
pub(crate) async fn classes_in(
    tx: &mut Transaction<'_, Postgres>,
) -> Result<BTreeSet<String>, ErrorBody> {
    let held: String =
        sqlx::query_scalar("select coalesce(current_setting('ledger.classes', true), '')")
            .fetch_one(&mut **tx)
            .await
            .map_err(database)?;
    Ok(held.split(',').map(str::to_string).collect())
}

/// The first value of a column, with its row, when none of its values fits its target; nothing when one fits, or the column is empty.
pub(crate) async fn first_misfit(
    tx: &mut Transaction<'_, Postgres>,
    business: &str,
    batch: &str,
    column: usize,
    target: &Target,
) -> Result<Option<(i32, String)>, ErrorBody> {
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
            after = row.get(0);
            first.get_or_insert((after, value));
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
        let offered = offered(self.modules(), known, &fields);
        let proposal = propose(known.unwrap_or(&UNMAPPED), &headers, &offered);
        // A batch of a module no longer in the program may also contain personal values.
        let personal = known.is_none_or(|known| known.personal);
        let may_see = !personal || row.get::<bool, _>(8);
        let mut samples: Vec<Value> = if may_see {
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
        let mut mapping = row.get::<Option<Value>, _>(5);
        // the values of the business's own fields, as everywhere: to who holds their class
        if let Some(known) = known {
            let (own, classes) = (self.dictionary().await?, self.classes_of(principal).await);
            let kept = |field: &str| kept_by(self.modules(), known, &own, &classes, field);
            let mapped = mapping.as_ref().and_then(Mapping::from_json);
            for (column, samples) in proposal.iter().zip(&mut samples) {
                let is = mapped
                    .as_ref()
                    .and_then(|mapped| mapped.columns.get(&column.column));
                let class = is
                    .into_iter()
                    .chain(&column.proposed)
                    .find_map(|field| kept(field));
                if let Some(class) = class {
                    *samples = Value::Null;
                    note.get_or_insert_with(|| {
                        format!("the sample values of a field of the class {class} are shown to who holds that class")
                    });
                }
            }
            if let Some(fixed) = mapping
                .as_mut()
                .and_then(|mapping| mapping.get_mut("fixed"))
                .and_then(Value::as_object_mut)
            {
                fixed.retain(|field, _| kept(field).is_none());
            }
        }
        // at any time between its mapping and its end: also after an apply that left some rows waiting for an answer
        let mapped = row
            .get::<Option<Value>, _>(5)
            .as_ref()
            .and_then(Mapping::from_json);
        let asks = match (known, mapped) {
            (Some(known), Some(mapping))
                if ["mapped", "previewed", "partly_applied"].contains(&state.as_str()) =>
            {
                match self.modules().import_columns(known) {
                    Some(columns) => {
                        told(columns.asks(&mut reading, code, &mapping).await?, may_see)
                    }
                    None => Vec::new(),
                }
            }
            _ => Vec::new(),
        };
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
        let mut said = json!({
            "batch": code, "kind": kind, "file_name": row.get::<String, _>(1), "state": state,
            "total_rows": row.get::<i32, _>(3), "rows_held": row.get::<i64, _>(7), "columns": columns,
            "targets": listed, "missing": missing(&proposal, &fields),
            "mapping": mapping, "mapping_digest": row.get::<Option<String>, _>(6),
            "note": note,
        });
        for (name, asks) in asks {
            said[name] = asks;
        }
        Ok(said)
    }
}

/// What a file asks, as it may be told: the words of a line are a product's, and may be a person's too (a mug with a name on it). Who
/// may not see the file's cells reads how many things are asked, and who can answer does the rest.
fn told(asks: Vec<(&'static str, Value)>, shown: bool) -> Vec<(&'static str, Value)> {
    if shown {
        return asks;
    }
    asks.into_iter()
        .map(|(name, all)| (name, json!({"count": all["count"]})))
        .collect()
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
    /// The reasons of a file with people in it are personal: given to who holds the class, and the read is logged.
    pub reasons_shown: bool,
    /// The class of a field of the business's own in the file that its reader doesn't hold: a reason, and a note, may quote its values (M8).
    pub kept_by: Option<String>,
    /// Who brought the file in and who mapped it: whoever says yes to it reads whose work it is (M8). None: out of the reader's reach.
    pub uploaded_by: Option<String>,
    pub mapped_by: Option<String>,
    /// Column warnings without cell values, once per preview page.
    pub warnings: BTreeSet<String>,
    pub rows: Vec<(i64, ledger_control::imports::RowPlan)>,
    /// Of a kind whose rows make groups, what each group is beside its plan, by its first row (M8, task 9a).
    pub groups: BTreeMap<i64, Grouped>,
    /// What the whole file asks, and by which answers it is read, by the names a preview gives them (M8).
    pub asks: Vec<(&'static str, Value)>,
    /// The keys of the rows asked again since their request ended: the next one after the row's own.
    again: BTreeMap<i64, String>,
    known: ImportKind,
}

impl ImportPlan {
    /// The key of a row's command, or of the group's whose first row it is.
    pub fn key(&self, row: i64) -> String {
        self.again
            .get(&row)
            .cloned()
            .unwrap_or_else(|| key_of(&self.known, &self.file_digest, &self.mapping_digest, row))
    }
}

/// A group of rows as a page shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Grouped {
    pub name: String,
    pub rows: Vec<i64>,
    pub note: Option<String>,
    settle: Option<Value>,
    /// Each row with its group's name and its record's word, as they stay when its cells go (M8).
    kept: Vec<(i64, Value, Value)>,
}

impl Grouped {
    /// The question a person is asked when the page is applied, if there is one.
    pub fn would_ask(&self) -> Option<&str> {
        let settle = self.settle.as_ref()?;
        settle["ask"]["sentence"]
            .as_str()
            .or(settle["would_ask"].as_str())
    }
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

/// The columns that name a row's article outside, numbered from 1, its handle's first: none when the mapping doesn't say whose names they
/// are (`source`), or has no such column.
pub fn outside_columns(kind: &ImportKind, mapping: &Mapping) -> Option<Vec<usize>> {
    mapping.fixed.get("source")?;
    let column = |field: &str| {
        mapping
            .columns
            .iter()
            .find(|(_, mapped)| *mapped == field)
            .map(|(column, _)| *column)
    };
    let (first, rest) = kind.outside_by.split_first()?;
    let mut columns = vec![column(first)?];
    columns.extend(rest.iter().filter_map(|field| column(field)));
    Some(columns)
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
    /// The key its command runs under now (`control.row_tries`).
    runs_under: String,
}

/// The key a row's command runs under now, and how its request ended, in words, when that is the last word (M8).
struct Try {
    key: String,
    ended: Option<String>,
}

/// The tries of a page's rows, in their order.
async fn tries_in(
    reading: &mut Transaction<'static, Postgres>,
    page: &Page<'_>,
) -> Result<Vec<Try>, ErrorBody> {
    let keys: Vec<String> = (page.after + 1..=page.through)
        .map(|row| key_of(page.kind, page.file_digest, page.mapping_digest, row))
        .collect();
    let found: Value = sqlx::query_scalar("select control.row_tries($1)")
        .bind(json!(keys))
        .fetch_one(&mut **reading)
        .await
        .map_err(database)?;
    let found: Vec<Try> = (found.as_array().into_iter().flatten())
        .map(|one| Try {
            key: one["key"].as_str().unwrap_or_default().to_string(),
            ended: Some(&one["ended"])
                .filter(|ended| !ended.is_null())
                .map(|ended| format!("{}: not brought in", said_of_the_end(ended))),
        })
        .collect();
    if found.len() != keys.len() {
        return Err(ErrorBody::new(
            ErrorCode::Error,
            "the tries of a page are not as many as its rows",
        ));
    }
    Ok(found)
}

/// How a request ended, in words, and by whom (`control.request_end`).
pub(crate) fn said_of_the_end(ended: &Value) -> String {
    let (number, by) = (
        ended["request"].as_str().unwrap_or("?"),
        ended["by"].as_str().unwrap_or("?"),
    );
    if ended["erased"] == json!(true) {
        return format!("{number} was closed, as the person it names was erased");
    }
    match ended["status"].as_str() {
        Some("rejected") if ended["withdrawn"] == json!(true) => {
            format!("{number} was taken back by {by}")
        }
        Some("rejected") => format!("{number} was rejected by {by}"),
        Some("expired") => format!("{number} expired before anybody decided it"),
        _ => format!("{number} was approved by {by}, and refused then"),
    }
}

/// The answer to a held command sent again under its key once it was approved and booked: it is done, by which event and as which documents.
/// An agent told that it waits still would wait for ever, or ask once more under another key: a second sale. The result of the command
/// itself isn't here, with its amounts: `approval.get` tells what there is for who may read it.
pub(crate) fn done_since(end: &Value) -> Option<Value> {
    if end["status"] != "committed" {
        return None;
    }
    let number = end["request"].as_str()?;
    Some(json!({
        "request": number, "status": "committed", "decided_by": end["by"], "event": end["event"], "documents": end["documents"],
        "note": format!("done already: {number} was approved, and it was booked then. For the rest: approval get --request {number}"),
    }))
}

/// The answer to a held command sent again under its key after its request ended without it; none while it waits, or once it is done.
pub(crate) fn refused_as_ended(command: &str, end: &Value) -> Option<ErrorBody> {
    let (status, erased) = (end["status"].as_str()?, end["erased"] == json!(true));
    let again = match status {
        "rejected" => "",
        "expired" | "refused" if erased => "",
        "expired" | "refused" => "; to ask again, send it under a new key",
        _ => return None,
    };
    Some(
        ErrorBody::new(
            ErrorCode::Refused,
            format!("{command}: {}{again}", said_of_the_end(end)),
        )
        .with_rule("approval.not-pending", "gate")
        .with_fact("request", end["request"].clone())
        .with_fact("status", status),
    )
}

/// The plan of a page, in the transaction given: what the batch and the record say about each row
/// (`control.import_page`), and what each row is (`Planner::row`). One function for the preview's plan and for the
/// command that records an apply (task 6d).
async fn plan_rows(
    reading: &mut Transaction<'static, Postgres>,
    asked_page: Page<'_>,
) -> Result<Vec<Planned>, ErrorBody> {
    let tries = tries_in(reading, &asked_page).await?;
    let Page {
        code,
        kind,
        headers,
        mapping,
        fields,
        update,
        accounts,
        after,
        limit,
        ..
    } = asked_page;
    let keys: Vec<&str> = tries.iter().map(|one| one.key.as_str()).collect();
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
            let number = one["row"].as_i64().unwrap_or_default();
            let tried = usize::try_from(number - after - 1)
                .ok()
                .and_then(|place| tries.get(place));
            let situation = Situation {
                done: one["done"].as_bool().unwrap_or(false),
                first_row: one["first_row"].as_i64(),
                record: one["record"].as_str().map(str::to_string),
                item_held: one["item_held"].as_str().map(str::to_string),
                item_row: one["item_row"]
                    .as_i64()
                    .map(|row| (row, texts(&one["item_cells"]))),
                held: one["held"].as_str().map(str::to_string),
                ended: tried.and_then(|one| one.ended.clone()),
            };
            let event = one["event"].as_str().map(str::to_string);
            // a row whose cells are gone (M8) is done, or repeats another: its key says which, before its cells are asked
            let what = planner.row(&texts(&one["cells"]), &situation);
            Planned {
                row: number,
                what,
                event,
                key: one["key"].clone(),
                item: one["item"].clone(),
                runs_under: tried.map(|one| one.key.clone()).unwrap_or_default(),
            }
        })
        .collect())
}

/// The groups of a page as their cells read, and the first fault of each that has one. Apart from what waits for the database: what
/// it asks a cell with can't be kept while waiting. Third, the rows without a name of which the module says why they are passed over.
fn groups_read(
    page: &Page<'_>,
    by: &str,
    found: &[Value],
    columns: &dyn crate::module::ImportColumns,
) -> (Vec<Group>, BTreeMap<i64, RowFault>, BTreeMap<i64, String>) {
    let planner = Planner {
        kind: page.kind,
        mapping: page.mapping,
        targets: page.fields,
        update: page.update,
        headers: page.headers,
        fits: &fits,
        accounts: page.accounts,
    };
    let column = page
        .mapping
        .columns
        .iter()
        .find(|(_, field)| *field == by)
        .map(|(column, _)| *column);
    let (mut groups, mut faults) = (Vec::new(), BTreeMap::new());
    let mut unnamed: BTreeMap<i64, String> = BTreeMap::new();
    for one in found {
        let row = one["row"].as_i64().unwrap_or_default();
        let mut rows = Vec::new();
        // the cells of a group that is done went when its page was recorded (M8, 0080): nothing of it is asked again. While the
        // page is being recorded they are still there, and the module says what it writes beside the command
        let gone = one["rows"]
            .as_array()
            .is_some_and(|rows| rows.iter().all(|each| each["cells"].is_null()));
        for each in one["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|_| !gone)
        {
            let number = each["row"].as_i64().unwrap_or_default();
            match planner.values(number, &texts(&each["cells"])) {
                Ok(values) => rows.push((number, values)),
                // the first fault of the group is the group's
                Err(fault) => {
                    faults.entry(row).or_insert(fault);
                }
            }
        }
        if one["name"].is_null() {
            // a cell of such a row that can't be read is no news: the row says nothing without its name
            let values = rows
                .first()
                .map(|(_, values)| values.clone())
                .unwrap_or_default();
            match columns.nameless(page.kind.kind, &values) {
                Some(why) => {
                    faults.remove(&row);
                    unnamed.insert(row, why);
                }
                None => {
                    faults.insert(
                        row,
                        RowFault {
                            column,
                            header: column.and_then(|column| page.headers.get(column - 1).cloned()),
                            field: Some(by.to_string()),
                            why: format!("row {row}: no name says which rows it goes with"),
                        },
                    );
                }
            }
        } else if !gone && !faults.contains_key(&row) {
            groups.push(Group {
                row,
                name: one["name"].as_str().unwrap_or_default().to_string(),
                rows,
                done: !one["event"].is_null(),
            });
        }
    }
    (groups, faults, unnamed)
}

/// The plan of a page of a kind whose rows make groups (M8, task 9a): the groups whose first row is in the page, each with
/// its rows from anywhere in the file, planned by the module. Done, held and undone are the gate's to say, before any cell is
/// read; the module hears of a done group all the same, for what it settles beside the command.
async fn plan_groups(
    reading: &mut Transaction<'static, Postgres>,
    modules: &Modules,
    page: Page<'_>,
) -> Result<(Vec<Planned>, BTreeMap<i64, Grouped>), ErrorBody> {
    // a row's group has the name of its article outside, when the file says of which platform it is
    let by = match outside_columns(page.kind, page.mapping) {
        Some(_) => page.kind.outside_by[0],
        None => page.kind.group_by.unwrap_or_default(),
    };
    let columns = modules.import_columns(page.kind).ok_or_else(|| {
        invalid(format!(
            "the import of {} has no module here",
            page.kind.kind
        ))
    })?;
    let tries = tries_in(reading, &page).await?;
    let keys: Vec<&str> = tries.iter().map(|one| one.key.as_str()).collect();
    let mut asked = Map::from_iter([
        ("batch".to_string(), json!(page.code)),
        ("after".to_string(), json!(page.after)),
        ("limit".to_string(), json!(page.limit)),
        ("keys".to_string(), json!(keys)),
    ]);
    if let Some(columns) = outside_columns(page.kind, page.mapping) {
        asked.insert("outside_columns".into(), json!(columns));
    } else {
        asked.extend(place(page.mapping, by, "group_column", "group_fixed"));
    }
    asked.extend(place(
        page.mapping,
        page.kind.key_target.unwrap_or("code"),
        "item_column",
        "item_fixed",
    ));
    let found: Value = sqlx::query_scalar("select control.import_groups($1)")
        .bind(Value::Object(asked))
        .fetch_one(&mut **reading)
        .await
        .map_err(database)?;
    let found = found.as_array().cloned().unwrap_or_default();
    let (groups, mut faults, mut unnamed) = groups_read(&page, by, &found, columns);
    let planned = columns
        .groups(reading, page.code, page.mapping, &groups)
        .await?;
    if planned.len() != groups.len() {
        return Err(ErrorBody::new(
            ErrorCode::Error,
            "the module planned other groups than it was given",
        ));
    }
    let mut planned: BTreeMap<i64, GroupPlan> =
        groups.iter().map(|group| group.row).zip(planned).collect();
    let (mut rows, mut shown) = (Vec::new(), BTreeMap::new());
    for one in &found {
        let row = one["row"].as_i64().unwrap_or_default();
        let event = one["event"].as_str().map(str::to_string);
        let tried = usize::try_from(row - page.after - 1)
            .ok()
            .and_then(|place| tries.get(place));
        let mut what = match faults.remove(&row) {
            Some(fault) => GroupPlan::of(RowPlan::Fault(fault)),
            None if unnamed.contains_key(&row) => {
                GroupPlan::of(RowPlan::Skipped(unnamed.remove(&row).unwrap_or_default()))
            }
            None => planned
                .remove(&row)
                .unwrap_or_else(|| GroupPlan::of(RowPlan::Skipped("not planned".into()))),
        };
        if let Some(request) = one["held"].as_str() {
            what = GroupPlan::of(RowPlan::Held(request.to_string()));
        } else if let Some(undone) = one["undone"].as_str() {
            what = GroupPlan::of(RowPlan::Skipped(format!(
                "{undone} was reversed since: not booked again"
            )));
        } else if event.is_some() {
            what.plan = RowPlan::Done;
        } else if let Some(why) = tried.and_then(|one| one.ended.as_ref()) {
            what = GroupPlan::of(RowPlan::Skipped(why.clone()));
        }
        // a module knows its fields, the owner the headers of their file
        if let RowPlan::Fault(fault) = &mut what.plan
            && fault.column.is_none()
            && let Some((column, _)) = page
                .mapping
                .columns
                .iter()
                .find(|(_, field)| Some(*field) == fault.field.as_ref())
        {
            fault.column = Some(*column);
            fault.header = page.headers.get(column.saturating_sub(1)).cloned();
        }
        shown.insert(
            row,
            Grouped {
                name: one["name"].as_str().unwrap_or_default().to_string(),
                rows: one["rows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|each| each["row"].as_i64())
                    .collect(),
                note: what.note,
                settle: what.settle,
                kept: one["rows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|each| {
                        let row = each["row"].as_i64().unwrap_or_default();
                        (row, each["key"].clone(), each["item"].clone())
                    })
                    .collect(),
            },
        );
        rows.push(Planned {
            row,
            what: what.plan,
            event,
            key: Value::Null,
            item: Value::Null,
            runs_under: tried.map(|one| one.key.clone()).unwrap_or_default(),
        });
    }
    Ok((rows, shown))
}

/// The outcome of each row of a page, for the command that records an apply (task 6d), planned in its own
/// transaction: a row done is `applied`, with its event; held, `held`; a duplicate, `skipped`; every other row,
/// `failed`: a row whose command did not commit is not applied. What a row's command would be does not change its
/// outcome, so the record plans with no targets. A batch with no mapping, or a page beyond it, has no rows here:
/// `control.apply_import` refuses it, saying why. `settling`: whether the module writes what it has to beside the commands (that an
/// order was shipped, a question for a person): when a page is applied, not when the file is ended.
pub(crate) async fn outcomes_in(
    tx: &mut Transaction<'static, Postgres>,
    modules: &Modules,
    business: &str,
    code: &str,
    (after, limit): (i64, i64),
    settling: bool,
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
    let kind = kind_of(modules.import_kinds(), &row.get::<String, _>(0))?;
    let headers = texts(&row.get::<Value, _>(2));
    let mapping_digest: String = row.get::<Option<String>, _>(4).unwrap_or_default();
    let file_digest: String = row.get(5);
    // a kind with groups is planned with its fields: what is skipped is read in its cells
    let fields = if kind.group_by.is_some() {
        targets_in(tx, business, kind, modules).await?
    } else {
        Vec::new()
    };
    let page = Page {
        code,
        kind,
        headers: &headers,
        mapping: &mapping,
        mapping_digest: &mapping_digest,
        file_digest: &file_digest,
        fields: &fields,
        update: &[],
        accounts: &BTreeMap::new(),
        after,
        limit,
        through: (after + limit).min(total),
    };
    let (planned, groups) = if kind.group_by.is_some() {
        let (planned, groups) = plan_groups(tx, modules, page).await?;
        if let Some(columns) = modules.import_columns(kind).filter(|_| settling) {
            // a group whose command did not commit leaves nothing: it is planned again with the next page
            let settle = planned
                .iter()
                .filter(|one| !matches!(one.what, RowPlan::Command(_) | RowPlan::Held(_)))
                .filter_map(|one| groups.get(&one.row)?.settle.clone())
                .collect();
            columns.settled(tx, &mapping, settle).await?;
        }
        (planned, groups)
    } else {
        (plan_rows(tx, page).await?, BTreeMap::new())
    };
    Ok(planned
        .into_iter()
        .flat_map(|planned| {
            let outcome = match planned.what {
                RowPlan::Done => "applied",
                RowPlan::Held(_) => "held",
                RowPlan::DuplicateOfRow(_)
                | RowPlan::DuplicateOfRecord(_)
                | RowPlan::Skipped(_) => "skipped",
                RowPlan::Fault(_) | RowPlan::Command(_) => "failed",
            };
            // the outcome of a group is each of its rows', each with the group's name and its own id: they stay when its cells
            // go. The event is an applied row's alone
            let event = planned.event.filter(|_| outcome == "applied");
            let rows = match groups.get(&planned.row) {
                Some(group) => group.kept.clone(),
                None => vec![(planned.row, planned.key, planned.item)],
            };
            rows.into_iter()
                .map(move |(row, key, item)| {
                    json!({"row": row, "outcome": outcome, "event": event, "key": key, "item": item})
                })
                .collect::<Vec<_>>()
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
                    to_char(b.uploaded_at at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"'), \
                    (select a.code from foundation.actor a where a.business_id = b.business_id and a.id = b.uploaded_by), \
                    (select a.code from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
                      where e.business_id = b.business_id and e.id = b.mapped_event_id) \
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
        let page = Page {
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
        };
        let (planned, groups) = if known.group_by.is_some() {
            plan_groups(&mut reading, self.modules(), page).await?
        } else {
            (plan_rows(&mut reading, page).await?, BTreeMap::new())
        };
        let again: BTreeMap<i64, String> = planned
            .iter()
            .filter(|one| one.runs_under != key_of(known, &file_digest, &mapping_digest, one.row))
            .map(|one| (one.row, one.runs_under.clone()))
            .collect();
        let mut rows: Vec<(i64, RowPlan)> = planned
            .into_iter()
            .map(|planned| (planned.row, planned.what))
            .collect();
        let mut warnings = BTreeSet::new();
        if let Some(columns) = self.modules().import_columns(known) {
            warnings.extend(columns.unread(&headers));
        }
        if let Some(columns) = self
            .modules()
            .import_columns(known)
            .filter(|_| known.group_by.is_none())
        {
            let uploaded_at: String = row.get(8);
            for (_, what) in &mut rows {
                if let RowPlan::Command(command) = what {
                    columns.row(&mapping, &uploaded_at, &mut command.inputs, &mut warnings);
                }
            }
        }
        let shown = !known.personal || row.get::<bool, _>(7);
        let own = self.dictionary().await?;
        let classes = self.classes_of(principal).await;
        let kept = mapping
            .columns
            .values()
            .chain(mapping.fixed.keys())
            .find_map(|field| kept_by(self.modules(), known, &own, &classes, field));
        let asks = match self.modules().import_columns(known) {
            Some(columns) if step == "import.preview" => {
                told(columns.asks(&mut reading, code, &mapping).await?, shown)
            }
            _ => Vec::new(),
        };
        if known.personal && shown {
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
            kept_by: kept,
            uploaded_by: row.get(9),
            mapped_by: row.get(10),
            warnings,
            rows,
            groups,
            asks,
            again,
            known: *known,
        })
    }
}
