//! Reports at the gate (milestone M7, task 5; design `m7-shared-services.md`, "Task 5 in detail"; decision 0013).
//!
//! `report.query` is a read: the question is checked and built by `ledger_control::reports`, which touches nothing;
//! here it is run. The transaction is the caller's session (its business, its units, its classes, the time limit of
//! every read) and is read only: the subject's view runs as the caller, so the row-level security of the entries
//! decides which lines are summed, and no statement inside it can write.

use crate::{Gate, Principal, database};
use ledger_api::{ErrorBody, ErrorCode};
use ledger_control::reports::{Model, Question, build};
use serde_json::{Map, Value, json};
use sqlx::{Postgres, Row, Transaction};

/// The model of a business as one JSON value: its subjects, each with its live measures and its groupings, and
/// the business's dimensions and the fields of its dictionary on parties, items, variants and lines. A dimension groups whatever its
/// status: the lines of the past still carry its values.
const MODEL: &str = "select jsonb_build_object( \
    'subjects', coalesce((select jsonb_agg(jsonb_build_object( \
        'code', s.code, 'view', s.view_name, 'day_column', s.day_column, 'unit_column', s.unit_column, \
        'dims_column', s.dims_column, 'party_column', s.party_column, 'item_column', s.item_column, \
        'variant_column', s.variant_column, 'line_fields_column', s.line_fields_column, \
        'measures', coalesce((select jsonb_agg(jsonb_build_object( \
            'code', m.code, 'version', m.version, 'kind', m.kind, 'aggregate', m.aggregate, \
            'column', m.column_name, 'sign', m.sign, 'value_kind', m.value_kind, 'expression', m.expression, \
            'places', m.places, 'origin', m.origin, 'filter', m.filter, 'window', m.window_words, \
            'empty_note', m.empty_note, \
            'field', (select jsonb_build_object('record_type', f.record_type, 'name', f.name, 'slot', f.slot, \
                                                'class', f.field_class) \
                        from foundation.field_def f \
                       where f.business_id = m.business_id and f.record_type = m.field_record_type \
                         and f.name = m.field_name and f.status = 'active' and f.slot is not null)) order by m.code) \
          from control.report_measure m \
         where m.business_id = s.business_id and m.subject_code = s.code \
           and m.retired_event_id is null \
           and (m.field_name is null or exists ( \
                  select 1 from foundation.field_def f \
                   where f.business_id = m.business_id and f.record_type = m.field_record_type \
                     and f.name = m.field_name and f.status = 'active' and f.slot is not null))), '[]'::jsonb), \
        'groupings', coalesce((select jsonb_agg(jsonb_build_object( \
            'code', g.code, 'kind', g.kind, 'column', g.column_name, 'origin', g.origin) order by g.code) \
          from control.report_grouping g \
         where g.business_id = s.business_id and g.subject_code = s.code), '[]'::jsonb)) order by s.code) \
      from control.report_subject s where s.business_id = $1::uuid), '[]'::jsonb), \
    'dimensions', coalesce((select jsonb_agg(d.code order by d.code) from foundation.dimension d \
                             where d.business_id = $1::uuid), '[]'::jsonb), \
    'fields', coalesce((select jsonb_agg(jsonb_build_object( \
        'record_type', f.record_type, 'name', f.name, 'class', f.field_class, 'slot', f.slot) \
        order by f.record_type, f.name) \
      from foundation.field_def f \
     where f.business_id = $1::uuid and f.record_type in ('party', 'item', 'variant', 'line') and f.origin <> 'core' \
       and f.slot is not null \
       and f.status = 'active'), '[]'::jsonb))";

/// Whether the database stopped a statement at its time limit.
fn stopped_by_the_limit(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(db) if db.code().as_deref() == Some("57014"))
}

/// The day it is where the business is, as `YYYY-MM-DD`: a period that is running ends there.
pub(crate) async fn today_of(
    tx: &mut Transaction<'_, Postgres>,
    business: &str,
) -> Result<String, ErrorBody> {
    sqlx::query_scalar(
        "select to_char(now() at time zone b.time_zone, 'YYYY-MM-DD') from foundation.business b where b.id = $1::uuid",
    )
    .bind(business)
    .fetch_one(&mut **tx)
    .await
    .map_err(database)
}

/// The model of a business, read in a transaction of its session: as the builder takes it, and as it was read (with
/// each measure's and grouping's origin, for the list).
pub(crate) async fn model(
    tx: &mut Transaction<'_, Postgres>,
    business: &str,
) -> Result<(Model, Value), ErrorBody> {
    let read: Value = sqlx::query_scalar(MODEL)
        .bind(business)
        .fetch_one(&mut **tx)
        .await
        .map_err(database)?;
    let model = Model::from_json(&read).map_err(|problem| {
        eprintln!("ledger-gate: the reporting model does not read: {problem}");
        ErrorBody::new(ErrorCode::Error, "the reporting model cannot be read")
    })?;
    Ok((model, read))
}

