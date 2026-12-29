//! A report as one page (M7, task 8d; design m7-shared-services.md, "Task 8d: what reading the code settled"): the
//! answer of `report.query` or `report.run`, drawn on one A4 page with the fonts of the fonts folder, or refused
//! (naming `--format csv`) when it would not fit on one: more rows than the page holds, columns wider than it even set
//! smaller, or only part of the rows.

use super::layout::{Fit, Template, cell, fit, id_of, shown, text, wrap};
use super::pdf::{Fonts, Line, PAGE_HEIGHT, PAGE_WIDTH, write};
use super::{is_share, label_of, measure_kinds, money_in, name_in, said};
use ledger_api::{ErrorBody, ErrorCode};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The smallest size a cell is set at to fit its column: narrower than that, the answer is too wide for a page.
const FLOOR: f32 = 6.0;
/// The space between two columns, in points, before the columns are set smaller.
const GAP: f32 = 8.0;

/// A refusal of a report too big for a page: it can be had as a file.
fn too_big(why: &str) -> ErrorBody {
    ErrorBody::new(
        ErrorCode::Invalid,
        format!("{why}: ask for it with --format csv"),
    )
}

/// Days since 1970-01-01 of a day of the proleptic Gregorian calendar (H. Hinnant's `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The day of the proleptic Gregorian calendar `days` after 1970-01-01 (H. Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// `as_of` (an answer's moment, `2026-12-12T13:57:09Z`) on the business's clock (`status.get`'s `utc_offset`,
/// `+08:00`), to the minute: `2026-12-12 21:57 (+08:00)`; `None` when either is not as written here.
pub fn local(as_of: &str, offset: &str) -> Option<String> {
    let digits = |from: usize, to: usize, text: &str| -> Option<i64> {
        let part = text.get(from..to)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };
    let at = as_of.as_bytes();
    if at.len() < 17
        || at[4] != b'-'
        || at[7] != b'-'
        || at[10] != b'T'
        || at[13] != b':'
        || !as_of.ends_with('Z')
    {
        return None;
    }
    let (year, month, day) = (
        digits(0, 4, as_of)?,
        digits(5, 7, as_of)?,
        digits(8, 10, as_of)?,
    );
    let (hour, minute) = (digits(11, 13, as_of)?, digits(14, 16, as_of)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return None;
    }
    let sign = match offset.as_bytes() {
        [b'+', _, _, b':', _, _] => 1,
        [b'-', _, _, b':', _, _] => -1,
        _ => return None,
    };
    let shift = sign * (digits(1, 3, offset)? * 60 + digits(4, 6, offset)?);
    let minutes = days_from_civil(year, month, day) * 1440 + hour * 60 + minute + shift;
    let (year, month, day) = civil_from_days(minutes.div_euclid(1440));
    let within = minutes.rem_euclid(1440);
    Some(format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} ({offset})",
        within / 60,
        within % 60
    ))
}

