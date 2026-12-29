//! `taxreturn.get` (milestone M8, task 7a): a tax return over whole months, by the definition a country's pack brought. Here the papers are
//! read, each line put into its box or named as standing in none; `ledger_control::tax_returns` works the boxes out. A return is of the
//! whole business: who sees a part of it is refused, not shown a part.

use crate::{Gate, NOT_REVIEWED, Principal, database};
use ledger_api::{ErrorBody, ErrorCode};
use ledger_control::tax_returns::{Months, months, worked};
use serde_json::{Map, Value, json};
use sqlx::{Postgres, Transaction};

/// The most papers one answer lists behind a box, and how many when nobody says.
const MOST_PAPERS: i64 = 10_000;
const PAPERS: i64 = 1_000;

fn refused(rule: &str, why: String) -> ErrorBody {
    ErrorBody::new(ErrorCode::Refused, why).with_rule(rule, "core")
}

/// Every tax line of the months asked, and where it stands: `box`, or in none and why; nothing where it is no matter of this return (a line
/// without tax of a day outside the registration). $1 the business, $2 and $3 the months asked, $4 and $5 the return's own days, $6 its
/// definition. A line counts where its own day is in the return and the business was registered on its paper's day.
macro_rules! placed {
    () => {
        "with z as (select b.time_zone as tz from foundation.business b where b.id = $1::uuid), \
         ln as (select x.line ->> 'box' as box, x.line ->> 'side' as side, x.line ->> 'take' as take, \
                       array(select jsonb_array_elements_text(x.line -> 'codes')) as codes \
                  from jsonb_array_elements($6::jsonb -> 'lines') x(line) where jsonb_typeof(x.line -> 'codes') = 'array'), \
         r as materialized ( \
           select t.document, t.day, t.document_day, t.undone, t.tax_code, t.tax_side, t.registered, t.currency, t.value_minor, t.tax_minor, \
                  t.doc_type, t.invoice, t.invoiced_on, \
                  t.day between $4::date and $5::date as inside, \
                  exists (select 1 from ln where ln.side = t.tax_side and t.tax_code = any (ln.codes)) as boxed, \
                  coalesce($6::jsonb -> 'left_out', '[]') ? t.tax_code as on_purpose \
             from reporting.tax_line t cross join z \
            where t.at >= ($2::date)::timestamp at time zone z.tz and t.at < ($3::date + 1)::timestamp at time zone z.tz), \
         w as (select r.*, \
                 case when r.currency is distinct from $6::jsonb ->> 'currency' then \
                        case when r.inside or r.tax_minor <> 0 then 'other-currency' end \
                      when r.tax_minor <> 0 and (not r.inside or r.registered <> 'yes') then \
                        case when r.tax_side = 'purchase' then 'bought-' else '' end || \
                        case when least(r.day, r.document_day) < $4::date then 'before-registration' else 'after-registration' end \
                      when not r.inside then null \
                      when r.registered = 'yes' and r.boxed then 'box' \
                      when r.on_purpose then 'left-out' \
                      else 'in-no-box' end as what \
                 from r) "
    };
}

impl Gate {
    pub(crate) async fn tax_return(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        let text = |name: &str| inputs.get(name).and_then(Value::as_str);
        let asked = months(text("period").unwrap_or_default())
            .map_err(|why| ErrorBody::new(ErrorCode::Invalid, format!("period: {why}")))?;
        let mut tx = self.session(principal).await?;
        let whole: bool = sqlx::query_scalar(
            "select not exists (select 1 from foundation.org_unit u where u.business_id = $1::uuid and not foundation.sees_unit(u.id))",
        )
        .bind(&self.business)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        if !whole {
            return Err(refused(
                "taxreturn.whole-business",
                "a tax return is of the whole business, and you see a part of it: ask the owner or the accountant".into(),
            ));
        }
        let definition = self.return_defined(&mut tx, text("code")).await?;
        let (from, to, today) = self.registered_days(&mut tx, &asked).await?;
        let days = [&asked.from, &asked.to, &from, &to];
        if let Some(name) = text("box") {
            let answer = self
                .papers_behind(&mut tx, &definition, name, days, inputs)
                .await?;
            // with what it wrote down of a person's name it told
            tx.commit().await.map_err(database)?;
            return Ok(answer);
        }
        let mut facts = self.return_facts(&mut tx, &definition, days).await?;
        tx.commit().await.map_err(database)?;
        for (name, value) in [
            ("asked_from", &asked.from),
            ("asked_to", &asked.to),
            ("from", &from),
            ("to", &to),
            ("today", &today),
        ] {
            facts[name] = json!(value);
        }
        Ok(worked(&definition, &facts))
    }

