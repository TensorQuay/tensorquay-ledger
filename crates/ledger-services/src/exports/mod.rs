//! Files a person can hand on (milestone M7, task 8; design `m7-shared-services.md`, "Task 8 in detail"). A file read
//! is registered at the gate, which reads its rows as the caller; here the rows become the file. No SQL and no
//! permission check here: what a file holds is what its caller could read row by row.

pub mod csv;
pub mod layout;
pub mod page;
pub mod pdf;
pub mod printed;
#[cfg(test)]
pub(crate) mod read_back;
pub mod said;
pub mod voucher;

use csv::Cell;
use ledger_api::{ErrorBody, ErrorCode, FileAnswer, Reply};
use ledger_control::currencies::written;
use ledger_gate::{Gate, Principal};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The accountant's file's columns, in order (design, "The accountant's file").
pub const ENTRY_COLUMNS: [&str; 13] = [
    "date",
    "document",
    "entry",
    "line",
    "account_code",
    "account_name",
    "description",
    "debit",
    "credit",
    "currency",
    "tax_code",
    "unit",
    "party",
];

/// `export.entries`: the gate's rows, as the caller, made the accountant's CSV.
pub async fn entries(gate: &Gate, principal: &Principal, inputs: &Map<String, Value>) -> Reply {
    let reply = gate.read_as(principal, "export.entries", inputs).await;
    let Some(result) = reply.result_value().filter(|_| reply.is_ok()).cloned() else {
        return reply;
    };
    let rows = result["rows"].as_array().cloned().unwrap_or_default();
    match entries_csv(&rows) {
        Ok(bytes) => {
            let name = format!(
                "entries-{}-{}.csv",
                result["from"].as_str().unwrap_or("first"),
                result["to"].as_str().unwrap_or("last")
            );
            let file = FileAnswer::of("text/csv; charset=utf-8", &name, &bytes);
            Reply::result(
                reply.correlation_id(),
                json!({"file": file, "rows": rows.len()}),
            )
        }
        Err(error) => Reply::error(reply.correlation_id(), error),
    }
}

/// The rows as the accountant's CSV, once each entry's debits equal its credits in each currency. While the kernel
/// holds they always do: the refusal is a tripwire.
pub fn entries_csv(rows: &[Value]) -> Result<Vec<u8>, ErrorBody> {
    let mut sums: BTreeMap<(i64, String), i128> = BTreeMap::new();
    let mut cells = Vec::with_capacity(rows.len());
    for row in rows {
        let text = |name: &str| row[name].as_str().unwrap_or_default().to_string();
        let amount = row["amount_minor"].as_i64().unwrap_or_default();
        let currency = text("currency");
        let entry = row["entry"].as_i64().unwrap_or_default();
        *sums.entry((entry, currency.clone())).or_default() += i128::from(amount);
        let (debit, credit) = if amount >= 0 {
            (written(amount, &currency), String::new())
        } else {
            (String::new(), written(amount, &currency))
        };
        cells.push(vec![
            Cell::text(text("date")),
            Cell::text(text("document")),
            Cell::number(entry.to_string()),
            Cell::number(row["line"].as_i64().unwrap_or_default().to_string()),
            Cell::text(text("account_code")),
            Cell::text(text("account_name")),
            Cell::text(text("description")),
            Cell::number(debit),
            Cell::number(credit),
            Cell::text(currency),
            Cell::text(""),
            Cell::text(text("unit")),
            Cell::text(text("party")),
        ]);
    }
    if let Some(((entry, currency), off)) = sums.iter().find(|(_, sum)| **sum != 0) {
        return Err(ErrorBody::new(
            ErrorCode::Error,
            format!(
                "the entry of event {entry} does not balance in {currency} (off by {off} minor units): no file was made"
            ),
        ));
    }
    Ok(csv::write(&ENTRY_COLUMNS, &cells))
}

