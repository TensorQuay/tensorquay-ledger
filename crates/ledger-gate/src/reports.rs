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

/// The one line about figures made from balances that the last nightly comparison left in doubt.
fn doubt_words(doubt: &Value) -> String {
    let day = doubt["day"].as_str().unwrap_or_default();
    let day = ledger_control::reports::day_words(day).unwrap_or_else(|| day.to_string());
    let what = match doubt["found"].as_i64() {
        Some(1) => "found 1 difference in the whole business".to_string(),
        Some(found) => format!("found {found} differences in the whole business"),
        None => "did not end".to_string(),
    };
    format!(
        "These figures may be wrong: they are made from the balances, and the last nightly comparison of the balances with the \
         entries, of {day}, {what}"
    )
}

/// The model of a business as one JSON value: its subjects, each with its live measures and its groupings, and
/// the business's dimensions and the fields of its dictionary on parties, items, variants and lines. A dimension groups whatever its
/// status: the lines of the past still carry its values.
const MODEL: &str = "select jsonb_build_object( \
    'subjects', coalesce((select jsonb_agg(jsonb_build_object( \
        'code', s.code, 'view', s.view_name, 'day_column', s.day_column, 'unit_column', s.unit_column, \
        'dims_column', s.dims_column, 'party_column', s.party_column, 'item_column', s.item_column, \
        'variant_column', s.variant_column, 'line_fields_column', s.line_fields_column, \
        'at_column', (select a.attname from pg_catalog.pg_attribute a \
                       where a.attrelid = to_regclass(format('reporting.%I', s.view_name)) and a.attname = 'at' \
                         and not a.attisdropped and a.atttypid = 'timestamptz'::regtype), \
        'measures', coalesce((select jsonb_agg(jsonb_build_object( \
            'code', m.code, 'version', m.version, 'kind', m.kind, 'aggregate', m.aggregate, \
            'column', m.column_name, 'sign', m.sign, 'value_kind', m.value_kind, 'expression', m.expression, \
            'places', m.places, 'origin', m.origin, 'filter', m.filter, 'window', m.window_words, \
            'empty_note', m.empty_note, 'label', m.label, 'unit', m.unit, \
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
            'code', g.code, 'kind', g.kind, 'column', g.column_name, 'origin', g.origin, 'label', g.label) order by g.code) \
          from control.report_grouping g \
         where g.business_id = s.business_id and g.subject_code = s.code), '[]'::jsonb)) order by s.code) \
      from control.report_subject s where s.business_id = $1::uuid), '[]'::jsonb), \
    'dimensions', coalesce((select jsonb_agg(d.code order by d.code) from foundation.dimension d \
                             where d.business_id = $1::uuid), '[]'::jsonb), \
    'fields', coalesce((select jsonb_agg(jsonb_build_object( \
        'record_type', f.record_type, 'name', f.name, 'class', f.field_class, 'slot', f.slot, 'label', f.label) \
        order by f.record_type, f.name) \
      from foundation.field_def f \
     where f.business_id = $1::uuid and f.record_type in ('party', 'item', 'variant', 'line') and f.origin <> 'core' \
       and f.slot is not null \
       and f.status = 'active'), '[]'::jsonb))";

/// Whether the database stopped a statement at its time limit.
fn stopped_by_the_limit(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(db) if db.code().as_deref() == Some("57014"))
}

async fn named(
    tx: &mut Transaction<'_, Postgres>,
    asks: &'static str,
    business: &str,
    codes: &[String],
) -> Result<Value, ErrorBody> {
    let rows: Vec<(String, String)> = sqlx::query_as(asks)
        .bind(business)
        .bind(codes)
        .fetch_all(&mut **tx)
        .await
        .map_err(database)?;
    Ok(Value::Object(
        rows.into_iter()
            .map(|(code, name)| (code, Value::String(name)))
            .collect(),
    ))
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

/// The lists a name on a report comes from. A report is read with `journal-read` and a list with `master-data-read`: a name
/// is given only to who may read the list it is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum List {
    Accounts,
    Items,
    Units,
}

