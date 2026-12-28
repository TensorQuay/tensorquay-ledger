//! A document by its template (milestone M8, tasks 3 and 7b; design `m8-shop-track.md`, sections 20.2.4 and 28.4): the
//! paper a customer gets, beside the voucher and the report page. The gate chose the template; what the document says is
//! drawn once for text and page (`ledger_control::templates::drawn`), and set here on A4 as an invoice is read: the
//! seller at the top left, the title, the number and the dates at the right, the customer under the seller, the lines
//! in a ruled table with the numbers under each other, the totals under the amounts, the one to pay in a larger size.

use super::layout::{Fit, Template, cell, fit, id_of, text, wrap};
use super::pdf::{Fonts, Line, PAGE_HEIGHT, PAGE_WIDTH, Page, Rule, write_ruled};
use ledger_api::ErrorBody;
use ledger_control::templates::{Drawn, Field, drawn};
use serde_json::{Value, json};

/// The space between two columns.
const GAP: f32 = 12.0;
/// The seller's name, the total to pay, and the word over a document that no longer stands.
const NAME: f32 = 12.0;
const TO_PAY: f32 = 13.0;
const MARK: f32 = 28.0;
/// The narrowest the column that wraps gets before the others are set smaller, and the most lines one text takes.
const NARROWEST: f32 = 130.0;
const MOST_LINES: usize = 6;
const THIN: f32 = 0.5;

/// Where a field of the header stands: the seller's under its name, the customer's under that, the document's own at the
/// right.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Seller,
    Customer,
    Document,
}

fn place(name: &str) -> Place {
    if name.starts_with("business_") {
        Place::Seller
    } else if name.starts_with("customer") {
        Place::Customer
    } else {
        Place::Document
    }
}

/// A text in lines no wider than `width`: at least one, at most `MOST_LINES`, the last then ending in "...".
fn wrapped(fonts: &Fonts, text: &str, size: f32, width: f32) -> Result<Vec<String>, ErrorBody> {
    let mut lines = wrap(fonts, text, size, width)?;
    if lines.len() > MOST_LINES {
        let rest = lines.split_off(MOST_LINES - 1).join(" ");
        lines.push(fit(fonts, &rest, size, width)?);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    Ok(lines)
}

/// A field of the seller or the customer in its lines. Their names and addresses are whole, however long: a paper may be asked for them.
fn party_lines(
    fonts: &Fonts,
    name: &str,
    words: &str,
    size: f32,
    width: f32,
) -> Result<Vec<String>, ErrorBody> {
    match name {
        "business_name" | "business_address" | "customer" | "customer_address" => {
            wrap(fonts, words, size, width)
        }
        _ => wrapped(fonts, words, size, width),
    }
}

/// The pages as they fill: where the next text goes, and the ones that are full.
struct Sheet<'a> {
    fonts: &'a Fonts,
    template: &'a Template,
    number: &'a str,
    done: Vec<Page>,
    page: Page,
    y: f32,
}

impl Sheet<'_> {
    fn left(&self) -> f32 {
        self.template.margin
    }

    fn right(&self) -> f32 {
        PAGE_WIDTH - self.template.margin
    }

    fn put(&mut self, x: f32, y: f32, size: f32, text: String) {
        if !text.is_empty() {
            self.page.lines.push(Line { x, y, size, text });
        }
    }

    /// A text that ends at `right`, set smaller when it is wider than `width`.
    fn put_right(
        &mut self,
        right: f32,
        width: f32,
        y: f32,
        size: f32,
        text: &str,
    ) -> Result<(), ErrorBody> {
        if !text.is_empty() {
            let line = cell(
                self.fonts,
                right - width,
                width,
                Fit::Right,
                y,
                size,
                width,
                text,
            )?;
            self.page.lines.push(line);
        }
        Ok(())
    }

    fn rule(&mut self, from: f32, to: f32, y: f32) {
        self.page.rules.push(Rule {
            from,
            to,
            y,
            width: THIN,
        });
    }

    /// Whether this much more fits above the foot.
    fn fits(&self, height: f32) -> bool {
        self.y - height >= self.template.margin + self.template.leading
    }

    /// The next page, which says whose it is.
    fn turn(&mut self) {
        self.done.push(std::mem::take(&mut self.page));
        self.y = PAGE_HEIGHT - self.template.margin - self.template.size;
        let said = format!("{}, continued", self.number);
        self.put(self.left(), self.y, self.template.size, said);
        self.y -= self.template.leading * 1.8;
    }
}