/// `report.render` (M7, task 8d): the gate gives the answer, a saved report's or a question's, as the caller may read
/// it; this makes its page (with the fonts of the fonts folder) or its CSV. A page the answer does not fit on is
/// refused, naming `--format csv`.
pub async fn report(gate: &Gate, principal: &Principal, inputs: &Map<String, Value>) -> Reply {
    let reply = gate.read_as(principal, "report.render", inputs).await;
    let Some(answer) = reply.result_value().filter(|_| reply.is_ok()).cloned() else {
        return reply;
    };
    let name = answer["report"]["code"]
        .as_str()
        .unwrap_or("report")
        .to_string();
    let made = if inputs.get("format").and_then(Value::as_str) == Some("csv") {
        report_csv(&answer).map(|bytes| ("text/csv; charset=utf-8", format!("{name}.csv"), bytes))
    } else {
        let status = gate.read_as(principal, "status.get", &Map::new()).await;
        let Some(status) = status.result_value().filter(|_| status.is_ok()).cloned() else {
            return status;
        };
        fonts()
            .and_then(|fonts| page::page(&fonts, &status, &answer))
            .map(|bytes| ("application/pdf", format!("{name}.pdf"), bytes))
    };
    match made {
        Ok((media_type, file_name, bytes)) => {
            let file = FileAnswer::of(media_type, &file_name, &bytes);
            let mut said = json!({"file": file, "rows": answer["row_count"]});
            // a file of rows has no place for a line about them: who asks for it is told beside it (M8)
            if answer["doubt"].is_string() {
                said["doubt"] = answer["doubt"].clone();
            }
            Reply::result(reply.correlation_id(), said)
        }
        Err(problem) => Reply::error(reply.correlation_id(), problem),
    }
}

/// A report's answer as CSV (M7, task 8d): a row per answer row; money a decimal number in its row's currency, a count, a
/// quantity and a business measure numbers, never guarded; a grouping text, guarded. Its heads are the page's, a share's with
/// `(%)` and its values times 100; a place or a thing has its code in one column and its name in the next, so that a program
/// keeps its key (M8). Nothing is rounded, and no thousands are set apart.
/// Refused when only part of the rows came back.
pub fn report_csv(answer: &Value) -> Result<Vec<u8>, ErrorBody> {
    if answer["more"] == true {
        return Err(ErrorBody::new(
            ErrorCode::Invalid,
            format!(
                "only part of the rows came back, and a file never holds part of them: narrow the question, or \
                 ask for a larger limit, at most {}",
                ledger_control::reports::MOST_ROWS
            ),
        ));
    }
    let kinds = measure_kinds(answer);
    let columns: Vec<&str> = answer["columns"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut heads: Vec<String> = Vec::new();
    for code in &columns {
        let label = label_of(answer, code);
        if answer["names"][code].is_object() {
            heads.push(format!("{label} (code)"));
        }
        heads.push(if is_share(answer, code) {
            format!("{label} (%)")
        } else {
            label
        });
    }
    let mut cells = Vec::new();
    for row in answer["rows"].as_array().into_iter().flatten() {
        let mut line = Vec::with_capacity(heads.len());
        for code in &columns {
            let value = &row[*code];
            if answer["names"][code].is_object() {
                line.push(Cell::text(layout::text(value)));
                line.push(Cell::text(name_in(answer, code, value).unwrap_or_default()));
                continue;
            }
            line.push(match kinds.get(code) {
                None => Cell::text(layout::text(value)),
                Some(&"money") => match money_in(code, row)? {
                    // `written` leaves the sign to its caller: a report's amount keeps its own
                    Some((minor, currency)) => {
                        let sign = if minor < 0 { "-" } else { "" };
                        Cell::number(format!("{sign}{}", written(minor, &currency)))
                    }
                    None => Cell::number(layout::text(value)),
                },
                Some(_) if is_share(answer, code) => {
                    Cell::number(said::hundredfold(&layout::text(value)))
                }
                Some(_) => Cell::number(said::plain(&layout::text(value))),
            });
        }
        cells.push(line);
    }
    let heads: Vec<&str> = heads.iter().map(String::as_str).collect();
    Ok(csv::write(&heads, &cells))
}

/// What a page and a file write over a column: the answer's own word for it.
pub(crate) fn label_of(answer: &Value, code: &str) -> String {
    let head = &answer["heads"][code];
    let label = head["label"]
        .as_str()
        // a filter of what is no column has no head: its code in words, "account kind"
        .map_or_else(|| code.replace(['_', '.'], " "), str::to_string);
    // codes stand under it where names could, had the reader the right to them: said, or one head had two contents (M8)
    if head["codes"] == true && !answer["names"][code].is_object() {
        format!("{label} (code)")
    } else {
        label
    }
}

pub(crate) fn is_share(answer: &Value, code: &str) -> bool {
    answer["heads"][code]["unit"] == "percent"
}

/// The name of a place or a thing in this row, when the reader may see it.
pub(crate) fn name_in(answer: &Value, code: &str, value: &Value) -> Option<String> {
    answer["names"][code][value.as_str()?]
        .as_str()
        .map(str::to_string)
}

/// Each measure of a report's answer, by code, with what kind of value it is (`money`, `quantity`, `number`).
pub(crate) fn measure_kinds(answer: &Value) -> BTreeMap<&str, &str> {
    answer["measures"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| Some((m["code"].as_str()?, m["value"].as_str().unwrap_or("number"))))
        .collect()
}

/// A money value of a report's row: its minor units and its row's currency, or nothing when the row has no whole
/// number there. Money in a row without a currency is refused, never shown in a guessed currency's decimals.
pub(crate) fn money_in(code: &str, row: &Value) -> Result<Option<(i64, String)>, ErrorBody> {
    let Some(minor) = row[code].as_i64() else {
        return Ok(None);
    };
    match row["currency"].as_str() {
        Some(currency) => Ok(Some((minor, currency.to_string()))),
        None => Err(ErrorBody::new(
            ErrorCode::Error,
            format!("{code} is money, and its row gives no currency: it is not guessed"),
        )),
    }
}

/// A records file: its bytes, how many rows it holds, and how many records (or variants) it left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordsFile {
    pub bytes: Vec<u8>,
    pub rows: usize,
    pub left_out: usize,
}

