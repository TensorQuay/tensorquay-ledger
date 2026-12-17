//! A journal as a voucher (M7, task 8c: EXD-006, EXD-007, EXD-012): a layout over `pdf`.
//!
//! A voucher shows the business's name, "Journal voucher" and the document's number, its day (the business's day),
//! its status and its unit, the reasons it was written with, then a table of its lines: the line's number, its
//! account's code and name, its party (by code: a party's name is personal) or SKU, its debit or credit (a positive
//! amount is a debit, as in the accountant's file) and its currency, and the totals of each currency. A quantity
//! journal shows its quantities in the same columns and has no money totals. A posted document shows its posted lines;
//! a pending or voided one, its hold's lines. Every page repeats the table's head and ends with the number and the
//! page; a text too long for its column is cut, ending in "...".

use super::layout::{Fit, Template, cell, fit, id_of, shown, text, wrap};
use super::pdf::{Fonts, Line, PAGE_HEIGHT, PAGE_WIDTH};
use ledger_api::{ErrorBody, ErrorCode};
use serde_json::{Value, json};

/// A column of the table: from `x`, `width` wide.
struct Column {
    head: &'static str,
    x: f32,
    width: f32,
    fit: Fit,
}

const COLUMNS: [Column; 7] = [
    Column {
        head: "Line",
        x: 56.0,
        width: 22.0,
        fit: Fit::Smaller,
    },
    Column {
        head: "Account",
        x: 80.0,
        width: 88.0,
        fit: Fit::Smaller,
    },
    Column {
        head: "Name",
        x: 172.0,
        width: 106.0,
        fit: Fit::Cut,
    },
    Column {
        head: "Party or SKU",
        x: 282.0,
        width: 68.0,
        fit: Fit::Smaller,
    },
    Column {
        head: "Debit",
        x: 354.0,
        width: 66.0,
        fit: Fit::Right,
    },
    Column {
        head: "Credit",
        x: 426.0,
        width: 66.0,
        fit: Fit::Right,
    },
    Column {
        head: "Currency",
        x: 497.0,
        width: 42.28,
        fit: Fit::Smaller,
    },
];

/// One row of the table: a text for each column.
type Row = [String; 7];

/// The lines the voucher shows: the posted ones when there are any, else the hold's.
fn shown_lines(document: &Value) -> Vec<&Value> {
    let lines: Vec<&Value> = document["lines"]
        .as_array()
        .map(|l| l.iter().collect())
        .unwrap_or_default();
    let phase = if lines.iter().any(|l| l["phase"] == "posted") {
        "posted"
    } else {
        "pending"
    };
    lines.into_iter().filter(|l| l["phase"] == phase).collect()
}

fn rows_and_totals(document: &Value) -> (Vec<Row>, Vec<Row>) {
    let mut rows = Vec::new();
    let mut totals: Vec<(String, i64, i64)> = Vec::new();
    for line in shown_lines(document) {
        let detail = [text(&line["sku"]), text(&line["party"])]
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let (debit, credit, currency) = if let Some(minor) = line["amount_minor"].as_i64() {
            let currency = text(&line["currency"]);
            let at = match totals.iter().position(|(c, _, _)| *c == currency) {
                Some(at) => at,
                None => {
                    totals.push((currency.clone(), 0, 0));
                    totals.len() - 1
                }
            };
            if minor < 0 {
                totals[at].2 += -minor;
                (String::new(), shown(-minor, &currency), currency)
            } else {
                totals[at].1 += minor;
                (shown(minor, &currency), String::new(), currency)
            }
        } else {
            let quantity = text(&line["quantity"]);
            match quantity.strip_prefix('-') {
                Some(out) => (String::new(), out.to_string(), String::new()),
                None => (quantity, String::new(), String::new()),
            }
        };
        rows.push([
            text(&line["line"]),
            text(&line["account"]),
            text(&line["account_name"]),
            detail,
            debit,
            credit,
            currency,
        ]);
    }
    let totals = totals
        .into_iter()
        .map(|(currency, debit, credit)| {
            [
                "Total".to_string(),
                String::new(),
                String::new(),
                String::new(),
                shown(debit, &currency),
                shown(credit, &currency),
                currency,
            ]
        })
        .collect();
    (rows, totals)
}

