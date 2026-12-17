//! A CSV file read on the person's machine (milestone M7, task 6a; design `m7-shared-services.md`, "Task 6 in
//! detail"). The service never parses a file: `tql import upload` reads it here and sends the rows.
//!
//! Every value is text and stays the text it was: no number is made of `00123`, no date of `1/2`, and nothing is ever
//! worked out from a value that begins with `=`, `+`, `-` or `@`.

/// The most columns a file may have, the most rows, and the longest value, in characters.
pub const MAX_COLUMNS: usize = 200;
pub const MAX_ROWS: usize = 100_000;
pub const MAX_CELL: usize = 10_000;

/// A file as read: its header row and the rows under it, in the file's order.
#[derive(Debug, PartialEq, Eq)]
pub struct Sheet {
    pub headers: Vec<String>,
    pub rows: Vec<Row>,
}

/// One row: the line of the file it began on, and one value for each header.
#[derive(Debug, PartialEq, Eq)]
pub struct Row {
    pub line: usize,
    pub cells: Vec<String>,
}

/// Read a file's bytes. The reason it cannot be read is said in words a person can act on.
pub fn read(bytes: &[u8]) -> Result<Sheet, String> {
    const SAVE: &str = "save it as \"CSV UTF-8\" and upload it again";
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        return Err(format!("the file is UTF-16 text, not UTF-8: {SAVE}"));
    }
    // a byte-order mark is not part of the first header
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let text =
        std::str::from_utf8(bytes).map_err(|_| format!("the file is not UTF-8 text: {SAVE}"))?;
    // a row with no value at all is a blank line, however many separators it holds
    let mut records = records(text, separator(text))?
        .into_iter()
        .filter(|(_, cells)| cells.iter().any(|cell| !cell.is_empty()));
    let Some((_, mut headers)) = records.next() else {
        return Err("the file is empty: it has no header row".into());
    };
    // separators after the last header, as a spreadsheet writes them, are not columns
    while headers.last().is_some_and(String::is_empty) {
        headers.pop();
    }
    if headers.len() > MAX_COLUMNS {
        return Err(format!(
            "the file has {} columns; an import takes up to {MAX_COLUMNS}",
            headers.len()
        ));
    }
    let mut rows = Vec::new();
    for (line, mut cells) in records {
        while cells.len() > headers.len() && cells.last().is_some_and(String::is_empty) {
            cells.pop();
        }
        if cells.len() > headers.len() {
            return Err(format!(
                "line {line} has {} values and the header has {} columns",
                cells.len(),
                headers.len()
            ));
        }
        cells.resize(headers.len(), String::new());
        if let Some(long) = cells
            .iter()
            .map(|cell| cell.chars().count())
            .find(|n| *n > MAX_CELL)
        {
            return Err(format!(
                "line {line} holds a value of {long} characters; the longest an import takes is {MAX_CELL}"
            ));
        }
        if rows.len() == MAX_ROWS {
            return Err(format!(
                "the file has more than {MAX_ROWS} rows; split it and import each part"
            ));
        }
        rows.push(Row { line, cells });
    }
    if rows.is_empty() {
        return Err("the file has a header row and no rows under it".into());
    }
    Ok(Sheet { headers, rows })
}

/// The separator of the file: of a comma, a semicolon and a tab, the one the header row holds most outside quotes. The
/// header row is the first line that holds anything but separators and spaces.
fn separator(text: &str) -> char {
    const CANDIDATES: [char; 3] = [',', ';', '\t'];
    let pick = |counts: [usize; 3]| {
        let most = counts.iter().copied().max().unwrap_or(0);
        // a tie goes to the comma, then the semicolon
        CANDIDATES[counts.iter().position(|n| *n == most).unwrap_or(0)]
    };
    let (mut counts, mut content, mut quoted) = ([0_usize; 3], false, false);
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                content = true;
            }
            _ if quoted => {}
            '\n' | '\r' => {
                if content {
                    return pick(counts);
                }
                counts = [0; 3];
            }
            _ => match CANDIDATES.iter().position(|candidate| *candidate == c) {
                Some(at) => counts[at] += 1,
                None => content |= !c.is_whitespace(),
            },
        }
    }
    pick(counts)
}