/// The columns of the lines: where each starts and how wide it is.
struct Columns {
    at: Vec<(f32, f32)>,
    /// The one that wraps: the description, else the first.
    wraps: usize,
}

/// Each column as wide as its widest text; the one that wraps takes what is left. When that leaves it too little, the
/// others are narrowed together and their texts set smaller.
fn columns_of(sheet: &Sheet<'_>, drawn: &Drawn) -> Result<Columns, ErrorBody> {
    let size = sheet.template.size;
    let wraps = drawn
        .columns
        .iter()
        .position(|column| column.name == "description")
        .unwrap_or(0);
    let mut widths = Vec::with_capacity(drawn.columns.len());
    for (i, column) in drawn.columns.iter().enumerate() {
        let mut widest = sheet.fonts.width(&column.label, size)?;
        for row in &drawn.rows {
            widest = widest.max(sheet.fonts.width(&row[i], size)?);
        }
        widths.push(widest);
    }
    let room = sheet.right() - sheet.left() - GAP * widths.len().saturating_sub(1) as f32;
    let others = widths.iter().sum::<f32>() - widths[wraps];
    if room - others < NARROWEST {
        let scale = (room - NARROWEST) / others;
        widths.iter_mut().for_each(|width| *width *= scale);
        widths[wraps] = NARROWEST;
    } else {
        widths[wraps] = room - others;
    }
    let mut x = sheet.left();
    let at = widths
        .into_iter()
        .map(|width| {
            let start = x;
            x += width + GAP;
            (start, width)
        })
        .collect();
    Ok(Columns { at, wraps })
}

/// One row of the table at the sheet's height: the wrapped column in its lines, every other text on the first.
fn row(
    sheet: &mut Sheet<'_>,
    drawn: &Drawn,
    columns: &Columns,
    texts: &[String],
    parts: &[String],
) -> Result<(), ErrorBody> {
    let (size, leading, y) = (sheet.template.size, sheet.template.leading, sheet.y);
    for (i, text) in texts.iter().enumerate() {
        let (x, width) = columns.at[i];
        if i == columns.wraps {
            for (n, part) in parts.iter().enumerate() {
                sheet.put(x, y - leading * n as f32, size, part.clone());
            }
        } else if drawn.columns[i].number {
            sheet.put_right(x + width, width, y, size, text)?;
        } else if !text.is_empty() {
            let line = cell(sheet.fonts, x, width, Fit::Smaller, y, size, width, text)?;
            sheet.page.lines.push(line);
        }
    }
    sheet.y -= leading * parts.len() as f32;
    Ok(())
}

/// The table's heads, a rule under them.
fn heads(sheet: &mut Sheet<'_>, drawn: &Drawn, columns: &Columns) -> Result<(), ErrorBody> {
    let labels: Vec<String> = drawn.columns.iter().map(|c| c.label.clone()).collect();
    let parts = [labels[columns.wraps].clone()];
    row(sheet, drawn, columns, &labels, &parts)?;
    let y = sheet.y + sheet.template.leading * 0.6;
    sheet.rule(sheet.left(), sheet.right(), y);
    sheet.y -= sheet.template.leading * 0.4;
    Ok(())
}

/// The height the totals take, with the rule above them.
fn totals_height(template: &Template, totals: &[Field]) -> f32 {
    template.leading * (1.0 + totals.len() as f32) + (TO_PAY - template.size)
}

/// The totals, each amount under the amounts of the lines, its label before it; `total` in the larger size.
fn put_totals(sheet: &mut Sheet<'_>, totals: &[Field]) -> Result<(), ErrorBody> {
    let right = sheet.right();
    let mut widest = 0.0_f32;
    for field in totals {
        widest = widest.max(sheet.fonts.width(&field.value, TO_PAY)?);
    }
    let labels_end = right - widest - GAP;
    for field in totals {
        let size = if field.name == "total" {
            sheet.y -= TO_PAY - sheet.template.size;
            TO_PAY
        } else {
            sheet.template.size
        };
        let y = sheet.y;
        sheet.put_right(labels_end, labels_end - sheet.left(), y, size, &field.label)?;
        sheet.put_right(right, widest, y, size, &field.value)?;
        sheet.y -= sheet.template.leading;
    }
    Ok(())
}