    /// The return asked by its code, or the only one there is.
    async fn return_defined(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        code: Option<&str>,
    ) -> Result<Value, ErrorBody> {
        let mut found: Vec<(String, Value)> = sqlx::query_as(
            "select r.code, r.definition from control.tax_return r where r.business_id = $1::uuid order by r.code",
        )
        .bind(&self.business)
        .fetch_all(&mut **tx)
        .await
        .map_err(database)?;
        let codes: Vec<String> = found.iter().map(|(code, _)| code.clone()).collect();
        if let Some(code) = code {
            found.retain(|(known, _)| known == code);
        }
        match (found.pop(), found.is_empty()) {
            (Some((_, definition)), true) => Ok(definition),
            (Some(_), false) => Err(ErrorBody::new(
                ErrorCode::Invalid,
                format!("code: which return: {}", codes.join(", ")),
            )),
            (None, _) if codes.is_empty() => Err(refused(
                "taxreturn.none",
                "no pack here brings a tax return: install your country's, or upgrade it".into(),
            )),
            (None, _) => Err(ErrorBody::new(
                ErrorCode::Invalid,
                format!(
                    "code: there is no such return; there is {}",
                    codes.join(", ")
                ),
            )),
        }
    }

    /// The days of the months asked on which the business was registered for tax, first and last, and today. None: nothing to file. With a
    /// gap between them they are two returns.
    async fn registered_days(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        asked: &Months,
    ) -> Result<(String, String, String), ErrorBody> {
        let (from, to, days, today, next): (
            Option<String>,
            Option<String>,
            i64,
            String,
            Option<String>,
        ) = sqlx::query_as(
            "select min(d.day) filter (where d.reg)::text, max(d.day) filter (where d.reg)::text, count(*) filter (where d.reg), \
                    (select (now() at time zone b.time_zone)::date::text from foundation.business b where b.id = $1::uuid), \
                    (select min(v.valid_from)::text from control.setting_value v \
                      where v.business_id = $1::uuid and v.code = 'tax.registered' and v.valid_from > $3::date \
                        and control.setting_on('tax.registered', v.valid_from) ->> 'value' = 'true') \
               from (select s::date as day, coalesce(control.setting_on('tax.registered', s::date) ->> 'value' = 'true', false) as reg \
                       from generate_series($2::date::timestamp, $3::date::timestamp, interval '1 day') s) d",
        )
        .bind(&self.business)
        .bind(&asked.from)
        .bind(&asked.to)
        .fetch_one(&mut **tx)
        .await
        .map_err(database)?;
        let (Some(from), Some(to)) = (from, to) else {
            let next = next.map_or(String::new(), |day| format!(" (it is from {day})"));
            return Err(refused(
                "taxreturn.not-registered",
                format!(
                    "the business wasn't registered for tax on any day from {} to {}{next}, as the setting tax.registered says: there is no \
                     return to file",
                    asked.from, asked.to
                ),
            ));
        };
        let whole: bool = sqlx::query_scalar("select $2::date - $1::date + 1 = $3")
            .bind(&from)
            .bind(&to)
            .bind(days)
            .fetch_one(&mut **tx)
            .await
            .map_err(database)?;
        if !whole {
            return Err(refused(
                "taxreturn.two-registrations",
                format!(
                    "the registration ended and began again between {from} and {to}: these are two returns. Ask for the months of each"
                ),
            ));
        }
        Ok((from, to, today))
    }