/// The file's records: each the line it began on and its values, trimmed. A value in double quotes may hold the
/// separator, a line break, and a quote written twice.
fn records(text: &str, separator: char) -> Result<Vec<(usize, Vec<String>)>, String> {
    let not_text = |line: usize| format!("line {line} holds a character that is not text (NUL)");
    let finish = |cell: &mut String| {
        let value = cell.trim().to_string();
        cell.clear();
        value
    };
    let mut records = Vec::new();
    let (mut cells, mut cell) = (Vec::new(), String::new());
    // the line being read, the line the record began on, and the line an open quote began on
    let (mut line, mut began, mut opened) = (1_usize, 1_usize, None);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if opened.is_some() {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => opened = None,
                '\r' | '\n' => {
                    if c == '\r' && chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    cell.push('\n');
                    line += 1;
                }
                '\0' => return Err(not_text(line)),
                other => cell.push(other),
            }
            continue;
        }
        match c {
            // a quote opens a quoted value only at the value's start
            '"' if cell.trim().is_empty() => {
                cell.clear();
                opened = Some(line);
            }
            _ if c == separator => cells.push(finish(&mut cell)),
            '\r' | '\n' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                cells.push(finish(&mut cell));
                records.push((began, std::mem::take(&mut cells)));
                line += 1;
                began = line;
            }
            '\0' => return Err(not_text(line)),
            other => cell.push(other),
        }
    }
    if let Some(opened) = opened {
        return Err(format!("line {opened}: a quote is opened and never closed"));
    }
    if !cell.is_empty() || !cells.is_empty() {
        cells.push(finish(&mut cell));
        records.push((began, cells));
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLEAN: &[u8] = include_bytes!("../tests/fixtures/import/parties-clean.csv");
    const MESSY: &[u8] = include_bytes!("../tests/fixtures/import/parties-messy.csv");

    fn cells(sheet: &Sheet) -> Vec<Vec<&str>> {
        sheet
            .rows
            .iter()
            .map(|row| row.cells.iter().map(String::as_str).collect())
            .collect()
    }

    fn sheet(text: &str) -> Sheet {
        read(text.as_bytes()).unwrap_or_else(|why| panic!("{why}"))
    }

    /// IMP-001: a byte-order mark, semicolons, quoted fields holding the separator, a quote and a line break, blank
    /// lines, spaces around values, trailing separators, a short row: the same forty rows, field for field.
    #[test]
    fn imp_001_a_messy_file_reads_into_the_same_rows_as_a_clean_one() {
        let (clean, messy) = (read(CLEAN).unwrap(), read(MESSY).unwrap());
        assert_eq!(
            clean.headers,
            ["code", "name", "kind", "phone", "email", "grade"]
        );
        assert_eq!(
            messy.headers,
            [
                "Customer no.",
                "Full name",
                "Type",
                "Phone",
                "E-mail",
                "Grade"
            ]
        );
        assert_eq!(clean.rows.len(), 40);
        assert_eq!(cells(&messy), cells(&clean));
        // what the rows hold: a comma, a quote, a line break and a semicolon inside a value; an empty value
        let row = |n: usize| clean.rows[n - 1].cells.clone();
        assert_eq!(
            row(1),
            [
                "C-0001",
                "Aisha Rahman",
                "person",
                "+65 8000 0001",
                "c0001@example.com",
                "A"
            ]
        );
        assert_eq!(row(6)[1], "Lim, Tan & Partners");
        assert_eq!(row(14)[1], "Ah Seng \"Uncle\" Trading");
        assert_eq!(row(24)[1], "Harbour Supplies\n(Jurong branch)");
        assert_eq!(row(36)[1], "Bee; Hive Florist");
        assert_eq!(row(35)[3..], ["", "", "C"]);
        // each row knows the line it began on: the clean file's row 25 comes after a value that holds a line break
        assert_eq!(
            (clean.rows[0].line, clean.rows[23].line, clean.rows[24].line),
            (2, 25, 27)
        );
        assert_eq!(messy.rows[0].line, 3);
    }

    #[test]
    fn the_separator_is_the_one_the_header_uses_most_outside_quotes() {
        assert_eq!(sheet("a,b,c\n1,2,3\n").headers, ["a", "b", "c"]);
        assert_eq!(sheet("a;b;c\n1;2;3\n").rows[0].cells, ["1", "2", "3"]);
        assert_eq!(sheet("a\tb\tc\n1\t2\t3\n").rows[0].cells, ["1", "2", "3"]);
        // a comma inside a quoted header is not a separator
        let quoted = sheet("\"name, full\";code\nTan;C-1\n");
        assert_eq!(quoted.headers, ["name, full", "code"]);
        assert_eq!(quoted.rows[0].cells, ["Tan", "C-1"]);
        // one column: no separator at all
        let one = sheet("code\nC-1\nC-2\n");
        assert_eq!((one.headers.len(), one.rows.len()), (1, 2));
        // a semicolon file whose values hold commas
        assert_eq!(
            sheet("code;price\nC-1;1,50\n").rows[0].cells,
            ["C-1", "1,50"]
        );
    }

    #[test]
    fn quotes_hold_the_separator_a_line_break_and_a_doubled_quote() {
        let read = sheet(
            "code,name\nC-1,\"Lim, Tan\"\nC-2,\"two\nlines\"\nC-3,\"say \"\"hi\"\"\"\nC-4,5\" pipe\n",
        );
        assert_eq!(
            cells(&read),
            [
                ["C-1", "Lim, Tan"],
                ["C-2", "two\nlines"],
                ["C-3", "say \"hi\""],
                ["C-4", "5\" pipe"]
            ]
        );
        assert_eq!(
            read.rows.iter().map(|row| row.line).collect::<Vec<_>>(),
            [2, 3, 5, 6]
        );
    }

    #[test]
    fn line_ends_of_every_kind_and_no_line_end_at_the_end() {
        for text in ["a,b\n1,2\n3,4", "a,b\r\n1,2\r\n3,4\r\n", "a,b\r1,2\r3,4\r"] {
            assert_eq!(cells(&sheet(text)), [["1", "2"], ["3", "4"]], "{text:?}");
        }
    }

    #[test]
    fn blank_lines_are_skipped_and_values_are_trimmed() {
        let read = sheet("\n\n code , name \n\n  C-1 ,\u{a0}Tan \n,,\n ; \nC-2,\" Lim \"\n   \n");
        assert_eq!(read.headers, ["code", "name"]);
        assert_eq!(cells(&read), [["C-1", "Tan"], [";", ""], ["C-2", "Lim"]]);
    }

    #[test]
    fn a_short_row_is_filled_and_a_long_one_is_refused() {
        let read = sheet("code,name,grade\nC-1\nC-2,Tan\nC-3,Lim,A,,\n");
        assert_eq!(
            cells(&read),
            [["C-1", "", ""], ["C-2", "Tan", ""], ["C-3", "Lim", "A"]]
        );
        // trailing separators after the header are not columns
        assert_eq!(sheet("code;name;;\nC-1;Tan;;\n").headers, ["code", "name"]);
        // an empty header between two others is a column with no name
        assert_eq!(
            sheet("code,,name\nC-1,x,Tan\n").headers,
            ["code", "", "name"]
        );
        let why = super::read(b"code,name\nC-1,Tan\nC-2,Lim,extra\n").unwrap_err();
        assert!(
            why.contains("line 3") && why.contains("3 values") && why.contains("2 columns"),
            "{why}"
        );
    }

    /// IMP-011, as far as the reader: formula-like text, a phone number and leading zeros stay the text they were.
    #[test]
    fn imp_011_every_value_is_text() {
        let read = sheet(
            "name,phone,code,when,sum\n=cmd|' /C calc'!A0,+65 8000 0001,00123,1/2,-5\n@SUM(A1),=1+1,1e5,TRUE,\n",
        );
        assert_eq!(
            cells(&read),
            [
                ["=cmd|' /C calc'!A0", "+65 8000 0001", "00123", "1/2", "-5"],
                ["@SUM(A1)", "=1+1", "1e5", "TRUE", ""]
            ]
        );
    }

    #[test]
    fn a_file_that_cannot_be_read_says_why() {
        let refused = |bytes: &[u8]| super::read(bytes).unwrap_err();
        // not UTF-8: a Latin-1 e-acute, and a UTF-16 file as a spreadsheet's "Unicode text"
        let why = refused(b"code,name\nC-1,Ren\xe9\n");
        assert!(why.contains("UTF-8") && why.contains("save it as"), "{why}");
        let why = refused(b"\xff\xfec\x00o\x00d\x00e\x00");
        assert!(why.contains("UTF-16") && why.contains("UTF-8"), "{why}");
        // a quote that is never closed, named by the line it opens on
        let why = refused(b"code,name\nC-1,Tan\nC-2,\"Lim\nC-3,Ong\n");
        assert!(why.contains("line 3") && why.contains("quote"), "{why}");
        // nothing, only blank lines, a header alone
        assert!(refused(b"").contains("empty"));
        assert!(refused(b"\xef\xbb\xbf\n \n,,\n").contains("empty"));
        let why = refused(b"code,name\n\n");
        assert!(why.contains("no rows"), "{why}");
        // a first row with no value is a blank line, not a header
        let why = refused(b" , ,\nC-1,Tan\n");
        assert!(why.contains("no rows"), "{why}");
        // a character that is not text
        let why = refused(b"code,name\nC-1,Ta\x00n\n");
        assert!(why.contains("line 2") && why.contains("NUL"), "{why}");
    }

    #[test]
    fn a_file_has_its_limits() {
        let wide = format!("{}\n1\n", vec!["h"; MAX_COLUMNS + 1].join(","));
        let why = super::read(wide.as_bytes()).unwrap_err();
        assert!(why.contains("201 columns") && why.contains("200"), "{why}");
        let long = format!("code,name\nC-1,{}\n", "x".repeat(MAX_CELL + 1));
        let why = super::read(long.as_bytes()).unwrap_err();
        assert!(why.contains("line 2") && why.contains("10000"), "{why}");
        // at the limit it is read
        let fits = format!("code,name\nC-1,{}\n", "é".repeat(MAX_CELL));
        assert_eq!(sheet(&fits).rows[0].cells[1].chars().count(), MAX_CELL);
        let mut many = String::from("code\n");
        for n in 0..=MAX_ROWS {
            many.push_str(&format!("C-{n}\n"));
        }
        let why = super::read(many.as_bytes()).unwrap_err();
        assert!(why.contains("100000 rows"), "{why}");
    }
}