/// The answer of `record.list` (`party`, `item`) or of `account.list` (`accounts`) as a file with the import's own
/// column names (design, "Task 8b: what reading the code settled").
pub fn records_csv(kind: &str, listed: &Value) -> RecordsFile {
    let withheld: Vec<&str> = listed["withheld"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| one["field"].as_str())
        .collect();
    let records = listed["records"].as_array().cloned().unwrap_or_default();
    // the business's own fields, by name, of every record the file holds
    let own = |records: &[&Value]| -> Vec<String> {
        let mut names: Vec<String> = records
            .iter()
            .filter_map(|record| record["fields"].as_object())
            .flat_map(|fields| fields.keys().cloned())
            .collect();
        names.sort();
        names.dedup();
        names
    };
    let (headers, rows, left_out): (Vec<String>, Vec<Vec<Cell>>, usize) = match kind {
        "accounts" => {
            let accounts = listed["accounts"].as_array().cloned().unwrap_or_default();
            let rows = accounts
                .iter()
                .map(|account| {
                    let mut cells: Vec<Cell> = ["code", "name", "kind", "currency", "unit"]
                        .iter()
                        .map(|column| cell(&account[*column]))
                        .collect();
                    cells.push(Cell::text(if account["allow_negative"] == json!(true) {
                        "yes"
                    } else {
                        "no"
                    }));
                    cells
                })
                .collect();
            let headers = ["code", "name", "kind", "currency", "unit", "allow_negative"];
            (headers.map(String::from).to_vec(), rows, 0)
        }
        "item" => {
            // one row a variant; a closed variant is left out, as an import would add it open
            let mut variants: Vec<(&Value, &Value)> = Vec::new();
            let mut left_out = 0;
            for record in &records {
                for variant in record["variants"].as_array().into_iter().flatten() {
                    if variant["status"] == json!("closed") {
                        left_out += 1;
                    } else {
                        variants.push((record, variant));
                    }
                }
            }
            let mut attributes: Vec<String> = variants
                .iter()
                .filter_map(|(_, variant)| variant["attributes"].as_object())
                .flat_map(|given| given.keys().cloned())
                .collect();
            attributes.sort();
            attributes.dedup();
            let kept: Vec<&Value> = records.iter().collect();
            let fields = own(&kept);
            let item = ["code", "name", "kind", "unit"];
            let of_variant = ["sku", "barcode"];
            let mut headers: Vec<String> = item
                .iter()
                .chain(&of_variant)
                .map(|h| h.to_string())
                .collect();
            headers.extend(attributes.iter().map(|name| format!("attribute.{name}")));
            headers.extend(fields.iter().cloned());
            let rows = variants
                .iter()
                .map(|(record, variant)| {
                    let mut cells: Vec<Cell> =
                        item.iter().map(|column| cell(&record[*column])).collect();
                    cells.extend(of_variant.iter().map(|column| cell(&variant[*column])));
                    cells.extend(
                        attributes
                            .iter()
                            .map(|name| cell(&variant["attributes"][name])),
                    );
                    cells.extend(fields.iter().map(|name| cell(&record["fields"][name])));
                    cells
                })
                .collect();
            (headers, rows, left_out)
        }
        _ => {
            // a party merged into another is its survivor's; an erased one has no name to give
            let (kept, gone): (Vec<&Value>, Vec<&Value>) = records.iter().partition(|record| {
                record["merged_into"].is_null() && record["redacted"] != json!(true)
            });
            let fields = own(&kept);
            let own_columns: Vec<&str> = ["code", "kind", "name", "roles", "phone", "email"]
                .into_iter()
                .filter(|column| !withheld.contains(column))
                .collect();
            let mut headers: Vec<String> = own_columns.iter().map(|h| h.to_string()).collect();
            headers.extend(fields.iter().cloned());
            let rows = kept
                .iter()
                .map(|record| {
                    let mut cells: Vec<Cell> = own_columns
                        .iter()
                        .map(|column| match *column {
                            "roles" => Cell::text(
                                record["roles"]
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .filter_map(Value::as_str)
                                    .collect::<Vec<_>>()
                                    .join(";"),
                            ),
                            other => cell(&record[other]),
                        })
                        .collect();
                    cells.extend(fields.iter().map(|name| cell(&record["fields"][name])));
                    cells
                })
                .collect();
            (headers, rows, gone.len())
        }
    };
    let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
    RecordsFile {
        bytes: csv::write(&headers, &rows),
        rows: rows.len(),
        left_out,
    }
}