/// The seller and the customer at the left, the title and the document's own fields at the right.
fn put_header(sheet: &mut Sheet<'_>, drawn: &Drawn) -> Result<(), ErrorBody> {
    let (size, leading) = (sheet.template.size, sheet.template.leading);
    let (left, right) = (sheet.left(), sheet.right());
    let half = (right - left - GAP) / 2.0;
    let top = PAGE_HEIGHT - sheet.template.margin - sheet.template.title_size;
    let of = |wanted: Place| {
        drawn
            .header
            .iter()
            .filter(move |field| place(&field.name) == wanted)
    };
    let mut y = top;
    for field in of(Place::Seller) {
        let (words, size) = if field.name == "business_name" {
            (field.value.clone(), NAME)
        } else if field.name == "business_address" {
            // it stands under the name, and says itself
            (field.value.clone(), size)
        } else {
            (format!("{}: {}", field.label, field.value), size)
        };
        for part in party_lines(sheet.fonts, &field.name, &words, size, half)? {
            sheet.put(left, y, size, part);
            y -= leading;
        }
    }
    let mut customer = of(Place::Customer).peekable();
    if customer.peek().is_some() {
        y -= leading * 0.8;
    }
    for field in customer {
        let words = format!("{}: {}", field.label, field.value);
        for part in party_lines(sheet.fonts, &field.name, &words, size, half)? {
            sheet.put(left, y, size, part);
            y -= leading;
        }
    }
    let mut at = top;
    sheet.put_right(right, half, at, sheet.template.title_size, &drawn.title)?;
    at -= leading * 1.4;
    for field in of(Place::Document) {
        let words = format!("{}: {}", field.label, field.value);
        sheet.put_right(right, half, at, size, &words)?;
        at -= leading;
    }
    sheet.y = y.min(at) - leading;
    if let Some(mark) = &drawn.mark {
        sheet.y -= MARK - size;
        let line = cell(
            sheet.fonts,
            left,
            right - left,
            Fit::Smaller,
            sheet.y,
            MARK,
            right - left,
            mark,
        )?;
        sheet.page.lines.push(line);
        sheet.y -= leading * 1.6;
    }
    Ok(())
}

/// An amount with its thousands apart, as a person writes it: 1452.56 is 1,452.56. The text form keeps it as it is.
fn apart(amount: &str) -> String {
    let (sign, digits) = match amount.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", amount),
    };
    let (whole, places) = digits.split_at(digits.find('.').unwrap_or(digits.len()));
    let mut out = sign.to_string();
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out + places
}

/// The document as the page says it: every amount with its thousands apart.
fn as_read(drawn: &Drawn) -> Drawn {
    let mut read = drawn.clone();
    for row in &mut read.rows {
        for (text, column) in row.iter_mut().zip(&drawn.columns) {
            if column.amount {
                *text = apart(text);
            }
        }
    }
    for field in read
        .totals
        .iter_mut()
        .chain(read.notes.iter_mut().flatten())
    {
        field.value = apart(&field.value);
    }
    read
}