/// The voucher's pages.
pub fn layout(
    template: &Template,
    fonts: &Fonts,
    business: &str,
    document: &Value,
) -> Result<Vec<Vec<Line>>, ErrorBody> {
    let (m, size, leading) = (template.margin, template.size, template.leading);
    let right = PAGE_WIDTH - m;
    let number = text(&document["number"]);
    let line = |x: f32, y: f32, size: f32, text: String| Line { x, y, size, text };
    let (rows, totals) = rows_and_totals(document);

    let mut pages: Vec<Vec<Line>> = Vec::new();
    let mut page: Vec<Line> = Vec::new();
    let mut y = PAGE_HEIGHT - m - template.title_size;
    page.push(line(
        m,
        y,
        template.title_size,
        fit(fonts, business, template.title_size, right - m)?,
    ));
    y -= leading * 1.6;
    let heading = 12.0;
    page.push(line(m, y, heading, "Journal voucher".to_string()));
    page.push(line(
        right - fonts.width(&number, heading)?,
        y,
        heading,
        number.clone(),
    ));
    y -= leading * 1.4;
    page.push(line(m, y, size, format!("Day: {}", text(&document["day"]))));
    page.push(line(
        m + 140.0,
        y,
        size,
        format!("Status: {}", text(&document["status"])),
    ));
    let unit = format!("Unit: {}", text(&document["unit"]));
    page.push(line(
        m + 280.0,
        y,
        size,
        fit(fonts, &unit, size, right - m - 280.0)?,
    ));
    let label = "Reason: ";
    let indent = fonts.width(label, size)?;
    for reason in document["reasons"].as_array().into_iter().flatten() {
        for (i, part) in wrap(fonts, &text(reason), size, right - m - indent)?
            .into_iter()
            .enumerate()
        {
            y -= leading;
            if i == 0 {
                page.push(line(m, y, size, format!("{label}{part}")));
            } else {
                page.push(line(m + indent, y, size, part));
            }
        }
    }
    y -= leading * 1.6;

    let head: Row = COLUMNS.map(|c| c.head.to_string());
    let bottom = m + leading;
    let mut placed_head = false;
    let place = |page: &mut Vec<Line>, y: f32, row: &Row| -> Result<(), ErrorBody> {
        for (i, (column, text)) in COLUMNS.iter().zip(row.iter()).enumerate() {
            if text.is_empty() {
                continue;
            }
            // a text may run on over the empty cells to its right, up to the next text or the margin
            let next = (i + 1..COLUMNS.len()).find(|j| !row[*j].is_empty());
            let reach =
                next.map_or(PAGE_WIDTH - template.margin, |j| COLUMNS[j].x - 4.0) - column.x;
            page.push(cell(
                fonts,
                column.x,
                column.width,
                column.fit,
                y,
                size,
                reach,
                text,
            )?);
        }
        Ok(())
    };
    let mut queue: Vec<(&Row, bool)> = rows.iter().map(|r| (r, false)).collect();
    queue.extend(totals.iter().map(|r| (r, true)));
    let totals_count = totals.len() as f32;
    let mut at = 0;
    loop {
        if !placed_head {
            place(&mut page, y, &head)?;
            y -= leading;
            placed_head = true;
        }
        let Some((row, total)) = queue.get(at) else {
            break;
        };
        // the totals stay together, on the last page
        let needed = if *total && (at == 0 || !queue[at - 1].1) {
            totals_count
        } else {
            1.0
        };
        if y - leading * (needed - 1.0) < bottom {
            pages.push(std::mem::take(&mut page));
            y = PAGE_HEIGHT - m - size;
            page.push(line(
                m,
                y,
                size,
                format!("Journal voucher {number}, continued"),
            ));
            y -= leading * 1.6;
            placed_head = false;
            continue;
        }
        if *total && (at == 0 || !queue[at - 1].1) {
            y -= leading * 0.4;
        }
        place(&mut page, y, row)?;
        y -= leading;
        at += 1;
    }
    pages.push(page);
    let count = pages.len();
    for (i, page) in pages.iter_mut().enumerate() {
        page.push(line(
            m,
            m / 2.0,
            8.0,
            format!("{number} · page {} of {count}", i + 1),
        ));
    }
    Ok(pages)
}