/// A value as a cell: a number as a number, never guarded; nothing as an empty cell; anything else as text.
fn cell(value: &Value) -> Cell {
    match value {
        Value::Null => Cell::text(""),
        Value::Number(number) => Cell::number(number.to_string()),
        Value::String(text) => Cell::text(text.clone()),
        Value::Bool(yes) => Cell::text(if *yes { "yes" } else { "no" }),
        other => Cell::text(other.to_string()),
    }
}

/// `export.records`: the gate's rows, as the caller, made a file with the import's own column names.
pub async fn records(gate: &Gate, principal: &Principal, inputs: &Map<String, Value>) -> Reply {
    let reply = gate.read_as(principal, "export.records", inputs).await;
    let Some(listed) = reply.result_value().filter(|_| reply.is_ok()).cloned() else {
        return reply;
    };
    let kind = inputs
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let made = records_csv(kind, &listed);
    let name = match kind {
        "party" => "parties.csv",
        "item" => "items.csv",
        _ => "accounts.csv",
    };
    let file = FileAnswer::of("text/csv; charset=utf-8", name, &made.bytes);
    let withheld = listed.get("withheld").cloned().unwrap_or_else(|| json!([]));
    Reply::result(
        reply.correlation_id(),
        json!({"file": file, "rows": made.rows, "withheld": withheld, "left_out": made.left_out}),
    )
}

/// The fonts folder: `LEDGER_FONTS_DIR`, else `/fonts` (the install mounts it there, read-only).
fn fonts_folder() -> std::path::PathBuf {
    std::env::var_os("LEDGER_FONTS_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/fonts"))
}

/// The fonts of the folder, by file name: each `.ttf`, `.otf`, `.ttc` or `.otc`, read when a document is drawn.
fn fonts() -> Result<pdf::Fonts, ErrorBody> {
    let folder = fonts_folder();
    let entries = std::fs::read_dir(&folder).map_err(|_| {
        ErrorBody::new(
            ErrorCode::Error,
            format!(
                "there is no fonts folder at {}: add one, with a font in it, to draw a document",
                folder.display()
            ),
        )
    })?;
    let mut names: Vec<std::path::PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                ["ttf", "otf", "ttc", "otc"].contains(&e.to_ascii_lowercase().as_str())
            })
        })
        .collect();
    names.sort();
    let mut files = Vec::with_capacity(names.len());
    for path in names {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        let bytes = std::fs::read(&path).map_err(|problem| {
            ErrorBody::new(
                ErrorCode::Error,
                format!("{name} in the fonts folder cannot be read: {problem}"),
            )
        })?;
        files.push((name, bytes));
    }
    pdf::Fonts::new(files)
}