/// The pages of a drawn document.
pub fn layout(
    template: &Template,
    fonts: &Fonts,
    number: &str,
    drawn: &Drawn,
) -> Result<Vec<Page>, ErrorBody> {
    let drawn = &as_read(drawn);
    let mut sheet = Sheet {
        fonts,
        template,
        number,
        done: Vec::new(),
        page: Page::default(),
        y: 0.0,
    };
    put_header(&mut sheet, drawn)?;
    let (size, leading) = (template.size, template.leading);
    // the closing words stay with the totals, unless they are long: then they run on
    let mut closing = Vec::new();
    for written in &drawn.text {
        closing.extend(wrap(fonts, written, size, sheet.right() - sheet.left())?);
    }
    let mut ending = totals_height(template, &drawn.totals);
    if !closing.is_empty() && closing.len() <= MOST_LINES {
        ending += leading * (closing.len() + 1) as f32;
    }
    if !drawn.columns.is_empty() {
        let columns = columns_of(&sheet, drawn)?;
        heads(&mut sheet, drawn, &columns)?;
        for (n, (texts, note)) in drawn.rows.iter().zip(&drawn.notes).enumerate() {
            let mut parts = wrapped(
                fonts,
                &texts[columns.wraps],
                size,
                columns.at[columns.wraps].1,
            )?;
            parts.extend(
                note.iter()
                    .map(|note| format!("{} {}", note.label, note.value)),
            );
            // the last line and what follows it stay together: a total never stands on a page alone
            let mut needed = leading * parts.len() as f32;
            if n + 1 == drawn.rows.len() {
                needed += ending;
            }
            if !sheet.fits(needed) {
                sheet.turn();
                heads(&mut sheet, drawn, &columns)?;
            }
            row(&mut sheet, drawn, &columns, texts, &parts)?;
        }
        let y = sheet.y + leading * 0.6;
        sheet.rule(sheet.left(), sheet.right(), y);
        sheet.y -= leading * 0.6;
    }
    put_totals(&mut sheet, &drawn.totals)?;
    if !closing.is_empty() {
        sheet.y -= leading;
    }
    for part in closing {
        if !sheet.fits(leading) {
            sheet.turn();
        }
        sheet.put(sheet.left(), sheet.y, size, part);
        sheet.y -= leading;
    }
    let mut pages = sheet.done;
    pages.push(sheet.page);
    let count = pages.len();
    for (i, page) in pages.iter_mut().enumerate() {
        page.lines.push(Line {
            x: template.margin,
            y: template.margin / 2.0,
            size: 8.0,
            text: format!("{number} · page {} of {count}", i + 1),
        });
    }
    Ok(pages)
}

