//! CSV as a person's spreadsheet opens it (milestone M7, task 8a; design `m7-shared-services.md`, "Task 8 in detail"):
//! RFC 4180, each line ended by CR LF, UTF-8 without a byte-order mark, and the formula guard on text
//! (`ledger_api::file`, shared with the import). Written here, in one function: no crate.

/// One cell. Text may be guarded; a number is written as it is, so a negative amount stays a number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    Text(String),
    Number(String),
}

impl Cell {
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }

    pub fn number(value: impl Into<String>) -> Self {
        Self::Number(value.into())
    }
}

/// A file: the header row, then each row in order.
pub fn write(headers: &[&str], rows: &[Vec<Cell>]) -> Vec<u8> {
    let mut out = String::new();
    line(&mut out, headers.iter().map(|header| Cell::text(*header)));
    for row in rows {
        line(&mut out, row.iter().cloned());
    }
    out.into_bytes()
}

fn line(out: &mut String, cells: impl Iterator<Item = Cell>) {
    for (n, cell) in cells.enumerate() {
        if n > 0 {
            out.push(',');
        }
        out.push_str(&field(&cell));
    }
    out.push_str("\r\n");
}

/// One field as written: guarded when it is text that begins as a formula would; quoted, its quotes doubled, when it
/// holds a comma, a quote or a line break.
pub fn field(cell: &Cell) -> String {
    let text = match cell {
        Cell::Text(text) => ledger_api::file::guarded(text).into_owned(),
        Cell::Number(text) => text.clone(),
    };
    if text.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_api::file::{FORMULA_STARTS, unguarded};

    #[test]
    fn exd_004_a_field_with_a_comma_a_quote_or_a_line_break_is_quoted() {
        assert_eq!(field(&Cell::text("Tan, Ah Kow")), "\"Tan, Ah Kow\"");
        assert_eq!(
            field(&Cell::text("the \"big\" one")),
            "\"the \"\"big\"\" one\""
        );
        assert_eq!(field(&Cell::text("two\nlines")), "\"two\nlines\"");
        assert_eq!(field(&Cell::text("two\r\nlines")), "\"two\r\nlines\"");
        assert_eq!(field(&Cell::text("plain")), "plain");
        assert_eq!(field(&Cell::text("")), "");
    }

    #[test]
    fn exd_004_text_that_starts_as_a_formula_is_guarded() {
        for start in FORMULA_STARTS {
            let name = format!("{start}SUM(A1)");
            let written = field(&Cell::text(name.clone()));
            assert!(
                written.trim_matches('"').starts_with('\''),
                "{start:?}: {written}"
            );
        }
        assert_eq!(
            field(&Cell::text("=HYPERLINK(\"x\")")),
            "\"'=HYPERLINK(\"\"x\"\")\""
        );
        // only the start counts
        assert_eq!(field(&Cell::text("A=B")), "A=B");
    }

    #[test]
    fn exd_004_a_number_is_never_guarded() {
        assert_eq!(field(&Cell::number("-12.50")), "-12.50");
        assert_eq!(field(&Cell::number("+3")), "+3");
    }

    #[test]
    fn exd_004_the_guard_comes_off_and_nothing_else() {
        for start in FORMULA_STARTS {
            let name = format!("{start}SUM(A1)");
            let written = field(&Cell::text(name.clone()));
            let read = written
                .strip_prefix('"')
                .and_then(|w| w.strip_suffix('"'))
                .unwrap_or(&written);
            assert_eq!(unguarded(read), name);
        }
        assert_eq!(unguarded("'plain"), "'plain");
        assert_eq!(unguarded("plain"), "plain");
        assert_eq!(unguarded("'"), "'");
    }

    #[test]
    fn a_file_is_crlf_utf8_and_has_no_byte_order_mark() {
        let bytes = write(
            &["code", "name"],
            &[
                vec![Cell::text("C-1"), Cell::text("陈大文")],
                vec![Cell::text("C-2"), Cell::text("")],
            ],
        );
        assert!(!bytes.starts_with(&[0xef, 0xbb, 0xbf]));
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(text, "code,name\r\nC-1,陈大文\r\nC-2,\r\n");
    }

    #[test]
    fn exd_004_every_value_reads_back_as_it_was_written() {
        for value in [
            "=SUM(A1)",
            "'=SUM(A1)",
            "''=x",
            "'hello",
            "'",
            "+65 8000 4567",
            "-",
            "A=B",
            "",
            "@home",
        ] {
            let written = field(&Cell::text(value));
            let read = written
                .strip_prefix('"')
                .and_then(|w| w.strip_suffix('"'))
                .unwrap_or(&written)
                .replace("\"\"", "\"");
            assert_eq!(unguarded(&read), value, "{value:?} was written {written:?}");
        }
        // what a spreadsheet would run is never at the start of the file's cell
        assert_eq!(field(&Cell::text("'=x")), "''=x");
        assert_eq!(
            field(&Cell::text("'hello")),
            "'hello",
            "an apostrophe before plain text is left alone"
        );
    }
}