/// What the page is called: a saved report's name, else its code; a question's subject.
fn name_of(answer: &Value) -> String {
    let report = &answer["report"];
    report["name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .or(report["code"].as_str())
        .or(answer["subject"].as_str())
        .unwrap_or("Report")
        .to_string()
}

/// How much smaller the code stands beside a name, and the space between them.
const SMALL: f32 = 0.8;
const BESIDE: f32 = 4.0;

/// The widest a name stands on a page, in points: its code beside it is never cut.
const NAME_MOST: f32 = 190.0;

/// A name of a list as a page can take it (M8): somebody typed it, or a platform's file had it, and it never refuses the page. A line
/// break or a tab is a blank; what is wider than its share is cut; one with a letter no font has is left out, and its code stands alone.
fn page_name(fonts: &Fonts, name: &str, size: f32) -> Option<String> {
    let blanks: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let name = blanks.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || fonts.width(&name, size).ok()? <= NAME_MOST {
        return Some(name).filter(|name| !name.is_empty());
    }
    let mut cut = name;
    while cut.pop().is_some() {
        let shown = format!("{}...", cut.trim_end());
        if fonts.width(&shown, size).ok()? <= NAME_MOST {
            return Some(shown);
        }
    }
    None
}

/// A cell as a person reads it, and the code beside a name: money in its row's currency's decimals, a share as percent, a
/// quantity without empty decimals; "(no size)" where a line has none, and "-" where a measure wasn't worked out.
fn shown_cell(
    (fonts, size): (&Fonts, f32),
    answer: &Value,
    code: &str,
    kinds: &BTreeMap<&str, &str>,
    row: &Value,
) -> Result<(String, String), ErrorBody> {
    let value = &row[code];
    let alone = |text: String| Ok((text, String::new()));
    if !kinds.contains_key(code) {
        // a line of pieces has no currency, and that says itself
        if value.is_null() && code == "currency" {
            return alone(String::new());
        }
        if value.is_null() {
            let label = label_of(answer, code);
            // "Customer (code)" is no customer; of a person's own "Colour (EU)" the bracket goes too
            let what = label.split(" (").next().unwrap_or(&label).to_lowercase();
            return alone(format!("(no {what})"));
        }
        return match name_in(answer, code, value).and_then(|name| page_name(fonts, &name, size)) {
            Some(name) => Ok((name, text(value))),
            None => alone(text(value)),
        };
    }
    if kinds.get(code) == Some(&"money")
        && let Some((minor, currency)) = money_in(code, row)?
    {
        return alone(shown(minor, &currency));
    }
    if value.is_null() {
        return alone("-".to_string());
    }
    alone(if is_share(answer, code) {
        said::percent(&text(value))
    } else {
        said::apart(&said::plain(&text(value)))
    })
}

/// Where each text of the page goes: `status` is `status.get`'s answer (the business's name and clock), `answer` is
/// `report.query`'s or `report.run`'s.
pub fn layout(
    template: &Template,
    fonts: &Fonts,
    status: &Value,
    answer: &Value,
) -> Result<Vec<Line>, ErrorBody> {
    if answer["more"] == true {
        return Err(too_big(
            "only part of the report's rows came back, and a page never shows part of them",
        ));
    }
    let (m, size, leading) = (template.margin, template.size, template.leading);
    let right = PAGE_WIDTH - m;
    let name = name_of(answer);
    let as_of = text(&answer["as_of"]);
    let offset = status["business"]["utc_offset"]
        .as_str()
        .unwrap_or_default();
    let when = local(&as_of, offset).unwrap_or(as_of);

    // the cells, as they will read
    let kinds = measure_kinds(answer);
    let columns: Vec<&str> = answer["columns"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut rows: Vec<Vec<(String, String)>> = Vec::new();
    for row in answer["rows"].as_array().into_iter().flatten() {
        let cells: Result<Vec<(String, String)>, ErrorBody> = columns
            .iter()
            .map(|code| shown_cell((fonts, size), answer, code, &kinds, row))
            .collect();
        rows.push(cells?);
    }
    // under them what they come to; a share, or a highest, has no sum
    let of_the_report = rows.len();
    for sum in answer["sums"].as_array().into_iter().flatten() {
        let mut row = sum["values"].clone();
        row["currency"] = sum["currency"].clone();
        let mut cells = Vec::with_capacity(columns.len());
        for (i, code) in columns.iter().enumerate() {
            let words = match (*code, i) {
                ("currency", 0) => format!("Together {}", text(&sum["currency"])),
                ("currency", _) => text(&sum["currency"]),
                (_, 0) => "Together".to_string(),
                _ if sum["values"][code].is_null() => String::new(),
                _ => shown_cell((fonts, size), answer, code, &kinds, &row)?.0,
            };
            cells.push((words, String::new()));
        }
        rows.push(cells);
    }

    // the columns: groupings left, measures flush right; each as wide as its widest text, all set smaller together
    // when they are wider than the page, and refused below the floor
    let fits: Vec<Fit> = columns
        .iter()
        .map(|code| {
            if kinds.contains_key(code) {
                Fit::Right
            } else {
                Fit::Smaller
            }
        })
        .collect();
    let heads: Vec<String> = columns.iter().map(|code| label_of(answer, code)).collect();
    let mut natural = Vec::with_capacity(columns.len());
    for (i, head) in heads.iter().enumerate() {
        let mut widest = fonts.width(head, size)?;
        for row in &rows {
            let (words, code) = &row[i];
            let beside = if code.is_empty() {
                0.0
            } else {
                BESIDE + fonts.width(code, size * SMALL)?
            };
            widest = widest.max(fonts.width(words, size)? + beside);
        }
        natural.push(widest);
    }
    let gaps = GAP * columns.len().saturating_sub(1) as f32;
    let total = natural.iter().sum::<f32>() + gaps;
    let scale = if total > right - m {
        (right - m) / total
    } else {
        1.0
    };
    if size * scale < FLOOR {
        return Err(too_big(&format!(
            "the report's {} columns are wider than a page",
            columns.len()
        )));
    }
    let mut xs = Vec::with_capacity(columns.len());
    let mut x = m;
    for width in &natural {
        xs.push(x);
        x += (width + GAP) * scale;
    }

    // the head of the page
    let line = |x: f32, y: f32, size: f32, text: String| Line { x, y, size, text };
    let mut lines = Vec::new();
    let mut y = PAGE_HEIGHT - m - template.title_size;
    let business = text(&status["business"]["name"]);
    lines.push(line(
        m,
        y,
        template.title_size,
        fit(fonts, &business, template.title_size, right - m)?,
    ));
    y -= leading * 1.6;
    lines.push(line(m, y, 12.0, fit(fonts, &name, 12.0, right - m)?));
    y -= leading * 1.4;
    // the business's own day the answer was made on, `2026-12-25` of `2026-12-25 12:33 (+08:00)`
    let today = when.get(..10).unwrap_or_default();
    lines.push(line(m, y, size, said::period(&answer["period"], today)));
    let filters: Vec<String> = answer["filters"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            let code = text(&f["grouping"]);
            let values: Vec<String> = f["values"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|value| {
                    name_in(answer, &code, value)
                        .and_then(|name| page_name(fonts, &name, size))
                        .unwrap_or_else(|| text(value))
                })
                .collect();
            let values = if f["operator"] == "between" {
                values.join(" to ")
            } else {
                values.join(", ")
            };
            // a place or a thing says itself; of anything else it says what it is
            if answer["names"][&code].is_object() {
                values
            } else {
                let label = label_of(answer, &code);
                let what = label.split(" (").next().unwrap_or(&label);
                format!("{} {values}", what.to_lowercase())
            }
        })
        .collect();
    if !filters.is_empty() {
        for part in wrap(
            fonts,
            &format!("Only: {}", filters.join("; ")),
            size,
            right - m,
        )? {
            y -= leading;
            lines.push(line(m, y, size, part));
        }
    }
    // a figure that may be wrong must not look like any other: said above the figures, not under them
    if let Some(words) = answer["doubt"].as_str() {
        for part in wrap(fonts, words, size, right - m)? {
            y -= leading;
            lines.push(line(m, y, size, part));
        }
    }
    if let Some(words) = answer["window_words"].as_str() {
        y -= leading;
        lines.push(line(m, y, size, format!("Counted over: {words}")));
    }
    if let Some(day) = answer["fields_as_of"].as_str().filter(|day| *day != today) {
        y -= leading;
        lines.push(line(
            m,
            y,
            size,
            format!("What each thing is, as it was on {}", said::day(day)),
        ));
    }
    let made = match when.get(11..16) {
        Some(clock) => format!("Made on {}, {clock}", said::day(today)),
        None => format!("Made on {when}"),
    };
    y -= leading;
    lines.push(line(m, y, size, made.clone()));
    y -= leading * 1.6;

    // the table and the notes fit above the footer, or the report is refused
    let notes: Vec<String> = answer["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|note| {
            let count = note["rows"].as_u64().unwrap_or(0);
            let rows = if count == 1 { "row" } else { "rows" };
            format!(
                "Note: {} was not worked out for {count} {rows}: {}",
                label_of(answer, &text(&note["measure"])),
                text(&note["why"])
            )
        })
        .collect();
    let notes_room = if notes.is_empty() {
        0.0
    } else {
        leading * (0.6 + notes.len() as f32)
    };
    let bottom = m + leading;
    let sums_room = if rows.len() > of_the_report {
        leading * 0.4
    } else {
        0.0
    };
    if y - leading * rows.len() as f32 - sums_room - notes_room < bottom {
        return Err(too_big(&format!(
            "the report's {} rows are more than a page holds",
            of_the_report
        )));
    }
    let head: Vec<(String, String)> = heads
        .iter()
        .map(|head| (head.clone(), String::new()))
        .collect();
    for (at, row) in std::iter::once(&head).chain(rows.iter()).enumerate() {
        if at == of_the_report + 1 {
            y -= sums_room;
        }
        for (i, (cell_text, code)) in row.iter().enumerate() {
            if cell_text.is_empty() {
                continue;
            }
            let width = natural[i] * scale;
            if code.is_empty() {
                lines.push(cell(
                    fonts, xs[i], width, fits[i], y, size, width, cell_text,
                )?);
                continue;
            }
            // a name and its code shrink with their column, or the one would run into the other
            let beside = xs[i] + (fonts.width(cell_text, size)? + BESIDE) * scale;
            lines.push(line(xs[i], y, size * scale, cell_text.clone()));
            lines.push(line(beside, y, size * SMALL * scale, code.clone()));
        }
        y -= leading;
    }
    if !notes.is_empty() {
        y -= leading * 0.6;
        for note in &notes {
            lines.push(line(m, y, size, fit(fonts, note, size, right - m)?));
            y -= leading;
        }
    }
    lines.push(line(
        m,
        m / 2.0,
        8.0,
        format!("{name} · {}", made.replacen("Made", "made", 1)),
    ));
    Ok(lines)
}