/// `document.render` (M7, task 8c): the document through the gate (`journal-read`), the business's name through
/// `status.get`, then the voucher, drawn with the fonts folder's fonts.
pub async fn document(gate: &Gate, principal: &Principal, inputs: &Map<String, Value>) -> Reply {
    let reply = gate.read_as(principal, "document.render", inputs).await;
    // as text, the gate's answer is the document drawn by its template (task 3)
    if inputs.get("format").and_then(Value::as_str) == Some("text") {
        return reply;
    }
    let Some(answer) = reply.result_value().filter(|_| reply.is_ok()).cloned() else {
        return reply;
    };
    let number = inputs
        .get("number")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if answer["found"] != true {
        return Reply::error(
            reply.correlation_id(),
            ErrorBody::new(
                ErrorCode::Invalid,
                format!("there is no such document as {number} in this business"),
            ),
        );
    }
    let status = gate.read_as(principal, "status.get", &Map::new()).await;
    let Some(status) = status.result_value().filter(|_| status.is_ok()).cloned() else {
        return status;
    };
    // a document of a type with templates: the generic layout of the one the gate chose; the core's journal: its voucher
    let drawn = fonts().and_then(|fonts| {
        if answer.get("template").is_some() {
            printed::printed(&fonts, &answer)
        } else {
            voucher::voucher(&fonts, &status, &answer)
        }
    });
    match drawn {
        Ok(bytes) => {
            let file = FileAnswer::of("application/pdf", &format!("{number}.pdf"), &bytes);
            let mut done = json!({"file": file});
            // what the paper itself doesn't say (M8)
            if answer["warnings"].is_array() {
                done["warnings"] = answer["warnings"].clone();
            }
            Reply::result(reply.correlation_id(), done)
        }
        Err(problem) => Reply::error(reply.correlation_id(), problem),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(
        entry: i64,
        document: &str,
        line: i64,
        account: &str,
        amount: i64,
        currency: &str,
    ) -> Value {
        json!({"date": "2026-12-14", "document": document, "line": line, "account_code": account,
               "account_name": account.to_lowercase(), "description": "takings", "amount_minor": amount,
               "currency": currency, "unit": "BUGIS", "party": null, "entry": entry})
    }

    #[test]
    fn exd_001_each_line_is_a_debit_or_a_credit() {
        let rows = [
            line(1, "J-000001", 1, "CASH", 12000, "SGD"),
            line(1, "J-000001", 2, "SALES", -12000, "SGD"),
        ];
        let text = String::from_utf8(entries_csv(&rows).unwrap()).unwrap();
        let lines: Vec<&str> = text.split("\r\n").collect();
        assert_eq!(lines[0], ENTRY_COLUMNS.join(","));
        assert_eq!(
            lines[1],
            "2026-12-14,J-000001,1,1,CASH,cash,takings,120.00,,SGD,,BUGIS,"
        );
        assert_eq!(
            lines[2],
            "2026-12-14,J-000001,1,2,SALES,sales,takings,,120.00,SGD,,BUGIS,"
        );
    }

    #[test]
    fn exd_001_an_entry_that_does_not_balance_makes_no_file() {
        let rows = [
            line(1, "J-000001", 1, "CASH", 12000, "SGD"),
            line(1, "J-000001", 2, "SALES", -11000, "SGD"),
        ];
        let error = entries_csv(&rows).unwrap_err();
        assert!(error.message.contains("does not balance"), "{error:?}");
    }

    #[test]
    fn exd_001_each_entry_balances_not_only_its_document() {
        // a reversal is filed under the first entry's document: two entries, one document, lines from 1 again. Here
        // the first is 0.10 over and the second 0.10 under: the document balances, each entry does not.
        let off = [
            line(1, "J-000001", 1, "CASH", 100, "SGD"),
            line(1, "J-000001", 2, "SALES", -90, "SGD"),
            line(2, "J-000001", 1, "CASH", -100, "SGD"),
            line(2, "J-000001", 2, "SALES", 90, "SGD"),
        ];
        let error = entries_csv(&off).unwrap_err();
        assert!(error.message.contains("event 1"), "{error:?}");
        // the true reversal: each entry balances, and its lines are told from the first's by the entry
        let mut good = off.clone();
        good[1]["amount_minor"] = json!(-100);
        good[3]["amount_minor"] = json!(100);
        let text = String::from_utf8(entries_csv(&good).unwrap()).unwrap();
        assert!(text.contains("J-000001,1,1,CASH"), "{text}");
        assert!(text.contains("J-000001,2,1,CASH"), "{text}");
    }

    #[test]
    fn exd_003_each_currency_balances_with_its_own_places() {
        let rows = [
            line(1, "J-000001", 1, "CASH-JPY", 1500, "JPY"),
            line(1, "J-000001", 2, "SALES-JPY", -1500, "JPY"),
            line(2, "J-000002", 1, "CASH-BHD", 1250, "BHD"),
            line(2, "J-000002", 2, "SALES-BHD", -1250, "BHD"),
        ];
        let text = String::from_utf8(entries_csv(&rows).unwrap()).unwrap();
        assert!(text.contains(",1500,,JPY,"), "{text}");
        assert!(text.contains(",,1500,JPY,"), "{text}");
        assert!(text.contains(",1.250,,BHD,"), "{text}");
        // no float, so no exponent
        assert!(!text.contains("E+") && !text.contains("e+"), "{text}");
    }

    #[test]
    fn exd_004_a_party_or_reason_that_starts_as_a_formula_is_guarded() {
        let mut row = line(1, "J-000001", 1, "CASH", 100, "SGD");
        row["party"] = json!("=HYPERLINK(\"x\")");
        row["description"] = json!("@cmd");
        let mut other = line(1, "J-000001", 2, "SALES", -100, "SGD");
        other["party"] = json!("Tan, Ah Kow");
        let text = String::from_utf8(entries_csv(&[row, other]).unwrap()).unwrap();
        assert!(text.contains(",'@cmd,"), "{text}");
        assert!(text.contains(",\"'=HYPERLINK(\"\"x\"\")\"\r\n"), "{text}");
        assert!(text.contains(",\"Tan, Ah Kow\"\r\n"), "{text}");
    }

    // ---- M7, task 8b: the records files

    fn party(
        code: &str,
        name: Option<&str>,
        fields: Value,
        merged: Option<&str>,
        redacted: bool,
    ) -> Value {
        json!({"code": code, "kind": "person", "name": name, "roles": ["customer"], "phone": null, "email": null,
               "fields": fields, "merged_into": merged, "redacted": redacted})
    }

    fn lines(file: &RecordsFile) -> Vec<String> {
        String::from_utf8(file.bytes.clone())
            .unwrap()
            .trim_end_matches("\r\n")
            .split("\r\n")
            .map(str::to_string)
            .collect()
    }

    /// EXD-005: a parties file has the import's column names, the business's own fields after them by name, the
    /// roles joined by `;`; a merged party and an erased one are left out and counted; the guard as in task 8a.
    #[test]
    fn exd_005_a_parties_file_has_the_import_s_columns() {
        let mut mei = party(
            "P-MEI",
            Some("Mei, Tan"),
            json!({"tier": "gold", "nric_last4": "123A"}),
            None,
            false,
        );
        mei["phone"] = json!("+65 8000 0001");
        mei["email"] = json!("mei@example.com");
        let mut acme = party("P-ACME", Some("Acme \"Shoes\""), json!({}), None, false);
        acme["kind"] = json!("organisation");
        acme["roles"] = json!(["customer", "supplier"]);
        let listed = json!({"type": "party", "withheld": [], "records": [
            acme,
            party("P-DUP", Some("Mei T"), json!({}), Some("P-MEI"), false),
            party("P-GONE", None, json!({}), None, true),
            mei,
        ]});
        let file = records_csv("party", &listed);
        assert_eq!(
            lines(&file),
            [
                "code,kind,name,roles,phone,email,nric_last4,tier",
                "P-ACME,organisation,\"Acme \"\"Shoes\"\"\",customer;supplier,,,,",
                "P-MEI,person,\"Mei, Tan\",customer,'+65 8000 0001,mei@example.com,123A,gold",
            ]
        );
        assert_eq!((file.rows, file.left_out), (2, 2));
    }

    /// EXD-009's file (task 8e tests it through the service): a field the caller's classes withheld has no column,
    /// never an empty one.
    #[test]
    fn a_withheld_field_has_no_column() {
        let listed = json!({"type": "party", "records": [
            {"code": "P-MEI", "kind": "person", "roles": ["customer"], "fields": {"tier": "gold"},
             "merged_into": null, "redacted": false}],
            "withheld": [{"field": "email", "class": "personal"}, {"field": "name", "class": "personal"},
                         {"field": "nric_last4", "class": "personal"}, {"field": "phone", "class": "personal"}]});
        assert_eq!(
            lines(&records_csv("party", &listed)),
            ["code,kind,roles,tier", "P-MEI,person,customer,gold"]
        );
    }

    /// EXD-005: an items file is one row a variant, the item's values on each; an attribute's column for each
    /// attribute any variant has, by name; the business's own fields after; a closed variant is left out, as an
    /// import would add it open.
    #[test]
    fn exd_005_an_items_file_is_one_row_a_variant() {
        let listed = json!({"type": "item", "withheld": [], "records": [
            {"code": "BOOT", "name": "Boot, \"Ranger\"", "kind": "good", "unit": "pair",
             "fields": {"season": "AW26"}, "variants": [
                {"sku": "BOOT-40-BRN", "barcode": "888001", "attributes": {"colour": "brown", "size": "40"},
                 "status": "open"},
                {"sku": "BOOT-41-BRN", "barcode": null, "attributes": {"size": "41"}, "status": "open"},
                {"sku": "BOOT-42-BRN", "barcode": null, "attributes": {"size": "42"}, "status": "closed"}]},
            {"code": "SHOE", "name": "Shoe", "kind": "good", "unit": null, "fields": {}, "variants": [
                {"sku": "SHOE-38-BLK", "barcode": null, "attributes": {}, "status": "open"}]},
        ]});
        let file = records_csv("item", &listed);
        assert_eq!(
            lines(&file),
            [
                "code,name,kind,unit,sku,barcode,attribute.colour,attribute.size,season",
                "BOOT,\"Boot, \"\"Ranger\"\"\",good,pair,BOOT-40-BRN,888001,brown,40,AW26",
                "BOOT,\"Boot, \"\"Ranger\"\"\",good,pair,BOOT-41-BRN,,,41,AW26",
                "SHOE,Shoe,good,,SHOE-38-BLK,,,,",
            ]
        );
        assert_eq!((file.rows, file.left_out), (3, 1));
    }

    /// EXD-005: the accounts file holds `account.list`'s rows, each as the read gives it; yes or no for a flag.
    #[test]
    fn exd_005_an_accounts_file_holds_the_read_s_rows() {
        let listed = json!({"accounts": [
            {"code": "BND-CUSTOMERS", "name": "Customers", "kind": "boundary", "currency": null, "unit": null,
             "allow_negative": true},
            {"code": "CASH", "name": "Cash", "kind": "money", "currency": "SGD", "unit": null, "allow_negative": false},
            {"code": "LOC-BUGIS", "name": "Bugis", "kind": "quantity", "currency": null, "unit": "BUGIS",
             "allow_negative": false},
        ]});
        let file = records_csv("accounts", &listed);
        assert_eq!(
            lines(&file),
            [
                "code,name,kind,currency,unit,allow_negative",
                "BND-CUSTOMERS,Customers,boundary,,,yes",
                "CASH,Cash,money,SGD,,no",
                "LOC-BUGIS,Bugis,quantity,,BUGIS,no",
            ]
        );
        assert_eq!((file.rows, file.left_out), (3, 0));
    }

    /// A field whose value is a number is a number cell: never guarded, so a negative one reads back as itself.
    #[test]
    fn a_number_field_is_written_as_a_number() {
        let listed = json!({"type": "party", "withheld": [], "records": [
            party("P-1", Some("One"), json!({"visits": -3}), None, false),
            party("P-2", Some("=Two"), json!({"visits": 12}), None, false),
        ]});
        assert_eq!(
            lines(&records_csv("party", &listed)),
            [
                "code,kind,name,roles,phone,email,visits",
                "P-1,person,One,customer,,,-3",
                "P-2,person,'=Two,customer,,,12",
            ]
        );
    }

    // ---- M7, task 8d: a report as CSV

    fn report(columns: &[&str], measures: Value, rows: Vec<Value>) -> Value {
        json!({"subject": "journal_line", "as_of": "2026-12-12T13:57:09Z",
               "period": {"from": "2026-12-01", "to": "2026-12-31"}, "filters": [], "columns": columns,
               "row_count": rows.len(), "rows": rows, "more": false, "measures": measures, "notes": [],
               "fields_as_of": null})
    }

    fn measure(code: &str, value: &str) -> Value {
        json!({"code": code, "version": 1, "definition": "a sum", "value": value})
    }

    fn csv_of(answer: &Value) -> String {
        String::from_utf8(report_csv(answer).unwrap()).unwrap()
    }

    #[test]
    fn exd_008_the_csv_holds_the_answer_s_rows_in_its_columns() {
        let answer = report(
            &["party", "currency", "amount_total", "line_count"],
            json!([
                measure("amount_total", "money"),
                measure("line_count", "number")
            ]),
            vec![
                json!({"party": "CHAN", "currency": "SGD", "amount_total": 12000, "line_count": 2}),
                json!({"party": "LIM", "currency": "SGD", "amount_total": 123456789, "line_count": 1234}),
                json!({"party": null, "currency": "SGD", "amount_total": -350, "line_count": 1}),
            ],
        );
        assert_eq!(
            csv_of(&answer),
            "party,currency,amount total,line count\r\n\
             CHAN,SGD,120.00,2\r\n\
             LIM,SGD,1234567.89,1234\r\n\
             ,SGD,-3.50,1\r\n"
        );
    }

    #[test]
    fn money_is_a_number_in_its_currency_s_decimals_never_guarded() {
        let answer = report(
            &["currency", "amount_total"],
            json!([measure("amount_total", "money")]),
            vec![
                json!({"currency": "JPY", "amount_total": -1500}),
                json!({"currency": "BHD", "amount_total": -1500}),
            ],
        );
        assert_eq!(
            csv_of(&answer),
            "currency,amount total\r\nJPY,-1500\r\nBHD,-1.500\r\n"
        );
    }

    #[test]
    fn a_grouping_that_starts_as_a_formula_is_guarded() {
        let answer = report(
            &["party", "currency", "amount_total"],
            json!([measure("amount_total", "money")]),
            vec![json!({"party": "=HYPERLINK(\"x\")", "currency": "SGD", "amount_total": -100})],
        );
        let text = csv_of(&answer);
        assert!(
            text.contains("\"'=HYPERLINK(\"\"x\"\")\",SGD,-1.00\r\n"),
            "{text}"
        );
    }

    #[test]
    fn a_quantity_and_a_business_measure_are_numbers_as_answered() {
        let answer = report(
            &["account", "currency", "quantity_total", "avg_line"],
            json!([measure("quantity_total", "quantity"),
                   {"code": "avg_line", "version": 1, "definition": "amount_total / line_count", "value": "number",
                    "places": 1}]),
            vec![
                json!({"account": "SHOES", "currency": null, "quantity_total": "-12.5000", "avg_line": null}),
                json!({"account": "CASH", "currency": "SGD", "quantity_total": null, "avg_line": "-5625.0"}),
            ],
        );
        assert_eq!(
            csv_of(&answer),
            "account,currency,quantity total,avg line\r\nSHOES,,-12.5,\r\nCASH,SGD,,-5625\r\n"
        );
    }

    #[test]
    fn a_file_of_part_of_the_rows_is_refused() {
        let mut part = report(
            &["currency", "amount_total"],
            json!([measure("amount_total", "money")]),
            vec![json!({"currency": "SGD", "amount_total": 100})],
        );
        part["more"] = json!(true);
        let problem = report_csv(&part).unwrap_err();
        assert_eq!(problem.code, ErrorCode::Invalid, "{problem:?}");
        assert!(
            problem.message.contains("only part of the rows") && problem.message.contains("10000"),
            "{problem:?}"
        );
    }

    #[test]
    fn money_without_its_currency_is_refused_in_a_file_too() {
        let bare = report(
            &["account", "amount_total"],
            json!([measure("amount_total", "money")]),
            vec![json!({"account": "CASH", "amount_total": 12000})],
        );
        let problem = report_csv(&bare).unwrap_err();
        assert_eq!(problem.code, ErrorCode::Error, "{problem:?}");
        assert!(problem.message.contains("currency"), "{problem:?}");
    }
}