impl Gate {
    /// `measure.list`: what can be asked. Each subject with its measures (a base measure's definition in words, a
    /// business measure's expression) and its groupings; and the business's dimensions.
    pub(crate) async fn measures(&self, principal: &Principal) -> Result<Value, ErrorBody> {
        let mut reading = self.session(principal).await?;
        let (model, read) = model(&mut reading, &self.business).await?;
        reading.rollback().await.map_err(database)?;
        let subjects: Vec<Value> = read["subjects"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|subject| {
                let base = model.subjects.iter().find(|of| subject["code"] == of.code.as_str());
                let measures: Vec<Value> = subject["measures"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|measure| {
                        let mut shown = json!({"code": measure["code"], "version": measure["version"],
                                               "kind": measure["kind"], "value": measure["value_kind"],
                                               "origin": measure["origin"]});
                        if measure["kind"] == "business" {
                            shown["definition"] = measure["expression"].clone();
                            shown["places"] = measure["places"].clone();
                        } else {
                            let words = base
                                .and_then(|of| of.measures.iter().find(|m| measure["code"] == m.code.as_str()))
                                .map(|m| m.definition());
                            shown["definition"] = json!(words);
                        }
                        shown
                    })
                    .collect();
                let groupings: Vec<Value> = subject["groupings"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|g| json!({"code": g["code"], "kind": g["kind"], "origin": g["origin"]}))
                    .collect();
                json!({"code": subject["code"], "measures": measures, "groupings": groupings})
            })
            .collect();
        Ok(json!({"subjects": subjects, "dimensions": read["dimensions"]}))
    }

    /// `report.run` (task 5f): a saved report asked now, as the principal. The question is the one that was saved; a
    /// period given now takes the place of the saved one. The answer names the report and its version.
    pub(crate) async fn run_report(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        let code = inputs
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let mut looking = self.session(principal).await?;
        let saved = sqlx::query(
            "select s.version, s.name, s.question from control.saved_report s \
              where s.business_id = $1::uuid and s.code = $2 and s.retired_event_id is null",
        )
        .bind(&self.business)
        .bind(code)
        .fetch_optional(&mut *looking)
        .await
        .map_err(database)?;
        looking.rollback().await.map_err(database)?;
        let Some(saved) = saved else {
            return Err(ErrorBody::new(
                ErrorCode::Invalid,
                format!("there is no report {code}: tql report list shows the saved reports"),
            ));
        };
        let mut question = saved
            .get::<Value, _>(2)
            .as_object()
            .cloned()
            .unwrap_or_default();
        if let Some(period) = inputs.get("period") {
            question.insert("period".into(), period.clone());
        }
        let mut answer = self.report(principal, &question).await?;
        answer["report"] = json!({"code": code, "version": saved.get::<i32, _>(0), "name": saved.get::<Option<String>, _>(1)});
        Ok(answer)
    }

    /// `report.render` (M7, task 8d): the answer a page or a file is made from, as the caller asks it: a saved report
    /// by its `code` (and `period`), or a question by its own inputs; one of the two. A file holds no more rows than
    /// the export limit, which is known here.
    pub(crate) async fn report_render(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        let invalid = |message: String| ErrorBody::new(ErrorCode::Invalid, message);
        let format = inputs
            .get("format")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !matches!(format, "pdf" | "csv") {
            return Err(invalid(format!(
                "format is pdf (one page) or csv (a file of its rows), not {format}"
            )));
        }
        let mut asked = inputs.clone();
        asked.remove("format");
        let answer = match (asked.contains_key("code"), asked.contains_key("measures")) {
            (true, false) => {
                if let Some(other) = asked
                    .keys()
                    .find(|name| !matches!(name.as_str(), "code" | "period"))
                {
                    return Err(invalid(format!(
                        "a saved report is asked as it was saved, with its code and a period at most: {other} is a \
                         question's"
                    )));
                }
                self.run_report(principal, &asked).await?
            }
            (false, true) => self.report(principal, &asked).await?,
            _ => {
                return Err(invalid(
                    "give a saved report's code, or a question's measures: one of the two"
                        .to_string(),
                ));
            }
        };
        let rows = answer["row_count"].as_u64().unwrap_or_default();
        if format == "csv" && rows > self.export_max_rows as u64 {
            return Err(invalid(format!(
                "the report has {rows} rows, more than a file holds ({}, LEDGER_EXPORT_MAX_ROWS): narrow the question",
                self.export_max_rows
            )));
        }
        Ok(answer)
    }

    /// `report.list` (task 5f): the saved reports, each with its question as it was given.
    pub(crate) async fn saved_reports(&self, principal: &Principal) -> Result<Value, ErrorBody> {
        let mut listing = self.session(principal).await?;
        let reports: Value = sqlx::query_scalar(
            "select coalesce(jsonb_agg(jsonb_build_object('code', s.code, 'version', s.version, 'name', s.name, \
                                                          'origin', s.origin, 'question', s.question) order by s.code), \
                             '[]'::jsonb) \
               from control.saved_report s where s.business_id = $1::uuid and s.retired_event_id is null",
        )
        .bind(&self.business)
        .fetch_one(&mut *listing)
        .await
        .map_err(database)?;
        listing.rollback().await.map_err(database)?;
        Ok(json!({"reports": reports}))
    }