/// The report's page as PDF. Its ID is the digest of the business and the whole answer: the same answer gives the
/// same bytes, a later one (another `as_of`) other bytes.
pub fn page(fonts: &Fonts, status: &Value, answer: &Value) -> Result<Vec<u8>, ErrorBody> {
    let lines = layout(&Template::default(), fonts, status, answer)?;
    let id = id_of(&json!([text(&status["business"]["name"]), answer]));
    write(fonts, &format!("Report {}", name_of(answer)), &id, &[lines])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exports::read_back::{rows, text_of};
    use ledger_api::ErrorCode;
    use serde_json::json;

    fn font(file: &str) -> (String, Vec<u8>) {
        let path = format!("{}/tests/fixtures/fonts/{file}", env!("CARGO_MANIFEST_DIR"));
        (file.to_string(), std::fs::read(path).unwrap())
    }

    fn both() -> Fonts {
        Fonts::new(vec![
            font("LedgerTestSans-Regular.ttf"),
            font("LedgerTestCJK-Regular.otf"),
        ])
        .unwrap()
    }

    fn status() -> Value {
        json!({"business": {"name": "Bugis Shoes", "time_zone": "Asia/Singapore", "today": "2026-12-12",
                            "utc_offset": "+08:00"}})
    }

    /// An answer as `report.query` gives it: groupings, then the currency a money measure brings, then the measures.
    fn answer(columns: &[&str], measures: Value, rows: Vec<Value>) -> Value {
        json!({"subject": "journal_line", "as_of": "2026-12-12T13:57:09Z",
               "period": {"from": "2026-12-01", "to": "2026-12-31"}, "filters": [], "columns": columns,
               "row_count": rows.len(), "rows": rows, "more": false, "measures": measures, "notes": [],
               "fields_as_of": null})
    }

    fn base(code: &str, value: &str) -> Value {
        json!({"code": code, "version": 1, "definition": "a sum", "value": value})
    }

    fn by_party() -> Value {
        answer(
            &["party", "currency", "amount_total", "line_count"],
            json!([base("amount_total", "money"), base("line_count", "number")]),
            vec![
                json!({"party": "CHAN", "currency": "SGD", "amount_total": 12000, "line_count": 2}),
                json!({"party": "LIM", "currency": "SGD", "amount_total": 123456789, "line_count": 1234}),
                json!({"party": null, "currency": "SGD", "amount_total": -350, "line_count": 1}),
            ],
        )
    }

    fn refused(result: Result<Vec<u8>, ErrorBody>) -> ErrorBody {
        match result {
            Ok(_) => panic!("drawn, not refused"),
            Err(problem) => problem,
        }
    }

    #[test]
    fn exd_008_the_page_reads_back_as_the_answer_says() {
        let bytes = page(&both(), &status(), &by_party()).unwrap();
        let pages = rows(&bytes);
        assert_eq!(pages.len(), 1, "one page: {pages:?}");
        assert_eq!(
            pages[0],
            vec![
                "Bugis Shoes",
                "journal_line",
                "December 2026, not over yet",
                "Made on 12 December 2026, 21:57",
                "party currency amount total line count",
                "CHAN SGD 120.00 2",
                "LIM SGD 1,234,567.89 1,234",
                "(no party) SGD -3.50 1",
                "journal_line · made on 12 December 2026, 21:57",
            ]
        );
    }

    #[test]
    fn money_is_shown_in_its_row_s_currency() {
        let mixed = answer(
            &["currency", "amount_total"],
            json!([base("amount_total", "money")]),
            vec![
                json!({"currency": "JPY", "amount_total": 1500}),
                json!({"currency": "BHD", "amount_total": -1500}),
                json!({"currency": "SGD", "amount_total": 1500}),
            ],
        );
        let text = text_of(&page(&both(), &status(), &mixed).unwrap());
        for row in ["JPY 1,500", "BHD -1.500", "SGD 15.00"] {
            assert!(text.iter().any(|r| r == row), "{row}: {text:?}");
        }
    }

    #[test]
    fn a_quantity_and_a_business_measure_are_shown_as_answered() {
        let worked = answer(
            &["account", "currency", "quantity_total", "avg_line"],
            json!([base("quantity_total", "quantity"),
                   {"code": "avg_line", "version": 1, "definition": "amount_total / line_count", "value": "number",
                    "places": 1}]),
            vec![
                json!({"account": "SHOES", "currency": null, "quantity_total": "12.5000", "avg_line": null}),
                json!({"account": "CASH", "currency": "SGD", "quantity_total": null, "avg_line": "5625.0"}),
            ],
        );
        let text = text_of(&page(&both(), &status(), &worked).unwrap());
        assert!(text.iter().any(|r| r == "SHOES 12.5 -"), "{text:?}");
        assert!(text.iter().any(|r| r == "CASH SGD - 5,625"), "{text:?}");
    }

    #[test]
    fn money_without_its_currency_is_refused_never_guessed() {
        let bare = answer(
            &["account", "amount_total"],
            json!([base("amount_total", "money")]),
            vec![json!({"account": "CASH", "amount_total": 12000})],
        );
        let problem = refused(page(&both(), &status(), &bare));
        assert_eq!(problem.code, ErrorCode::Error, "{problem:?}");
        assert!(problem.message.contains("currency"), "{problem:?}");
    }

    #[test]
    fn a_page_of_part_of_the_rows_is_refused() {
        let mut part = by_party();
        part["more"] = json!(true);
        let problem = refused(page(&both(), &status(), &part));
        assert_eq!(problem.code, ErrorCode::Invalid, "{problem:?}");
        assert!(problem.message.contains("--format csv"), "{problem:?}");
    }

    fn of_rows(n: usize) -> Value {
        let rows = (0..n)
            .map(|i| json!({"party": format!("P{i:03}"), "currency": "SGD", "amount_total": i * 100}))
            .collect();
        answer(
            &["party", "currency", "amount_total"],
            json!([base("amount_total", "money")]),
            rows,
        )
    }

    #[test]
    fn more_rows_than_a_page_holds_are_refused_and_a_full_page_is_drawn() {
        let problem = refused(page(&both(), &status(), &of_rows(80)));
        assert_eq!(problem.code, ErrorCode::Invalid, "{problem:?}");
        assert!(problem.message.contains("--format csv"), "{problem:?}");
        // 40 rows fit: each one read back, and the footer is the page's last line, below every row
        let pages = rows(&page(&both(), &status(), &of_rows(40)).unwrap());
        assert_eq!(pages.len(), 1);
        assert!(pages[0].iter().any(|r| r == "P039 SGD 39.00"), "{pages:?}");
        assert!(
            pages[0]
                .last()
                .unwrap()
                .starts_with("journal_line · made on"),
            "{pages:?}"
        );
    }

    #[test]
    fn columns_wider_than_the_page_are_refused_and_a_wide_answer_set_smaller() {
        let codes: Vec<String> = (0..40).map(|i| format!("measure_number_{i:02}")).collect();
        let wide = |n: usize| {
            let columns: Vec<&str> = codes[..n].iter().map(String::as_str).collect();
            let measures: Vec<Value> = codes[..n].iter().map(|c| base(c, "number")).collect();
            let mut row = serde_json::Map::new();
            for code in &codes[..n] {
                row.insert(code.clone(), json!(123456));
            }
            answer(&columns, json!(measures), vec![Value::Object(row)])
        };
        let problem = refused(page(&both(), &status(), &wide(40)));
        assert_eq!(problem.code, ErrorCode::Invalid, "{problem:?}");
        assert!(problem.message.contains("--format csv"), "{problem:?}");
        // six columns are wider than the page at the body's size: the heads, their widest texts, set smaller, not
        // below the floor; every value there
        let lines = layout(&Template::default(), &both(), &status(), &wide(6)).unwrap();
        let sizes: Vec<f32> = lines
            .iter()
            .filter(|l| l.text.starts_with("measure number "))
            .map(|l| l.size)
            .collect();
        assert_eq!(sizes.len(), 6, "{lines:?}");
        assert!(
            sizes.iter().all(|s| *s < 9.5 && *s >= 6.0),
            "set smaller, not below 6 pt: {sizes:?}"
        );
        let text = text_of(&page(&both(), &status(), &wide(6)).unwrap());
        assert!(
            text.iter()
                .any(|r| r.split(' ').filter(|w| *w == "123,456").count() == 6),
            "{text:?}"
        );
    }

    #[test]
    fn groupings_stand_left_and_measures_flush_right() {
        let lines = layout(&Template::default(), &both(), &status(), &by_party()).unwrap();
        let fonts = both();
        let ends: Vec<f32> = ["120.00", "1,234,567.89", "-3.50"]
            .iter()
            .map(|t| {
                let line = lines.iter().find(|l| l.text == *t).unwrap();
                line.x + fonts.width(&line.text, line.size).unwrap()
            })
            .collect();
        assert!(
            ends.iter().all(|e| (e - ends[0]).abs() < 0.01),
            "amounts end together: {ends:?}"
        );
        let starts: Vec<f32> = ["CHAN", "LIM"]
            .iter()
            .map(|t| lines.iter().find(|l| l.text == *t).unwrap().x)
            .collect();
        assert_eq!(starts[0], starts[1], "groupings start together");
        assert!(
            starts[0] < ends[0] - fonts.width("1,234,567.89", 9.5).unwrap(),
            "the grouping stands left of the amount"
        );
    }

    #[test]
    fn the_filters_the_fields_day_and_the_notes_are_on_the_page() {
        let mut asked = by_party();
        asked["filters"] = json!([{"grouping": "account", "operator": "=", "values": ["CASH"]},
                                  {"grouping": "channel", "operator": "in", "values": ["WEB", "SHOP"]}]);
        asked["fields_as_of"] = json!("2026-12-31");
        asked["window_words"] = json!("4 weeks to 24 December 2026");
        asked["notes"] = json!([{"measure": "avg_line", "rows": 2, "why": "division by zero"}]);
        asked["doubt"] = json!("These figures may be wrong: the last comparison did not end");
        let text = text_of(&page(&both(), &status(), &asked).unwrap());
        for row in [
            "Only: account CASH; channel WEB, SHOP",
            "These figures may be wrong: the last comparison did not end",
            "Counted over: 4 weeks to 24 December 2026",
            "What each thing is, as it was on 31 December 2026",
            "Note: avg line was not worked out for 2 rows: division by zero",
        ] {
            assert!(text.iter().any(|r| r == row), "{row}: {text:?}");
        }
    }

    /// A page an owner reads (M8): no program's name over a column, a place by its name with the code small beside it, a
    /// share as percent, and what isn't there said in words.
    #[test]
    fn a_page_says_names_and_shares_as_a_person_does() {
        let mut said = answer(
            &["account", "variant.size", "on_hand_end", "sell_through"],
            json!([
                base("on_hand_end", "quantity"),
                base("sell_through", "number")
            ]),
            vec![
                json!({"account": "LOC-BUGIS", "variant.size": "38", "on_hand_end": "1452.0000", "sell_through": "0.6667"}),
                json!({"account": "LOC-FAR", "variant.size": null, "on_hand_end": "0.0000", "sell_through": null}),
            ],
        );
        said["heads"] = json!({"account": {"label": "Place"}, "variant.size": {"label": "Size"},
            "on_hand_end": {"label": "In stock", "unit": "pieces"}, "sell_through": {"label": "Sold", "unit": "percent"}});
        said["names"] = json!({"account": {"LOC-BUGIS": "Bugis shop"}});
        said["filters"] =
            json!([{"grouping": "account", "operator": "=", "values": ["LOC-BUGIS"]}]);
        let text = text_of(&page(&both(), &status(), &said).unwrap());
        for row in [
            "Place Size In stock Sold",
            "Bugis shop LOC-BUGIS 38 1,452 67 %",
            "LOC-FAR (no size) 0 -",
            "Only: Bugis shop",
        ] {
            assert!(text.iter().any(|r| r == row), "{row}: {text:?}");
        }
        // a head with a bracket: what isn't there is said without it
        let mut bracket = said.clone();
        bracket["heads"]["variant.size"]["label"] = json!("Size (EU)");
        let text = text_of(&page(&both(), &status(), &bracket).unwrap());
        assert!(
            text.iter().any(|r| r == "LOC-FAR (no size) 0 -"),
            "{text:?}"
        );
        // a reader who may not see the places' names has the codes alone, and the filter says what the code is of
        let mut without = said.clone();
        without["names"] = json!({});
        let text = text_of(&page(&both(), &status(), &without).unwrap());
        for row in ["LOC-BUGIS 38 1,452 67 %", "Only: place LOC-BUGIS"] {
            assert!(text.iter().any(|r| r == row), "{row}: {text:?}");
        }
        // the code never runs into the name
        let lines = layout(&Template::default(), &both(), &status(), &said).unwrap();
        let at = |words: &str| lines.iter().rfind(|line| line.text == words).unwrap();
        let (name, code) = (at("Bugis shop"), at("LOC-BUGIS"));
        assert!(
            code.x > name.x + both().width(&name.text, name.size).unwrap(),
            "{name:?} {code:?}"
        );
        assert!(code.size < name.size);
        // the file keeps the code in a column of its own, and rounds nothing
        let file = String::from_utf8(crate::exports::report_csv(&said).unwrap()).unwrap();
        assert_eq!(
            file,
            "Place (code),Place,Size,In stock,Sold (%)\r\nLOC-BUGIS,Bugis shop,38,1452,66.67\r\nLOC-FAR,,,0,\r\n"
        );
    }

    /// Under the rows stands what they come to; a share has none, and the file has no such line: whoever adds up its column would
    /// count everything twice.
    #[test]
    fn the_sum_stands_under_the_rows() {
        let mut said = answer(
            &["account", "on_hand_end", "sell_through"],
            json!([
                base("on_hand_end", "quantity"),
                base("sell_through", "number")
            ]),
            vec![
                json!({"account": "LOC-A", "on_hand_end": "1000.0000", "sell_through": "0.5000"}),
                json!({"account": "LOC-B", "on_hand_end": "7.5000", "sell_through": "0.5000"}),
            ],
        );
        said["sums"] = json!([{"rows": 2, "values": {"on_hand_end": "1007.5000"}}]);
        let text = text_of(&page(&both(), &status(), &said).unwrap());
        let at = |row: &str| {
            text.iter()
                .position(|r| r == row)
                .unwrap_or_else(|| panic!("{row}: {text:?}"))
        };
        assert!(at("Together 1,007.5") > at("LOC-B 7.5 0.5"));
        let file = String::from_utf8(crate::exports::report_csv(&said).unwrap()).unwrap();
        assert_eq!(file.lines().count(), 3, "{file}");
        let mut money = by_party();
        money["sums"] = json!([{"currency": "SGD", "rows": 3, "values": {"amount_total": 123468439, "line_count": 1237}}]);
        let text = text_of(&page(&both(), &status(), &money).unwrap());
        assert!(
            text.iter()
                .any(|r| r.starts_with("Together SGD 1,234,684.39")),
            "{text:?}"
        );
    }

    /// A name came from a person's hand or a platform's file: however long, on however many lines, in whatever script, it refuses no
    /// page. The code beside it is whole.
    #[test]
    fn a_name_never_refuses_a_page() {
        let long = "Linen shirt with long sleeves ".repeat(12);
        let mut said = answer(
            &["item", "on_hand_end"],
            json!([base("on_hand_end", "quantity")]),
            vec![
                json!({"item": "SHIRT-1", "on_hand_end": "3.0000"}),
                json!({"item": "SHIRT-2", "on_hand_end": "4.0000"}),
                json!({"item": "SHIRT-3", "on_hand_end": "5.0000"}),
            ],
        );
        said["names"] = json!({"item": {"SHIRT-1": long, "SHIRT-2": "Linen\n\tshirt", "SHIRT-3": "shirt \u{1F455}"}});
        said["filters"] =
            json!([{"grouping": "item", "operator": "in", "values": ["SHIRT-1", "SHIRT-3"]}]);
        let text = text_of(&page(&both(), &status(), &said).unwrap());
        for row in ["Linen shirt SHIRT-2 4", "SHIRT-3 5"] {
            assert!(text.iter().any(|r| r == row), "{row}: {text:?}");
        }
        let cut = text.iter().find(|r| r.contains("SHIRT-1 3")).unwrap();
        assert!(
            cut.starts_with("Linen shirt with long") && cut.contains("... SHIRT-1"),
            "{cut}"
        );
        // nothing is set smaller for it
        let lines = layout(&Template::default(), &both(), &status(), &said).unwrap();
        assert!(
            lines
                .iter()
                .any(|line| line.text == "3" && line.size == 9.5),
            "{lines:?}"
        );
    }

    /// Codes where names could stand: the head says so, on the page and in the file, or the same head had two contents.
    #[test]
    fn a_head_over_codes_says_so() {
        let mut said = answer(
            &["account", "on_hand_end"],
            json!([base("on_hand_end", "quantity")]),
            vec![json!({"account": "LOC-A", "on_hand_end": "3.0000"})],
        );
        said["heads"] = json!({"account": {"label": "Place", "codes": true}, "on_hand_end": {"label": "In stock"}});
        said["filters"] = json!([{"grouping": "account", "operator": "=", "values": ["LOC-A"]}]);
        let text = text_of(&page(&both(), &status(), &said).unwrap());
        for row in ["Place (code) In stock", "Only: place LOC-A"] {
            assert!(text.iter().any(|r| r == row), "{row}: {text:?}");
        }
        let file =
            |said: &Value| String::from_utf8(crate::exports::report_csv(said).unwrap()).unwrap();
        assert!(file(&said).starts_with("Place (code),In stock\r\n"));
        said["names"] = json!({"account": {"LOC-A": "Shop A"}});
        assert!(file(&said).starts_with("Place (code),Place,In stock\r\n"));
        assert!(
            text_of(&page(&both(), &status(), &said).unwrap())
                .iter()
                .any(|r| r == "Place In stock")
        );
    }

    #[test]
    fn a_saved_report_is_named_by_its_name_else_its_code() {
        let mut saved = by_party();
        saved["report"] = json!({"code": "SALES-PARTY", "version": 1, "name": "Sales by party"});
        let text = text_of(&page(&both(), &status(), &saved).unwrap());
        assert_eq!(text[1], "Sales by party");
        assert_eq!(
            text.last().unwrap(),
            "Sales by party · made on 12 December 2026, 21:57"
        );
        saved["report"]["name"] = Value::Null;
        let text = text_of(&page(&both(), &status(), &saved).unwrap());
        assert_eq!(text[1], "SALES-PARTY");
    }

    #[test]
    fn the_same_answer_gives_the_same_bytes_and_a_later_one_other_bytes() {
        let first = page(&both(), &status(), &by_party()).unwrap();
        assert_eq!(first, page(&both(), &status(), &by_party()).unwrap());
        let mut later = by_party();
        later["as_of"] = json!("2026-12-12T13:58:09Z");
        assert_ne!(first, page(&both(), &status(), &later).unwrap());
    }

    #[test]
    fn a_period_open_at_either_end_says_so() {
        for (period, said) in [
            (json!({"from": null, "to": null}), "All days"),
            (
                json!({"from": "2026-12-01", "to": null}),
                "From 1 December 2026 on",
            ),
            (
                json!({"from": null, "to": "2026-12-31"}),
                "All days up to 31 December 2026",
            ),
        ] {
            let mut asked = by_party();
            asked["period"] = period;
            let text = text_of(&page(&both(), &status(), &asked).unwrap());
            assert_eq!(text[2], said, "{text:?}");
        }
    }

    #[test]
    fn as_of_is_on_the_business_s_clock() {
        assert_eq!(
            local("2026-12-12T13:57:09Z", "+08:00").as_deref(),
            Some("2026-12-12 21:57 (+08:00)")
        );
        // past midnight, past the year's end, behind UTC, into a leap day, and a half-hour zone
        assert_eq!(
            local("2026-12-31T17:30:00Z", "+08:00").as_deref(),
            Some("2027-01-01 01:30 (+08:00)")
        );
        assert_eq!(
            local("2026-03-01T03:00:00Z", "-05:00").as_deref(),
            Some("2026-02-28 22:00 (-05:00)")
        );
        assert_eq!(
            local("2028-03-01T02:00:00Z", "-05:00").as_deref(),
            Some("2028-02-29 21:00 (-05:00)")
        );
        assert_eq!(
            local("2026-12-12T20:00:00Z", "+05:30").as_deref(),
            Some("2026-12-13 01:30 (+05:30)")
        );
        assert_eq!(local("yesterday", "+08:00"), None);
        assert_eq!(local("2026-12-12T13:57:09Z", "SGT"), None);
    }
}