    /// What the papers and the books of the days say, for `worked`: each box's sum, and what stands in none.
    async fn return_facts(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        definition: &Value,
        [asked_from, asked_to, from, to]: [&String; 4],
    ) -> Result<Value, ErrorBody> {
        sqlx::query_scalar(concat!(
            placed!(),
            // the accounts a box is read from, and the tax accounts, as the settings named them on any of these days
            ", ds as (select s::date as day from generate_series($4::date::timestamp, $5::date::timestamp, interval '1 day') s), \
             ac as (select distinct x.line ->> 'box' as box, upper(control.setting_on(s.code, ds.day) ->> 'value') as account \
                      from jsonb_array_elements($6::jsonb -> 'lines') x(line) \
                     cross join lateral jsonb_array_elements_text(x.line -> 'accounts_of') s(code) cross join ds \
                     where jsonb_typeof(x.line -> 'accounts_of') = 'array'), \
             ta as (select distinct on (y.account) y.account, y.side \
                      from (select upper(control.setting_on(s.code, ds.day) ->> 'value') as account, s.side \
                              from (values ('tax.output_account', 'output'), ('tax.input_account', 'input')) s(code, side) cross join ds) y \
                     where y.account is not null order by y.account, y.side desc), \
             en as materialized ( \
               select e.id, f.document_id, case when e.reverses_entry_id is null then 1 else -1 end as sign \
                 from kernel.entry e cross join z \
                 join kernel.entry f on f.business_id = e.business_id and f.id = coalesce(e.reverses_entry_id, e.id) \
                where e.business_id = $1::uuid and e.phase = 'posted' and e.kind = 'money' \
                  and e.effective_at >= ($4::date)::timestamp at time zone z.tz \
                  and e.effective_at < ($5::date + 1)::timestamp at time zone z.tz), \
             mv as (select en.id, en.document_id, upper(a.code) as account, sum(l.amount_minor) as minor \
                      from en join kernel.entry_line l on l.business_id = $1::uuid and l.entry_id = en.id \
                      join kernel.account a on a.business_id = l.business_id and a.id = l.account_id \
                     where l.currency = $6::jsonb ->> 'currency' \
                       and upper(a.code) in (select account from ac union all select account from ta) \
                     group by 1, 2, 3), ",
            // moved by hand: the paper has no line with a code, or there is no paper
            "hand as (select ta.side, mv.minor, coalesce(mv.document_id, mv.id) as paper, d.number \
                        from mv join ta on ta.account = mv.account \
                        left join kernel.document d on d.business_id = $1::uuid and d.id = mv.document_id \
                       where not exists (select 1 from kernel.document_line l where l.business_id = $1::uuid \
                                            and l.document_id = mv.document_id and l.tax_code is not null)), ",
            // papers that should name a code and don't: a line without one, or no line at all where the pack says that such a paper has none
            "bare as (select d.doc_type, d.number, sum(en.sign) as stands, \
                             sum(en.sign * case when q.lines = 0 then q.moved \
                                                else q.bare * case when d.doc_type = 'refund' then -1 else 1 end end) as minor \
                        from en join kernel.document d on d.business_id = $1::uuid and d.id = en.document_id \
                        join jsonb_array_elements(coalesce($6::jsonb -> 'uncoded', '[]')) k on k ->> 'doc_type' = d.doc_type \
                       cross join lateral ( \
                         select count(l.line_no) as lines, count(l.line_no) filter (where l.tax_code is null) as without, \
                                coalesce(sum(l.total_minor) filter (where l.tax_code is null), 0) as bare, \
                                (select coalesce(sum(m.amount_minor * en.sign), 0) from kernel.entry_line m \
                                  where m.business_id = $1::uuid and m.entry_id = en.id and m.amount_minor * en.sign > 0 \
                                    and m.currency = $6::jsonb ->> 'currency') as moved \
                           from kernel.document_line l where l.business_id = $1::uuid and l.document_id = d.id) q \
                       where q.without > 0 or (q.lines = 0 and coalesce((k ->> 'without_lines')::boolean, false)) \
                       group by d.doc_type, d.number having sum(en.sign) <> 0), ",
            // in a box that is read from accounts and in no other: a day's takings by hand, whose tax nobody named. Not what is named above
            "untaxed as (select ac.box, coalesce(mv.document_id, mv.id) as paper, d.number, -sum(mv.minor) as minor \
                           from mv join ac on ac.account = mv.account \
                           left join kernel.document d on d.business_id = $1::uuid and d.id = mv.document_id \
                          where not exists (select 1 from kernel.document_line c where c.business_id = $1::uuid \
                                               and c.document_id = mv.document_id and c.tax_code is not null) \
                            and not exists (select 1 from bare b where b.number = d.number) \
                          group by 1, 2, 3 having sum(mv.minor) <> 0), ",
            // goods received whose tax is claimed on the day they came, as nobody has said the day of the tax invoice
            "uninvoiced as (select w.document, sum(w.value_minor) as value, sum(w.tax_minor) as tax from w \
                             where w.what = 'box' and w.doc_type = 'stock_receipt' and w.invoiced_on is null \
                             group by w.document having min(w.undone) = 'no' and sum(w.value_minor) <> 0), ",
            // goods received whose tax counted on a day outside this return until their tax invoice was said, or said anew, and that day's
            // month was over by then: a return filed may have it. Each with the last such day. The receipt's own day is the first it had
            "moved as (select c.document, c.value, c.tax, had.day \
                         from (select w.document, sum(w.value_minor) as value, sum(w.tax_minor) as tax from w \
                                where w.what = 'box' and w.doc_type = 'stock_receipt' and w.invoiced_on is not null \
                                group by w.document having min(w.undone) = 'no' and sum(w.value_minor) <> 0) c \
                         join kernel.document d on d.business_id = $1::uuid and d.number = c.document and d.doc_type = 'stock_receipt' \
                        cross join z \
                        cross join lateral ( \
                          select s.day from ( \
                            select x.day, x.said, lead(x.said) over (order by x.nth) as until from ( \
                              select 0 as nth, (d.effective_at at time zone z.tz)::date as day, e.recorded_at as said from kernel.event e \
                               where e.business_id = d.business_id and e.id = d.created_event_id \
                              union all \
                              select i.nth, i.day, e.recorded_at from kernel.purchase_invoice i \
                                join kernel.event e on e.business_id = i.business_id and e.id = i.event_id \
                               where i.business_id = d.business_id and i.document_id = d.id) x) s \
                           where s.said < s.until and s.day not between $4::date and $5::date \
                             and s.until >= (date_trunc('month', s.day::timestamp) + interval '1 month') at time zone z.tz \
                             and control.setting_on('tax.registered', s.day) ->> 'value' = 'true' \
                           order by s.until desc limit 1) had) ",
            "select jsonb_build_object( \
               'boxes', coalesce((select jsonb_agg(o) from ( \
                   select ln.box, sum(case ln.take when 'tax' then w.tax_minor else w.value_minor end)::bigint as exact_minor, \
                          count(distinct w.document) as papers \
                     from w join ln on ln.side = w.tax_side and w.tax_code = any (ln.codes) where w.what = 'box' group by ln.box \
                   union all \
                   select ac.box, coalesce(-sum(mv.minor), 0)::bigint, null \
                     from ac left join mv on mv.account = ac.account group by ac.box) o), '[]'), \
               'apart', coalesce((select jsonb_agg(jsonb_strip_nulls(to_jsonb(o) - 'place') order by o.place, o.doc_type, o.codes) from ( \
                   select case w.what when 'before-registration' then 1 when 'after-registration' then 2 when 'in-no-box' then 3 \
                                      when 'other-currency' then 4 when 'bought-before-registration' then 5 \
                                      when 'bought-after-registration' then 6 else 9 end as place, w.what, \
                          case when w.what = 'other-currency' then w.currency end as currency, null::text as doc_type, \
                          to_jsonb(array_agg(distinct w.tax_code)) as codes, count(distinct w.document) as papers, \
                          sum(w.value_minor)::bigint as value_minor, sum(w.tax_minor)::bigint as tax_minor, \
                          null::bigint as output_minor, null::bigint as input_minor, \
                          to_jsonb((array_agg(distinct w.document))[1:10]) as documents, null::text as box \
                     from w where w.what <> 'box' \
                    group by w.what, 3, case when w.what in ('left-out', 'in-no-box') then w.tax_code end \
                   having sum(w.value_minor) <> 0 or sum(w.tax_minor) <> 0 \
                   union all \
                   select 7, 'journals-on-tax-accounts', null, null, null, count(distinct h.paper), null, null, \
                          coalesce(-sum(h.minor) filter (where h.side = 'output'), 0)::bigint, \
                          coalesce(sum(h.minor) filter (where h.side = 'input'), 0)::bigint, \
                          to_jsonb((array_agg(distinct h.number) filter (where h.number is not null))[1:10]), null \
                     from hand h \
                   having coalesce(sum(h.minor) filter (where h.side = 'output'), 0) <> 0 \
                       or coalesce(sum(h.minor) filter (where h.side = 'input'), 0) <> 0 \
                   union all \
                   select 8, 'without-code', null, b.doc_type, null, count(*), sum(b.minor)::bigint, null, null, null, \
                          to_jsonb((array_agg(b.number order by b.number))[1:10]), null \
                     from bare b group by b.doc_type \
                   union all \
                   select 8, 'without-tax', null, null, null, count(*), sum(u.minor)::bigint, null, null, null, \
                          to_jsonb((array_agg(u.number order by u.number) filter (where u.number is not null))[1:10]), u.box \
                     from untaxed u group by u.box having sum(u.minor) <> 0 \
                   union all \
                   select 10, 'no-invoice', null, null, null, count(*), sum(n.value)::bigint, sum(n.tax)::bigint, null, null, \
                          to_jsonb((array_agg(n.document order by n.document))[1:10]), null \
                     from uninvoiced n having count(*) > 0) o), '[]') \
                 || coalesce((select jsonb_build_array(jsonb_build_object('what', 'moved', 'papers', count(*), \
                          'value_minor', sum(m.value)::bigint, 'tax_minor', sum(m.tax)::bigint, \
                          'documents', to_jsonb((array_agg(m.document order by m.document))[1:10]), \
                          'days', to_jsonb((array_agg(m.day order by m.document))[1:10]))) \
                     from moved m having count(*) > 0), '[]'), \
               'review', (select case when p.review is not null \
                                      then format('Reviewed by %s on %s: %s.', p.review ->> 'by', p.review ->> 'on', p.review ->> 'scope') \
                                      else $7 end \
                            from control.pack_object o join control.pack p on p.business_id = o.business_id and p.code = o.pack_code \
                           where o.business_id = $1::uuid and o.object_kind = 'tax_return' and o.object_code = $6::jsonb ->> 'code' \
                             and o.retired_event_id is null limit 1))",
        ))
        .bind(&self.business)
        .bind(asked_from)
        .bind(asked_to)
        .bind(from)
        .bind(to)
        .bind(definition)
        .bind(NOT_REVIEWED)
        .fetch_one(&mut **tx)
        .await
        .map_err(database)
    }

