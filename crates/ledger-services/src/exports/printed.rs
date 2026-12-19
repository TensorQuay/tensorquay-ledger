//! A document by its template (milestone M8, task 3; design `m8-shop-track.md`, section 20.2.4): the generic layout,
//! beside the voucher and the report page. The gate chose the template and drew the document by it as text
//! (`ledger_control::templates::text`); here the text is set on A4 with M7's geometry: the title large, each line
//! wrapped to the margins, a new page when one is full, every page ending with the number and the page.

use super::layout::{Template, fit, id_of, text, wrap};
use super::pdf::{Fonts, Line, PAGE_HEIGHT, PAGE_WIDTH};
use ledger_api::ErrorBody;
use serde_json::{Value, json};

/// The pages of a document's text: its first line is the title.
pub fn layout(
    template: &Template,
    fonts: &Fonts,
    number: &str,
    drawn: &str,
) -> Result<Vec<Vec<Line>>, ErrorBody> {
    let (m, size, leading) = (template.margin, template.size, template.leading);
    let width = PAGE_WIDTH - 2.0 * m;
    let bottom = m + leading;
    let line = |x: f32, y: f32, size: f32, text: String| Line { x, y, size, text };
    let mut lines = drawn.lines();
    let mut pages: Vec<Vec<Line>> = Vec::new();
    let mut page: Vec<Line> = Vec::new();
    let mut y = PAGE_HEIGHT - m - template.title_size;
    if let Some(title) = lines.next() {
        page.push(line(
            m,
            y,
            template.title_size,
            fit(fonts, title, template.title_size, width)?,
        ));
    }
    y -= leading * 1.6;
    for written in lines {
        let parts = if written.is_empty() {
            vec![String::new()]
        } else {
            wrap(fonts, written, size, width)?
        };
        for part in parts {
            if y < bottom {
                pages.push(std::mem::take(&mut page));
                y = PAGE_HEIGHT - m - size;
                page.push(line(m, y, size, format!("{number}, continued")));
                y -= leading * 1.6;
            }
            if !part.is_empty() {
                page.push(line(m, y, size, part));
            }
            y -= leading;
        }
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

/// The document as PDF, from `document.render`'s answer when the gate chose a template for it. Its ID is the digest
/// of what it shows, so the same document gives the same bytes.
pub fn printed(fonts: &Fonts, answer: &Value) -> Result<Vec<u8>, ErrorBody> {
    let number = text(&answer["document"]["number"]);
    let drawn = text(&answer["text"]);
    let pages = layout(&Template::default(), fonts, &number, &drawn)?;
    let id = id_of(&json!([answer["template"]["code"], drawn]));
    let title = format!("{} {number}", text(&answer["template"]["title"]));
    super::pdf::write(fonts, &title, &id, &pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exports::read_back::text_of;
    use serde_json::json;

    fn fonts() -> Fonts {
        let path = format!(
            "{}/tests/fixtures/fonts/LedgerTestSans-Regular.ttf",
            env!("CARGO_MANIFEST_DIR")
        );
        Fonts::new(vec![(
            "LedgerTestSans-Regular.ttf".to_string(),
            std::fs::read(path).unwrap(),
        )])
        .unwrap()
    }

    /// The page of a templated document (task 3): the template's title, its header, its columns' heads and a row of
    /// each line, its totals and its text, in the template's order; the number and the page at its foot.
    #[test]
    fn a_templated_document_prints_its_title_and_columns() {
        let template = json!({"code": "receipt", "title": "Goods received", "header": ["number", "date"],
                              "columns": ["description", "quantity", "line_total"], "totals": ["total"],
                              "text": ["Checked on arrival."]});
        let trade = json!({"number": "GR-000001", "doc_type": "stock_receipt", "day": "2027-01-05",
                           "currency": "SGD", "total_minor": 1090, "tax_minor": 90,
                           "lines": [{"description": "Shoe 38", "quantity": "1.0000", "total_minor": 1090}]});
        let answer = json!({"found": true, "document": {"number": "GR-000001"}, "template": template,
                            "text": ledger_control::templates::text(&template, &trade)});
        let bytes = printed(&fonts(), &answer).unwrap();
        assert_eq!(
            text_of(&bytes),
            vec![
                "Goods received",
                "Number: GR-000001",
                "Date: 2027-01-05",
                "Description | Qty | Total",
                "Shoe 38 | 1 | 10.90",
                "Total: 10.90",
                "Checked on arrival.",
                "GR-000001 · page 1 of 1",
            ]
        );
    }
}