impl List {
    /// The read that gives it, and what that is asked with.
    fn read(self) -> (&'static str, Map<String, Value>) {
        match self {
            List::Accounts => ("account.list", Map::new()),
            List::Items => (
                "record.list",
                Map::from_iter([("type".to_string(), json!("item"))]),
            ),
            List::Units => ("unit.list", Map::new()),
        }
    }
}

/// What the codes of a column are called, for a page (M8), and the list that says so: asked in the reader's own session, for
/// the codes its rows show, and within what the list itself shows. Which record a code is of is the subject's: `item` is an
/// article in the journal, and a style in a customer's purchases. Never for `party`: a customer's name is personal data, and
/// the code stands there alone.
fn names_of(subject: &str, column: &str) -> Option<(List, &'static str)> {
    const ACCOUNTS: &str = "select a.code, a.name from kernel.account a \
          where a.business_id = $1::uuid and a.code = any($2) \
            and (a.org_unit_id is null or foundation.sees_unit(a.org_unit_id))";
    // with its size and colour, unless a word of the name says it already: "Court shoe, black, 38"; what the reader may see of them
    const ARTICLES: &str = "select x.sku, v.name || coalesce((select string_agg(', ' || a.value, '' order by a.key) \
             from kernel.variant_attributes_seen s cross join jsonb_each_text(s.attributes) a \
            where s.business_id = x.business_id and s.variant_id = x.id \
              and a.value <> '' and not (lower(a.value) = any (regexp_split_to_array(lower(v.name), '[[:space:],/()-]+')))), '') \
            from kernel.item_variant x \
           join kernel.item_version v on v.business_id = x.business_id and v.item_id = x.item_id \
            and v.superseded_by_event_id is null \
          where x.business_id = $1::uuid and x.sku = any($2)";
    const STYLES: &str = "select i.code, v.name from kernel.item i \
           join kernel.item_version v on v.business_id = i.business_id and v.item_id = i.id \
            and v.superseded_by_event_id is null \
          where i.business_id = $1::uuid and i.code = any($2)";
    const UNITS: &str = "select u.code, u.name from foundation.org_unit u \
          where u.business_id = $1::uuid and u.code = any($2)";
    match (subject, column) {
        ("journal_line", "account") => Some((List::Accounts, ACCOUNTS)),
        ("journal_line", "item") | ("purchase", "sku") => Some((List::Items, ARTICLES)),
        ("journal_line", "item_code") | ("purchase", "item") => Some((List::Items, STYLES)),
        ("journal_line" | "purchase", "unit") => Some((List::Units, UNITS)),
        _ => None,
    }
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
                        for word in ["label", "unit"] {
                            if !measure[word].is_null() {
                                shown[word] = measure[word].clone();
                            }
                        }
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
        self.saved_answered(principal, inputs, false).await
    }

    async fn saved_answered(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
        for_a_page: bool,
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
        let mut answer = self.answered(principal, &question, for_a_page).await?;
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
                self.saved_answered(principal, &asked, true).await?
            }
            (false, true) => self.answered(principal, &asked, true).await?,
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
        self.answered(principal, inputs, false).await
    }

    /// The lists this reader may read, asked as the gate asks before it gives one.
    async fn lists_open_to(&self, principal: &Principal) -> Result<Vec<List>, ErrorBody> {
        let (holdings, now) = self.holdings(principal).await?;
        let open = |list: &List| {
            let (read, inputs) = list.read();
            let group = self.catalogue().group(read);
            ledger_control::authorize_on(&holdings, now, principal, read, group, &inputs).is_ok()
        };
        Ok([List::Accounts, List::Items, List::Units]
            .into_iter()
            .filter(open)
            .collect())
    }

    /// The same; for a page or a file it says too whether the period begins where the reader's books do.
    async fn answered(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
        for_a_page: bool,
    ) -> Result<Value, ErrorBody> {
        let invalid = |faults: Vec<String>| ErrorBody::new(ErrorCode::Invalid, faults.join("; "));
        let question = Question::parse(inputs).map_err(invalid)?;
        // before the transaction, which holds a connection of its own
        let lists = self.lists_open_to(principal).await?;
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
        // a column whose list the reader may not read has no names: its codes stand alone
        let names_for = |column: &str| {
            names_of(&statement.subject, column)
                .filter(|(list, _)| lists.contains(list))
                .map(|(_, asks)| asks)
        };
        let mut names = Map::new();
        for (at, column) in statement.columns.iter().enumerate() {
            let Some(asks) = names_for(&column.code).filter(|_| column.measure.is_none()) else {
                continue;
            };
            let mut codes: Vec<String> = found
                .iter()
                .take(statement.limit)
                .filter_map(|row| row.get::<Option<String>, _>(at))
                .collect();
            // a filter's too: "Only: Bugis shop"
            codes.extend(
                statement
                    .filters
                    .iter()
                    .filter(|f| f.grouping == column.code)
                    .flat_map(|f| f.values.iter().cloned()),
            );
            codes.sort_unstable();
            codes.dedup();
            names.insert(
                column.code.clone(),
                named(&mut tx, asks, &self.business, &codes).await?,
            );
        }
        for filter in &statement.filters {
            if let (Some(asks), false) = (
                names_for(&filter.grouping),
                names.contains_key(&filter.grouping),
            ) {
                let known = named(&mut tx, asks, &self.business, &filter.values).await?;
                names.insert(filter.grouping.clone(), known);
            }
        }
        // whether the period begins where this reader's books do: then a page says "All days"
        let all_days = match (&statement.period.0, for_a_page) {
            (Some(from), true) => Some(
                sqlx::query_scalar::<_, bool>(sqlx::AssertSqlSafe(
                    statement.nothing_before.clone(),
                ))
                .bind(&self.business)
                .bind(from)
                .fetch_one(&mut *tx)
                .await
                .map_err(database)?,
            ),
            _ => None,
        };
        // figures made from the balances are as good as the balances: when the last night's comparison left a doubt, the answer
        // says so (M8). Asked for a day of long ago, the lines are read, and nothing hangs on a balance.
        let doubt: Option<Value> = match &statement.standing {
            Some(first) => sqlx::query_scalar(
                "select case when kernel.nearer_now($1::date) then control.balances_in_doubt() end",
            )
            .bind(first)
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?,
            None => None,
        };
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
        // the days that were counted, so that a figure can always be asked for again; and the words, when it was words
        let mut period = json!({"from": statement.period.0, "to": statement.period.1});
        if let Some(asked) = &statement.period_asked {
            period["asked"] = json!(asked);
        }
        if let Some(all_days) = all_days {
            period["all_days"] = json!(all_days);
        }
        // what a page writes over each column, and what its values are; programs go on by the codes
        let heads: Map<String, Value> = statement
            .heads()
            .into_iter()
            .map(|(code, head)| {
                // whether its values are codes of a list that has names, which who may not read it doesn't get
                let codes = names_of(&statement.subject, &code).is_some();
                let mut said = json!({"label": head.label, "unit": head.unit});
                if codes {
                    said["codes"] = json!(true);
                }
                (code, said)
            })
            .collect();
        let mut answer = json!({
            "subject": statement.subject,
            "as_of": as_of,
            "period": period,
            "filters": filters,
            "columns": columns,
            "heads": heads,
            "names": names,
            "row_count": rows.len(),
            // what the rows come to, when all of them are here
            "sums": if more { Vec::new() } else { statement.sums(&rows) },
            "rows": rows,
            "more": more,
            "measures": measures,
            "notes": notes,
            // the days a window that counts back ended on, as a day and in words, when a measure has one
            "window_to": statement.window_to,
            "window_words": window_words,
            // the day a record's fields were read as of
            "fields_as_of": statement.fields_on,
        });
        if let Some(doubt) = doubt {
            answer["doubt"] = json!(doubt_words(&doubt));
        }
        Ok(answer)
    }
}