    /// The papers behind one box, each with its day: they add up to it.
    async fn papers_behind(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        definition: &Value,
        name: &str,
        [asked_from, asked_to, from, to]: [&String; 4],
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        let invalid = |why: String| ErrorBody::new(ErrorCode::Invalid, format!("box: {why}"));
        let lines = definition["lines"].as_array().cloned().unwrap_or_default();
        let line = lines
            .iter()
            .find(|line| line["box"] == name)
            .ok_or_else(|| invalid(format!("there is no box {name} in this return")))?;
        if !line["codes"].is_array() {
            return Err(invalid(if line["not_covered"].is_string() {
                format!("{name} isn't covered: no paper here stands behind it")
            } else if line["accounts_of"].is_array() {
                format!("{name} is read from accounts, not from papers: ask for a report of them")
            } else {
                format!("{name} is worked out from other boxes: ask for one of those")
            }));
        }
        let limit = inputs
            .get("limit")
            .and_then(Value::as_i64)
            .unwrap_or(PAPERS);
        if !(1..=MOST_PAPERS).contains(&limit) {
            return Err(ErrorBody::new(
                ErrorCode::Invalid,
                format!("limit: 1 to {MOST_PAPERS}"),
            ));
        }
        let (papers, count, personal): (Value, i64, bool) = sqlx::query_as(concat!(
            placed!(),
            ", p as (select w.day, w.document, w.undone, sum(w.value_minor)::bigint as value_minor, sum(w.tax_minor)::bigint as tax_minor, \
                           w.invoice, w.invoiced_on \
                       from w join ln on ln.box = $7 and ln.side = w.tax_side and w.tax_code = any (ln.codes) \
                      where w.what = 'box' group by w.day, w.document, w.undone, w.invoice, w.invoiced_on), \
             ",
            // of what was bought, from whom: what its reader compares first with the supplier's invoice
            "o as materialized (select f.*, s.code as supplier, s.name as supplier_name, s.personal \
                    from (select * from p order by p.day, p.document, p.undone limit $8) f \
                    left join kernel.document d on d.business_id = $1::uuid and d.number = f.document and d.doc_type = 'stock_receipt' \
                    left join lateral (select * from kernel.bought_from(d.id)) s on true) \
             select coalesce((select jsonb_agg(jsonb_strip_nulls(to_jsonb(o) - 'personal') order by o.day, o.document, o.undone) from o), '[]'), \
                    (select count(*) from p), coalesce((select bool_or(o.personal) from o), false)",
        ))
        .bind(&self.business)
        .bind(asked_from)
        .bind(asked_to)
        .bind(from)
        .bind(to)
        .bind(definition)
        .bind(name)
        .bind(limit)
        .fetch_one(&mut **tx)
        .await
        .map_err(database)?;
        // a read that returns a personal value is logged (ACC-021)
        if personal {
            sqlx::query("select control.log_read($1, 'personal')")
                .bind(format!("the suppliers behind box {name} of a tax return"))
                .execute(&mut **tx)
                .await
                .map_err(database)?;
        }
        let mut answer = json!({"box": name, "words": line["words"], "currency": definition["currency"], "from": from, "to": to,
                                "papers": papers});
        if count > limit {
            answer["warnings"] = json!([format!(
                "{} more papers stand behind this box: ask for fewer months, or with --limit up to {MOST_PAPERS}",
                count - limit
            )]);
        }
        Ok(answer)
    }
}