    /// `report.query`: a question answered, as the principal.
    pub(crate) async fn report(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        let invalid = |faults: Vec<String>| ErrorBody::new(ErrorCode::Invalid, faults.join("; "));
        let question = Question::parse(inputs).map_err(invalid)?;
        let mut tx = self.session(principal).await?;
        // read only before anything is read: whatever a statement of this transaction tries, it writes nothing. A day
        // is written year first, whatever the server's own style.
        sqlx::query("set transaction read only")
            .execute(&mut *tx)
            .await
            .map_err(database)?;
        sqlx::query("set local datestyle = 'ISO, YMD'")
            .execute(&mut *tx)
            .await
            .map_err(database)?;
        let (model, _) = model(&mut tx, &self.business).await?;
        let today = today_of(&mut tx, &self.business).await?;
        let statement = build(&model, &question, &self.business, &today).map_err(invalid)?;
        // a field of a class the asker does not hold: refused, naming it, before anything is read. Never emptied.
        if !statement.needs.is_empty() {
            let held: String =
                sqlx::query_scalar("select coalesce(current_setting('ledger.classes', true), '')")
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(database)?;
            let held: Vec<&str> = held.split(',').collect();
            let lacking: Vec<String> = statement
                .needs
                .iter()
                .filter(|(_, class)| class != "public" && !held.contains(&class.as_str()))
                .map(|(field, class)| format!("{field} is of the class {class}"))
                .collect();
            if !lacking.is_empty() {
                return Err(ErrorBody::new(
                    ErrorCode::Forbidden,
                    format!(
                        "{}, which you do not hold: nothing is returned",
                        lacking.join("; ")
                    ),
                ));
            }
        }
        // the statement is the builder's own text: the model's names, quoted, and binds
        let mut query = sqlx::query(sqlx::AssertSqlSafe(statement.sql.clone()));
        for bind in &statement.binds {
            query = query.bind(bind);
        }
        let found = query.fetch_all(&mut *tx).await.map_err(|error| {
            if stopped_by_the_limit(&error) {
                // a sum over part of the rows is a wrong figure: no row is returned (decision 0013)
                ErrorBody::new(
                    ErrorCode::Error,
                    "the time limit stopped the question, and nothing is returned: ask for less (a shorter period, \
                     fewer groupings)",
                )
            } else {
                database(error)
            }
        })?;
        let as_of: String = sqlx::query_scalar(
            "select to_char(now() at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        let window_words = statement
            .window_to
            .as_deref()
            .and_then(|to| ledger_control::reports::window_words(&statement.window_days, to));
        tx.rollback().await.map_err(database)?;

        let more = found.len() > statement.limit;
        // each row as the builder gives it: a business measure is worked out here, from the row's base values
        let mut rows = Vec::new();
        let mut unworked: Vec<(String, usize, String)> = Vec::new();
        for row in found.iter().take(statement.limit) {
            let texts: Vec<Option<String>> = (0..row.len()).map(|at| row.get(at)).collect();
            let (shown, problems) = statement.row(&texts);
            for (measure, why) in problems {
                match unworked.iter_mut().find(|(code, _, _)| code == &measure) {
                    Some((_, count, _)) => *count += 1,
                    None => unworked.push((measure, 1, why)),
                }
            }
            rows.push(Value::Object(shown));
        }
        let notes: Vec<Value> = unworked
            .iter()
            .map(|(measure, count, why)| json!({"measure": measure, "rows": count, "why": why}))
            .collect();
        let measures: Vec<Value> = statement
            .columns
            .iter()
            .filter_map(|column| {
                column.measure.as_ref().map(|used| {
                    let mut shown = json!({"code": column.code, "version": used.version, "definition": used.definition});
                    // what kind of value it is, as measure.list names it: a page shows money in its currency's
                    // decimals, a count whole (M7, task 8d)
                    if let Some(kind) = column.value_kind {
                        shown["value"] = json!(kind.word());
                    }
                    if let Some(places) = used.places {
                        shown["places"] = json!(places);
                    }
                    if !used.uses.is_empty() {
                        let uses: Vec<Value> = used
                            .uses
                            .iter()
                            .map(|(code, version)| json!({"code": code, "version": version}))
                            .collect();
                        shown["uses"] = Value::Array(uses);
                    }
                    shown
                })
            })
            .collect();
        let filters: Vec<Value> = statement
            .filters
            .iter()
            .map(|f| json!({"grouping": f.grouping, "operator": f.operator, "values": f.values}))
            .collect();
        let columns: Vec<&str> = statement.columns.iter().map(|c| c.code.as_str()).collect();
        Ok(json!({
            "subject": statement.subject,
            "as_of": as_of,
            "period": {"from": statement.period.0, "to": statement.period.1},
            "filters": filters,
            "columns": columns,
            "row_count": rows.len(),
            "rows": rows,
            "more": more,
            "measures": measures,
            "notes": notes,
            // the days a window that counts back ended on, as a day and in words, when a measure has one
            "window_to": statement.window_to,
            "window_words": window_words,
            // the day a record's fields were read as of
            "fields_as_of": statement.fields_on,
        }))
    }
}
