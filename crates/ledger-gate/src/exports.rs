//! The rows a file is made of (milestone M7, task 8a; design `m7-shared-services.md`, "Task 8 in detail"). The gate
//! reads them as the caller, in the caller's session, so row-level security decides what a file holds; the file itself
//! is made by `ledger-services::exports`. A line is in its entry's unit and is seen when its entry is (migrations 0011,
//! 0015), so a caller sees an entry whole or not at all.

use super::*;
use sqlx::Row;

/// The codes a list may be narrowed by: the input, what it names, and how to find one the caller can see.
const NAMED: [(&str, &str, &str); 3] = [
    (
        "account",
        "account",
        "select 1 from kernel.account where business_id = $1::uuid and upper(code) = upper($2)",
    ),
    (
        "unit",
        "unit",
        "select 1 from foundation.org_unit where business_id = $1::uuid and upper(code) = upper($2)",
    ),
    (
        "document",
        "document",
        "select 1 from kernel.document where business_id = $1::uuid and number = $2",
    ),
];

/// The most rows a file read gives, unless `ledgerd` sets another (`LEDGER_EXPORT_MAX_ROWS`).
pub const DEFAULT_EXPORT_MAX_ROWS: usize = 100_000;

/// The lines of the accountant's file. Beside the days stand the moments they lie in, only those that were asked for: one month of a
/// shop of some years is found by an index (M8).
fn lines_sql(from: bool, to: bool) -> String {
    let moments = ledger_control::reports::moments(
        "e.effective_at",
        from.then_some("$2"),
        to.then_some("$3"),
    );
    let moments: String = moments
        .iter()
        .map(|bound| format!("and {bound} "))
        .collect();
    format!(
        "select (e.effective_at at time zone b.time_zone)::date::text, d.number, l.line_no, \
                    a.code, a.name, ev.reason, l.amount_minor, l.currency, u.code, p.code, ev.seq \
               from kernel.entry e \
               join foundation.business b on b.id = e.business_id \
               join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id \
               join kernel.account a on a.business_id = l.business_id and a.id = l.account_id \
               join foundation.org_unit u on u.business_id = l.business_id and u.id = l.org_unit_id \
               join kernel.event ev on ev.business_id = e.business_id and ev.id = e.event_id \
               left join kernel.document d on d.business_id = e.business_id and d.id = e.document_id \
               left join kernel.party p on p.business_id = l.business_id and p.id = l.party_id \
              where e.business_id = $1::uuid and e.kind = 'money' and e.phase = 'posted' \
                and ($2::date is null or (e.effective_at at time zone b.time_zone)::date >= $2::date) \
                and ($3::date is null or (e.effective_at at time zone b.time_zone)::date <= $3::date) \
                {moments} \
                and ($4::text is null or upper(a.code) = upper($4) or ($8 and exists ( \
                     select 1 from kernel.entry_line ol \
                       join kernel.account oa on oa.business_id = ol.business_id and oa.id = ol.account_id \
                      where ol.business_id = e.business_id and ol.entry_id = e.id \
                        and upper(oa.code) = upper($4)))) \
                and ($5::text is null or upper(u.code) = upper($5)) \
                and ($6::text is null or d.number = $6) \
              order by e.effective_at, ev.seq, e.id, l.line_no \
              limit $7"
    )
}

impl Gate {
    /// The most rows a file read gives (M7, task 8a).
    pub fn with_export_max_rows(mut self, rows: usize) -> Self {
        self.export_max_rows = rows.max(1);
        self
    }

    /// `entry.list` and `export.entries`: the posted money lines that take effect from `from` to `to`, days on the
    /// business's own clock, with their names; for one account, one unit or one document when asked. With
    /// `whole_entries` (the file), an account keeps each entry that has a line on it whole, so the file still
    /// balances; without (`entry.list`), the account's lines alone. A code that names nothing the caller can see is
    /// refused. More than the limit is refused, never cut.
    pub(crate) async fn entry_rows(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        inputs: &Map<String, Value>,
        whole_entries: bool,
    ) -> Result<Value, ErrorBody> {
        let given = |name: &str| inputs.get(name).and_then(Value::as_str);
        let (from, to) = (given("from"), given("to"));
        if let (Some(from), Some(to)) = (from, to)
            && from > to
        {
            return Err(ErrorBody::new(
                ErrorCode::Invalid,
                format!("from {from} is after to {to}"),
            ));
        }
        for (name, what, there) in NAMED {
            let Some(code) = given(name) else { continue };
            let found: Option<i32> = sqlx::query_scalar(there)
                .bind(&self.business)
                .bind(code)
                .fetch_optional(&mut **tx)
                .await
                .map_err(database)?;
            if found.is_none() {
                return Err(ErrorBody::new(
                    ErrorCode::Invalid,
                    format!("there is no {what} {code}"),
                ));
            }
        }
        let limit = self.export_max_rows;
        let rows = sqlx::query(sqlx::AssertSqlSafe(lines_sql(from.is_some(), to.is_some())))
            .bind(&self.business)
            .bind(from)
            .bind(to)
            .bind(given("account"))
            .bind(given("unit"))
            .bind(given("document"))
            .bind(i64::try_from(limit).unwrap_or(i64::MAX).saturating_add(1))
            .bind(whole_entries)
            .fetch_all(&mut **tx)
            .await
            .map_err(database)?;
        if rows.len() > limit {
            return Err(ErrorBody::new(
                ErrorCode::Invalid,
                format!(
                    "more than {limit} lines: narrow the days or the accounts (the most a file holds is {limit})"
                ),
            ));
        }
        let rows: Vec<Value> = rows
            .iter()
            .map(|row| {
                json!({
                    "date": row.get::<String, _>(0),
                    "document": row.get::<Option<String>, _>(1),
                    "line": row.get::<i32, _>(2),
                    "account_code": row.get::<String, _>(3),
                    "account_name": row.get::<String, _>(4),
                    "description": row.get::<Option<String>, _>(5),
                    "amount_minor": row.get::<i64, _>(6),
                    "currency": row.get::<String, _>(7),
                    "unit": row.get::<String, _>(8),
                    "party": row.get::<Option<String>, _>(9),
                    "entry": row.get::<i64, _>(10),
                })
            })
            .collect();
        Ok(json!({"from": from, "to": to, "rows": rows}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RPT-023: one month of the accountant's file is found by its moments; a day that was not asked sets no bound.
    #[test]
    fn rpt_023_the_file_of_a_month_is_found_by_its_moments() {
        let (from, to) = (
            "e.effective_at >= ($2::date - 2)::timestamptz",
            "e.effective_at < ($3::date + 3)::timestamptz",
        );
        for asked in [(true, true), (true, false), (false, true), (false, false)] {
            let sql = lines_sql(asked.0, asked.1);
            assert_eq!((sql.contains(from), sql.contains(to)), asked, "{sql}");
        }
    }
}