/// The document as PDF, from `document.render`'s answer when the gate chose a template for it. Its ID is the digest
/// of what it shows, so the same document gives the same bytes.
pub fn printed(fonts: &Fonts, answer: &Value) -> Result<Vec<u8>, ErrorBody> {
    let number = text(&answer["document"]["number"]);
    let shown = drawn(&answer["template"], &answer["trade"]);
    let pages = layout(&Template::default(), fonts, &number, &shown)?;
    let id = id_of(&json!([answer["template"]["code"], answer["text"]]));
    let title = format!("{} {number}", shown.title);
    write_ruled(fonts, &title, &id, &pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exports::read_back::{rows, text_of};
    use ledger_control::templates;

    fn font(file: &str) -> (String, Vec<u8>) {
        let path = format!("{}/tests/fixtures/fonts/{file}", env!("CARGO_MANIFEST_DIR"));
        (file.to_string(), std::fs::read(path).unwrap())
    }

    fn fonts() -> Fonts {
        Fonts::new(vec![
            font("LedgerTestSans-Regular.ttf"),
            font("LedgerTestCJK-Regular.otf"),
        ])
        .unwrap()
    }

    fn answer(template: &Value, trade: &Value) -> Value {
        json!({"found": true, "document": {"number": trade["number"]}, "template": template, "trade": trade,
               "text": templates::text(template, trade)})
    }

    /// The Sales pack's invoice, of these lines.
    fn invoice(lines: Vec<Value>) -> (Value, Value) {
        let total: i64 = lines
            .iter()
            .map(|l| l["total_minor"].as_i64().unwrap())
            .sum();
        (
            json!({"code": "invoice", "title": "Invoice",
                   "header": ["business_name", "number", "date", "sales.due_on", "customer"],
                   "columns": ["description", "sku", "quantity", "unit_price", "line_total"],
                   "totals": ["discount", "total", "tax_included"], "text": ["Thank you."]}),
            json!({"number": "I-000012", "doc_type": "invoice", "status": "issued", "day": "2027-01-05", "currency": "SGD",
                   "business_name": "Bugis Shoes", "customer": "Amy Tan",
                   "printed": {"sales.due_on": {"label": "Due", "value": "2027-02-04"}},
                   "total_minor": total, "tax_minor": 0, "lines": lines}),
        )
    }

    fn sold(what: &str, quantity: i64, each: i64) -> Value {
        json!({"description": what, "sku": "SHOE-38", "quantity": format!("{quantity}.0000"),
               "unit_price_minor": each, "total_minor": quantity * each, "discount_minor": 0,
               "order_discount_minor": 0})
    }

    fn laid(template: &Value, trade: &Value) -> Vec<Page> {
        let shown = templates::drawn(template, trade);
        layout(&Template::default(), &fonts(), "I-000012", &shown).unwrap()
    }

    /// The page of a templated document (task 3): the template's title, its header, its columns' heads and a row of
    /// each line, its totals and its text; the number and the page at its foot.
    #[test]
    fn a_templated_document_prints_its_title_and_columns() {
        let template = json!({"code": "receipt", "title": "Goods received", "header": ["number", "date"],
                              "columns": ["description", "quantity", "line_total"], "totals": ["total"],
                              "text": ["Checked on arrival."]});
        let trade = json!({"number": "GR-000001", "doc_type": "stock_receipt", "day": "2027-01-05",
                           "currency": "SGD", "total_minor": 1090, "tax_minor": 90,
                           "lines": [{"description": "Shoe 38", "quantity": "1.0000", "total_minor": 1090}]});
        let bytes = printed(&fonts(), &answer(&template, &trade)).unwrap();
        assert_eq!(
            text_of(&bytes),
            vec![
                "Goods received",
                "Number: GR-000001",
                "Date: 2027-01-05",
                "Description Qty Total",
                "Shoe 38 1 10.90",
                "Total, SGD 10.90",
                "Checked on arrival.",
                "GR-000001 · page 1 of 1",
            ]
        );
    }

    /// Read from the top as a person reads it, each amount under the amounts, the total the largest of them.
    #[test]
    fn the_page_reads_as_an_invoice() {
        let (template, trade) = invoice(vec![
            sold("Shoe, 38, black", 2, 10_900),
            sold("Bag", 1, 123_456),
        ]);
        let bytes = printed(&fonts(), &answer(&template, &trade)).unwrap();
        assert_eq!(
            text_of(&bytes),
            vec![
                "Bugis Shoes Invoice",
                "Number: I-000012",
                "Customer: Amy Tan",
                "Date: 2027-01-05",
                "Due: 2027-02-04",
                "Description SKU Qty Unit price Total",
                "Shoe, 38, black SHOE-38 2 109.00 218.00",
                "Bag SHOE-38 1 1,234.56 1,234.56",
                "Total, SGD 1,452.56",
                "Thank you.",
                "I-000012 · page 1 of 1",
            ]
        );
        let fonts = fonts();
        let page = &laid(&template, &trade)[0];
        let edge = |line: &Line| line.x + fonts.width(&line.text, line.size).unwrap();
        let right = PAGE_WIDTH - Template::default().margin;
        for amount in ["218.00", "1,452.56"] {
            let line = page.lines.iter().find(|l| l.text == amount).unwrap();
            assert!(
                (edge(line) - right).abs() < 0.01,
                "{amount} ends at {}",
                edge(line)
            );
        }
        let (seller, title) = (
            &page.lines[0],
            page.lines.iter().find(|l| l.text == "Invoice").unwrap(),
        );
        assert_eq!(seller.text, "Bugis Shoes");
        assert!(seller.x < title.x && (edge(title) - right).abs() < 0.01);
        let to_pay = page.lines.iter().find(|l| l.text == "1,452.56").unwrap();
        assert!(to_pay.size > Template::default().size);
        assert_eq!(page.rules.len(), 2, "under the heads and under the lines");
        // no two texts of one height run into each other
        for one in &page.lines {
            for other in page
                .lines
                .iter()
                .filter(|other| other.y == one.y && other.x > one.x)
            {
                assert!(edge(one) <= other.x, "{one:?} and {other:?}");
            }
        }
    }

    /// Forty lines, some with long names: every page has the heads, no line is lost, and the totals stand with the last
    /// line.
    #[test]
    fn long_names_and_forty_lines() {
        let long = "A hand-made shoe of soft leather with a wooden heel, brown laces and a second pair of laces";
        for count in 25..=65 {
            let lines = (0..count)
                .map(|n| {
                    sold(
                        &if n % 7 == 0 {
                            format!("{long} {n}")
                        } else {
                            format!("Shoe {n}")
                        },
                        1,
                        100,
                    )
                })
                .collect();
            let (template, trade) = invoice(lines);
            let pages = rows(&printed(&fonts(), &answer(&template, &trade)).unwrap());
            let all = pages.concat();
            assert_eq!(
                all.iter()
                    .filter(|row| row.ends_with("1 1.00 1.00"))
                    .count(),
                count
            );
            assert!(!all.iter().any(|row| row.contains("...")), "nothing cut");
            for (n, page) in pages.iter().enumerate() {
                assert!(
                    page.iter().any(|row| row.starts_with("Description SKU")),
                    "{count}: page {n}: {page:?}"
                );
            }
            let last = pages.last().unwrap();
            assert!(last.iter().any(|row| row.starts_with("Total, SGD ")));
            assert!(
                last.iter().any(|row| row.ends_with("1 1.00 1.00")),
                "{count}: the totals stand alone: {last:?}"
            );
            let foot = laid(&template, &trade);
            for line in foot.iter().flat_map(|page| &page.lines) {
                assert!(
                    line.y >= Template::default().margin / 2.0,
                    "{count}: off the page: {line:?}"
                );
            }
        }
    }

    /// Wide columns leave the description its room: they are set smaller, never into each other.
    #[test]
    fn a_long_sku_leaves_the_description_its_room() {
        let mut line = sold("Shoe", 1, 999_999_999_999);
        line["sku"] = json!("S".repeat(64));
        let (template, trade) = invoice(vec![line]);
        let fonts = fonts();
        let page = &laid(&template, &trade)[0];
        let sku = page
            .lines
            .iter()
            .find(|l| l.text.starts_with("SSS"))
            .unwrap();
        assert_eq!(sku.text.len(), 64, "a key is never cut");
        assert!(sku.size < Template::default().size);
        for one in &page.lines {
            for other in page
                .lines
                .iter()
                .filter(|other| other.y == one.y && other.x > one.x)
            {
                let end = one.x + fonts.width(&one.text, one.size).unwrap();
                assert!(end <= other.x + 0.01, "{one:?} and {other:?}");
            }
        }
    }

    #[test]
    fn thousands_stand_apart_on_the_page_only() {
        for (plain, read) in [
            ("0.05", "0.05"),
            ("999.99", "999.99"),
            ("1000.00", "1,000.00"),
            ("-123456.78", "-123,456.78"),
            ("1234567.00", "1,234,567.00"),
            ("", ""),
        ] {
            assert_eq!(apart(plain), read);
        }
        let (template, trade) = invoice(vec![sold("Bag", 1500, 100)]);
        assert!(
            templates::text(&template, &trade).contains("Bag | SHOE-38 | 1500 | 1.00 | 1500.00")
        );
        let page = &laid(&template, &trade)[0];
        let there = |text: &str| page.lines.iter().any(|line| line.text == text);
        assert!(
            there("1,500.00") && there("1500"),
            "a quantity is no amount"
        );
    }

    #[test]
    fn a_voided_invoice_says_so_on_its_page() {
        let (template, mut trade) = invoice(vec![sold("Shoe", 1, 100)]);
        trade["status"] = json!("voided");
        trade["status_day"] = json!("2027-01-14");
        let page = &laid(&template, &trade)[0];
        let mark = page
            .lines
            .iter()
            .find(|l| l.text == "VOID 2027-01-14")
            .unwrap();
        assert!(mark.size > 20.0, "{mark:?}");
    }

    /// A Chinese name prints; without a font for it the paper is refused, never drawn as boxes.
    #[test]
    fn a_name_the_fonts_cannot_show_refuses_the_paper() {
        let (template, mut trade) = invoice(vec![sold("订金", 1, 100)]);
        trade["customer"] = json!("陈大文");
        let answer = answer(&template, &trade);
        assert!(
            text_of(&printed(&fonts(), &answer).unwrap()).contains(&"Customer: 陈大文".to_string())
        );
        let latin = Fonts::new(vec![font("LedgerTestSans-Regular.ttf")]).unwrap();
        let refused = printed(&latin, &answer).unwrap_err();
        assert!(
            refused.message.contains("needs a font for Chinese"),
            "{}",
            refused.message
        );
    }
}