/// The voucher as PDF: `status` is `status.get`'s answer (the business's name), `answer` is `document.get`'s. Its ID
/// is the digest of what it shows, so the same document gives the same bytes.
pub fn voucher(fonts: &Fonts, status: &Value, answer: &Value) -> Result<Vec<u8>, ErrorBody> {
    if answer["found"] != true {
        return Err(ErrorBody::new(
            ErrorCode::Invalid,
            "there is no such document in this business",
        ));
    }
    let document = &answer["document"];
    let business = text(&status["business"]["name"]);
    let pages = layout(&Template::default(), fonts, &business, document)?;
    let id = id_of(&json!([business, document]));
    let title = format!("Journal voucher {}", text(&document["number"]));
    super::pdf::write(fonts, &title, &id, &pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exports::read_back::{rows, text_of};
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

    fn status(name: &str) -> Value {
        json!({"business": {"name": name, "time_zone": "Asia/Singapore", "today": "2026-12-12"}})
    }

    fn money(line: i64, account: &str, name: &str, minor: i64) -> Value {
        json!({"phase": "posted", "line": line, "account": account, "account_name": name, "amount_minor": minor,
               "currency": "SGD", "dims": {}})
    }

    fn answer(number: &str, status: &str, reasons: Value, lines: Vec<Value>) -> Value {
        json!({"found": true, "document": {"number": number, "doc_type": "journal", "status": status,
               "effective_at": "2026-12-12 01:00:00+00", "day": "2026-12-12", "unit": "SHOP",
               "history": [{"status": status, "at": "2026-12-12T01:00:00Z"}], "lines": lines, "reasons": reasons}})
    }

    fn sale() -> Value {
        answer(
            "J-000001",
            "posted",
            json!(["Counter sale"]),
            vec![
                money(1, "CASH", "Cash", 12000),
                money(2, "SALES", "Sales", -12000),
            ],
        )
    }

    #[test]
    fn exd_006_the_voucher_reads_back_as_the_document_says() {
        let bytes = voucher(&both(), &status("Bugis Shoes"), &sale()).unwrap();
        assert_eq!(
            text_of(&bytes),
            vec![
                "Bugis Shoes",
                "Journal voucher J-000001",
                "Day: 2026-12-12 Status: posted Unit: SHOP",
                "Reason: Counter sale",
                "Line Account Name Party or SKU Debit Credit Currency",
                "1 CASH Cash 120.00 SGD",
                "2 SALES Sales 120.00 SGD",
                "Total 120.00 120.00 SGD",
                "J-000001 · page 1 of 1",
            ]
        );
    }

    #[test]
    fn a_debit_under_debit_and_a_credit_under_credit() {
        let fonts = both();
        let pages = layout(
            &Template::default(),
            &fonts,
            "Bugis Shoes",
            &sale()["document"],
        )
        .unwrap();
        let page = &pages[0];
        let find = |text: &str| page.iter().find(|line| line.text == text).unwrap();
        let edge = |line: &Line| line.x + fonts.width(&line.text, line.size).unwrap();
        let amount_on = |row: &Line| {
            page.iter()
                .find(|line| line.text == "120.00" && line.y == row.y)
                .unwrap()
        };
        assert!(
            (edge(amount_on(find("CASH"))) - edge(find("Debit"))).abs() < 0.01,
            "CASH's 120.00 under Debit"
        );
        assert!(
            (edge(amount_on(find("SALES"))) - edge(find("Credit"))).abs() < 0.01,
            "SALES's 120.00 under Credit"
        );
    }

    #[test]
    fn a_long_reason_wraps_between_words() {
        let reason = "A reason long enough to need a second line on the voucher, so that the wrapping shows how it reads";
        let mut long = sale();
        long["document"]["reasons"] = json!([reason]);
        let text = text_of(&voucher(&both(), &status("Bugis Shoes"), &long).unwrap());
        let at = text
            .iter()
            .position(|row| row.starts_with("Reason: "))
            .unwrap();
        assert!(!text[at + 1].starts_with("Line "), "two lines: {text:?}");
        assert_eq!(
            format!("{} {}", text[at], text[at + 1]),
            format!("Reason: {reason}"),
            "no word cut in two"
        );
    }

    #[test]
    fn every_reason_in_its_order() {
        let mut held = sale();
        held["document"]["reasons"] = json!(["Held for the customer", "Collected at the counter"]);
        let text = text_of(&voucher(&both(), &status("Bugis Shoes"), &held).unwrap());
        let reasons: Vec<&String> = text
            .iter()
            .filter(|row| row.starts_with("Reason: "))
            .collect();
        assert_eq!(
            reasons,
            vec![
                "Reason: Held for the customer",
                "Reason: Collected at the counter"
            ]
        );
    }

    #[test]
    fn exd_006_the_same_document_gives_the_same_bytes_and_another_other_bytes() {
        let first = voucher(&both(), &status("Bugis Shoes"), &sale()).unwrap();
        assert_eq!(
            first,
            voucher(&both(), &status("Bugis Shoes"), &sale()).unwrap()
        );
        let mut other = sale();
        other["document"]["reasons"] = json!(["Counter sale, again"]);
        assert_ne!(
            first,
            voucher(&both(), &status("Bugis Shoes"), &other).unwrap()
        );
    }

    #[test]
    fn amounts_in_the_currencys_decimals_thousands_apart() {
        assert_eq!(shown(0, "SGD"), "0.00");
        assert_eq!(shown(5, "SGD"), "0.05");
        assert_eq!(shown(123_456_789, "SGD"), "1,234,567.89");
        assert_eq!(shown(-300, "SGD"), "-3.00");
        assert_eq!(shown(1500, "JPY"), "1,500");
        assert_eq!(shown(1_234_567, "KWD"), "1,234.567");
    }

    #[test]
    fn exd_006_the_totals_are_the_lines_sum_for_each_currency() {
        let document = answer(
            "J-000002",
            "posted",
            json!([]),
            vec![
                money(1, "CASH", "Cash", 10000),
                money(2, "BANK", "Bank", 5050),
                money(3, "SALES", "Sales", -15050),
                json!({"phase": "posted", "line": 4, "account": "CASH-USD", "account_name": "Cash USD",
                       "amount_minor": 700, "currency": "USD", "dims": {}}),
                json!({"phase": "posted", "line": 5, "account": "SALES-USD", "account_name": "Sales USD",
                       "amount_minor": -700, "currency": "USD", "dims": {}}),
            ],
        );
        let text = text_of(&voucher(&both(), &status("Bugis Shoes"), &document).unwrap());
        assert!(
            text.contains(&"Total 150.50 150.50 SGD".to_string()),
            "{text:?}"
        );
        assert!(
            text.contains(&"Total 7.00 7.00 USD".to_string()),
            "{text:?}"
        );
        assert!(
            !text.iter().any(|row| row.starts_with("Reason")),
            "no reason, no line for it: {text:?}"
        );
    }

    #[test]
    fn a_party_by_its_code_and_a_quantity_journal_without_money_totals() {
        let mut sold = money(1, "AR", "Customers owe", 5000);
        sold["party"] = json!("C-0001");
        let owed = answer(
            "J-000003",
            "posted",
            json!([]),
            vec![sold, money(2, "SALES", "Sales", -5000)],
        );
        let text = text_of(&voucher(&both(), &status("Bugis Shoes"), &owed).unwrap());
        assert!(
            text.contains(&"1 AR Customers owe C-0001 50.00 SGD".to_string()),
            "{text:?}"
        );

        let moved = answer(
            "J-000004",
            "posted",
            json!([]),
            vec![
                json!({"phase": "posted", "line": 1, "account": "LOC-BUGIS", "account_name": "Bugis floor",
                       "sku": "SHOE-38-BLK", "quantity": "-2", "dims": {}}),
                json!({"phase": "posted", "line": 2, "account": "BND-CUSTOMERS", "account_name": "Customers",
                       "sku": "SHOE-38-BLK", "quantity": "2", "dims": {}}),
            ],
        );
        let text = text_of(&voucher(&both(), &status("Bugis Shoes"), &moved).unwrap());
        assert!(
            text.contains(&"1 LOC-BUGIS Bugis floor SHOE-38-BLK 2".to_string()),
            "{text:?}"
        );
        assert!(
            text.contains(&"2 BND-CUSTOMERS Customers SHOE-38-BLK 2".to_string()),
            "{text:?}"
        );
        assert!(!text.iter().any(|row| row.starts_with("Total")), "{text:?}");
    }

    #[test]
    fn a_posted_hold_shows_its_posted_lines_and_a_pending_one_its_hold() {
        let mut lines = vec![
            money(1, "CASH", "Cash", 9000),
            money(2, "SALES", "Sales", -9000),
        ];
        for line in &mut lines {
            line["phase"] = json!("pending");
        }
        let pending = answer("J-000005", "pending", json!([]), lines.clone());
        let text = text_of(&voucher(&both(), &status("Bugis Shoes"), &pending).unwrap());
        assert!(
            text.contains(&"Day: 2026-12-12 Status: pending Unit: SHOP".to_string()),
            "{text:?}"
        );
        assert!(
            text.contains(&"Total 90.00 90.00 SGD".to_string()),
            "{text:?}"
        );

        lines.extend([
            money(1, "CASH", "Cash", 6000),
            money(2, "SALES", "Sales", -6000),
        ]);
        let posted = answer("J-000005", "posted", json!([]), lines);
        let text = text_of(&voucher(&both(), &status("Bugis Shoes"), &posted).unwrap());
        assert!(
            text.contains(&"Total 60.00 60.00 SGD".to_string()),
            "the posted part only: {text:?}"
        );
        assert_eq!(
            text.iter().filter(|row| row.starts_with("1 CASH")).count(),
            1,
            "{text:?}"
        );
    }

    #[test]
    fn a_long_journal_runs_onto_pages_each_with_the_head_and_its_page() {
        let mut lines = Vec::new();
        for n in 1..=60 {
            lines.push(money(2 * n - 1, &format!("CASH-{n:02}"), "Cash", 100));
            lines.push(money(2 * n, &format!("SALES-{n:02}"), "Sales", -100));
        }
        let bytes = voucher(
            &both(),
            &status("Bugis Shoes"),
            &answer("J-000006", "posted", json!([]), lines),
        )
        .unwrap();
        let pages = rows(&bytes);
        assert!(
            pages.len() >= 3,
            "120 lines take more than two pages: {}",
            pages.len()
        );
        let count = pages.len();
        for (i, page) in pages.iter().enumerate() {
            assert!(
                page.contains(&"Line Account Name Party or SKU Debit Credit Currency".to_string()),
                "page {i}"
            );
            assert_eq!(
                page.last().unwrap(),
                &format!("J-000006 · page {} of {count}", i + 1)
            );
        }
        let all: Vec<String> = pages.concat();
        for n in 1..=120 {
            assert_eq!(
                all.iter()
                    .filter(|row| row.starts_with(&format!("{n} ")))
                    .count(),
                1,
                "line {n} once"
            );
        }
        assert!(
            pages
                .last()
                .unwrap()
                .contains(&"Total 60.00 60.00 SGD".to_string())
        );
        assert!(
            !pages[0].iter().any(|row| row.starts_with("Total")),
            "the totals on the last page only"
        );
    }

    #[test]
    fn a_text_too_long_for_its_column_is_cut() {
        let long = "An account name that goes on and on well past its column";
        let document = answer(
            "J-000007",
            "posted",
            json!([]),
            vec![
                money(1, "CASH", long, 100),
                money(2, "SALES", "Sales", -100),
            ],
        );
        let fonts = both();
        let template = Template::default();
        let pages = layout(&template, &fonts, "Bugis Shoes", &document["document"]).unwrap();
        let cut = pages[0]
            .iter()
            .find(|line| line.text.starts_with("An account"))
            .unwrap();
        assert!(
            cut.text.ends_with("...") && cut.text.len() < long.len(),
            "{}",
            cut.text
        );
        let amount = pages[0]
            .iter()
            .find(|line| line.text == "1.00" && line.y == cut.y)
            .unwrap();
        assert!(
            cut.x + fonts.width(&cut.text, cut.size).unwrap() < amount.x,
            "the name stops before the amounts"
        );
    }

    #[test]
    fn a_key_too_long_for_its_column_is_set_smaller_never_cut() {
        let code = "RECEIVABLE-FROM-MARKETPLACE-PAYOUTS";
        let document = answer(
            "J-000009",
            "posted",
            json!([]),
            vec![
                money(1, code, "Payouts", 100),
                money(2, "SALES", "Sales", -100),
            ],
        );
        let fonts = both();
        let pages = layout(
            &Template::default(),
            &fonts,
            "Bugis Shoes",
            &document["document"],
        )
        .unwrap();
        let key = pages[0]
            .iter()
            .find(|line| line.text == code)
            .expect("the code whole");
        let name = pages[0]
            .iter()
            .find(|line| line.text == "Payouts" && line.y == key.y)
            .unwrap();
        assert!(
            key.size < Template::default().size,
            "set smaller: {}",
            key.size
        );
        assert!(
            key.x + fonts.width(&key.text, key.size).unwrap() < name.x,
            "and it stops before the name"
        );
    }

    #[test]
    fn exd_012_chinese_reads_back_and_without_its_font_is_refused() {
        let document = answer(
            "J-000008",
            "posted",
            json!(["陈大文的订金"]),
            vec![
                money(1, "CASH", "Cash", 2000),
                money(2, "DEP", "订金", -2000),
            ],
        );
        let text = text_of(&voucher(&both(), &status("Bugis Shoes"), &document).unwrap());
        assert!(
            text.contains(&"Reason: 陈大文的订金".to_string()),
            "{text:?}"
        );
        assert!(
            text.contains(&"2 DEP 订金 20.00 SGD".to_string()),
            "{text:?}"
        );
        let latin = Fonts::new(vec![font("LedgerTestSans-Regular.ttf")]).unwrap();
        let refused = voucher(&latin, &status("Bugis Shoes"), &document).unwrap_err();
        assert_eq!(refused.code, ErrorCode::Error);
        assert!(
            refused.message.contains("needs a font for Chinese"),
            "{}",
            refused.message
        );
    }

    #[test]
    fn no_document_no_voucher() {
        let refused =
            voucher(&both(), &status("Bugis Shoes"), &json!({"found": false})).unwrap_err();
        assert_eq!(refused.code, ErrorCode::Invalid);
    }
}
