//! Pages of lines as a PDF (M7, task 8c). It knows no document: a voucher and a report page are layouts over it.
//!
//! The same lines give the same bytes: no date is written, the document's ID is given, and the fonts are embedded as
//! subsets in the folder's order. A line is cut into runs, each drawn by the first font that has its characters; a
//! character no font has is refused, naming its script, before any byte is written.

use krilla::Document;
use krilla::geom::{PathBuilder, Point};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::Stroke;
use krilla::text::{Font, TextDirection};
use ledger_api::{ErrorBody, ErrorCode};
use skrifa::instance::{LocationRef, Size};
use skrifa::string::StringId;
use skrifa::{FontRef, MetadataProvider};

/// A4, in points.
pub const PAGE_WIDTH: f32 = 595.28;
pub const PAGE_HEIGHT: f32 = 841.89;

/// One font file, by the name it is known by in the folder.
pub struct Face {
    /// `file#face family`
    pub name: String,
    bytes: Vec<u8>,
    index: u32,
    font: Font,
}

/// The fonts a document may use, in the order they are tried.
pub struct Fonts {
    faces: Vec<Face>,
}

/// A text at a place on a page: from the page's bottom left, in points; `size` in points.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub text: String,
}

/// A thin line across a page, from `from` to `to` at the height `y`, in points from the page's bottom left.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub from: f32,
    pub to: f32,
    pub y: f32,
    pub width: f32,
}

/// A page: its texts, and the lines ruled on it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Page {
    pub lines: Vec<Line>,
    pub rules: Vec<Rule>,
}

fn fault(message: String) -> ErrorBody {
    ErrorBody::new(ErrorCode::Error, message)
}

impl std::fmt::Debug for Fonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<(&str, usize)> = self
            .faces
            .iter()
            .map(|face| (face.name.as_str(), face.bytes.len()))
            .collect();
        f.debug_struct("Fonts").field("faces", &names).finish()
    }
}

impl Face {
    fn read(&self) -> FontRef<'_> {
        FontRef::from_index(&self.bytes, self.index).expect("read when the face was made")
    }

    fn has(&self, c: char) -> bool {
        self.read().charmap().map(c).is_some()
    }
}

impl Fonts {
    /// The fonts, each `(name, bytes)`; a file that is not a font is refused, naming it.
    pub fn new(files: Vec<(String, Vec<u8>)>) -> Result<Fonts, ErrorBody> {
        Fonts::with_preference(files, "SC")
    }

    /// The same, a collection's face chosen by `prefer`: the first face whose family name holds it as a word ("SC"
    /// takes "Noto Sans CJK SC"), else the collection's first face. A collection is read once, for one face.
    pub fn with_preference(
        files: Vec<(String, Vec<u8>)>,
        prefer: &str,
    ) -> Result<Fonts, ErrorBody> {
        if files.is_empty() {
            return Err(fault(
                "there is no font to draw with; add one to the fonts folder".to_string(),
            ));
        }
        let mut faces = Vec::with_capacity(files.len());
        for (file, bytes) in files {
            let families: Vec<String> = (0..)
                .map_while(|index| FontRef::from_index(&bytes, index).ok())
                .map(|font| family(&font))
                .collect();
            let index = families
                .iter()
                .position(|name| name.split_whitespace().any(|word| word == prefer))
                .unwrap_or(0);
            let font = match families.get(index) {
                Some(_) => Font::new(bytes.clone().into(), index as u32),
                None => None,
            };
            let Some(font) = font else {
                return Err(fault(format!(
                    "{file} in the fonts folder is not a font the Ledger can read"
                )));
            };
            let name = format!("{file}#{index} {}", families[index]);
            faces.push(Face {
                name,
                bytes,
                index: index as u32,
                font,
            });
        }
        Ok(Fonts { faces })
    }

    /// Each face, as `file#face family`, in the order they are tried.
    pub fn names(&self) -> Vec<String> {
        self.faces.iter().map(|face| face.name.clone()).collect()
    }

    /// How wide `text` is at `size`, in points, drawn run by run.
    pub fn width(&self, text: &str, size: f32) -> Result<f32, ErrorBody> {
        let mut width = 0.0;
        for (run, at) in self.runs(text)? {
            width += self.run_width(run, at, size);
        }
        Ok(width)
    }

    fn run_width(&self, run: &str, at: usize, size: f32) -> f32 {
        let font = self.faces[at].read();
        let units = font
            .metrics(Size::unscaled(), LocationRef::default())
            .units_per_em as f32;
        let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
        let charmap = font.charmap();
        let advance: f32 = run
            .chars()
            .filter_map(|c| charmap.map(c))
            .map(|glyph| metrics.advance_width(glyph).unwrap_or(0.0))
            .sum();
        advance * size / units
    }

    /// `text` cut into runs, each with the index of the first face that has all its characters.
    pub(crate) fn runs<'a>(&self, text: &'a str) -> Result<Vec<(&'a str, usize)>, ErrorBody> {
        let mut runs: Vec<(&'a str, usize)> = Vec::new();
        let mut start = 0;
        let mut current: Option<usize> = None;
        for (i, c) in text.char_indices() {
            let Some(at) = self.faces.iter().position(|face| face.has(c)) else {
                return Err(fault(format!(
                    "this document needs a font for {} ({c}, U+{:04X}); add one to the fonts folder",
                    script(c),
                    c as u32
                )));
            };
            if current != Some(at) {
                if let Some(previous) = current {
                    runs.push((&text[start..i], previous));
                }
                start = i;
                current = Some(at);
            }
        }
        if let Some(previous) = current {
            runs.push((&text[start..], previous));
        }
        Ok(runs)
    }
}

/// A face's family: its typographic family name, else its family name.
fn family(font: &FontRef<'_>) -> String {
    [StringId::TYPOGRAPHIC_FAMILY_NAME, StringId::FAMILY_NAME]
        .into_iter()
        .find_map(|id| font.localized_strings(id).english_or_first())
        .map(|name| name.to_string())
        .unwrap_or_default()
}

/// The script a character belongs to, in words a person knows, for a refusal.
fn script(c: char) -> String {
    let named = match c as u32 {
        0x0000..=0x024F | 0x1E00..=0x1EFF => "Latin",
        0x0370..=0x03FF => "Greek",
        0x0400..=0x052F => "Cyrillic",
        0x0590..=0x05FF => "Hebrew",
        0x0600..=0x06FF | 0x0750..=0x077F => "Arabic",
        0x0900..=0x097F => "Devanagari",
        0x0B80..=0x0BFF => "Tamil",
        0x0E00..=0x0E7F => "Thai",
        0x0E80..=0x0EFF => "Lao",
        0x1000..=0x109F => "Myanmar",
        0x1780..=0x17FF => "Khmer",
        0x3040..=0x30FF => "Japanese",
        0x1100..=0x11FF | 0xAC00..=0xD7AF => "Korean",
        0x3000..=0x303F | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF => {
            "Chinese"
        }
        0x20000..=0x3134F => "Chinese",
        _ => return format!("the character U+{:04X}", c as u32),
    };
    named.to_string()
}

/// A line with its runs, its height counted from the page's top, as krilla draws.
struct Placed<'a> {
    x: f32,
    y: f32,
    size: f32,
    runs: Vec<(&'a str, usize)>,
}

/// The pages as one PDF: A4, `title` in its metadata, `id` its document ID. Every line is cut into runs first, so a
/// character no font has is refused before anything is drawn.
pub fn write(
    fonts: &Fonts,
    title: &str,
    id: &str,
    pages: &[Vec<Line>],
) -> Result<Vec<u8>, ErrorBody> {
    let pages: Vec<Page> = pages
        .iter()
        .map(|lines| Page {
            lines: lines.clone(),
            rules: Vec::new(),
        })
        .collect();
    write_ruled(fonts, title, id, &pages)
}

/// The same, for pages with lines ruled on them.
pub fn write_ruled(
    fonts: &Fonts,
    title: &str,
    id: &str,
    pages: &[Page],
) -> Result<Vec<u8>, ErrorBody> {
    let mut planned: Vec<Vec<Placed>> = Vec::with_capacity(pages.len());
    for page in pages {
        let mut lines = Vec::with_capacity(page.lines.len());
        for line in &page.lines {
            lines.push(Placed {
                x: line.x,
                y: PAGE_HEIGHT - line.y,
                size: line.size,
                runs: fonts.runs(&line.text)?,
            });
        }
        planned.push(lines);
    }
    let settings = PageSettings::from_wh(PAGE_WIDTH, PAGE_HEIGHT).expect("A4 is a page size");
    let mut document = Document::new();
    document.set_metadata(
        Metadata::new()
            .title(title.to_string())
            .document_id(id.to_string()),
    );
    for (lines, drawn) in planned.iter().zip(pages) {
        let mut page = document.start_page_with(settings.clone());
        let mut surface = page.surface();
        for Placed { x, y, size, runs } in lines {
            let mut at = *x;
            for (run, face) in runs {
                let font = fonts.faces[*face].font.clone();
                surface.draw_text(
                    Point::from_xy(at, *y),
                    font,
                    *size,
                    run,
                    false,
                    TextDirection::Auto,
                );
                at += fonts.run_width(run, *face, *size);
            }
        }
        for rule in &drawn.rules {
            let mut path = PathBuilder::new();
            path.move_to(rule.from, PAGE_HEIGHT - rule.y);
            path.line_to(rule.to, PAGE_HEIGHT - rule.y);
            if let Some(path) = path.finish() {
                surface.set_stroke(Some(Stroke {
                    width: rule.width,
                    ..Stroke::default()
                }));
                surface.draw_path(&path);
                surface.set_stroke(None);
            }
        }
        surface.finish();
        page.finish();
    }
    document
        .finish()
        .map_err(|problem| fault(format!("the PDF could not be written: {problem:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn page(texts: &[&str]) -> Vec<Vec<Line>> {
        vec![
            texts
                .iter()
                .enumerate()
                .map(|(i, text)| Line {
                    x: 56.0,
                    y: 780.0 - 20.0 * i as f32,
                    size: 11.0,
                    text: text.to_string(),
                })
                .collect(),
        ]
    }

    use crate::exports::read_back::text_of;

    #[test]
    fn exd_012_the_reader_reads_latin_and_chinese_on_one_line() {
        let bytes = write(
            &both(),
            "A test",
            "test-1",
            &page(&["Deposit 订金 120.00", "J-000001"]),
        )
        .unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert_eq!(text_of(&bytes), vec!["Deposit 订金 120.00", "J-000001"]);
    }

    #[test]
    fn the_reader_keeps_columns_apart_and_pages_in_order() {
        let at = |x: f32, y: f32, text: &str| Line {
            x,
            y,
            size: 10.0,
            text: text.to_string(),
        };
        let pages = vec![
            vec![
                at(400.0, 700.0, "120.00"),
                at(56.0, 700.0, "Sales"),
                at(56.0, 720.0, "J-000001"),
            ],
            vec![at(56.0, 780.0, "Page 2")],
        ];
        let bytes = write(&both(), "A test", "test-1", &pages).unwrap();
        assert_eq!(text_of(&bytes), vec!["J-000001", "Sales 120.00", "Page 2"]);
        assert_eq!(crate::exports::read_back::rows(&bytes).len(), 2);
    }

    #[test]
    fn exd_006_the_same_lines_give_the_same_bytes() {
        let lines = page(&["J-000001", "Deposit 订金 120.00"]);
        let first = write(&both(), "J-000001", "J-000001", &lines).unwrap();
        let second = write(&both(), "J-000001", "J-000001", &lines).unwrap();
        assert_eq!(first, second);
        let other = write(
            &both(),
            "J-000001",
            "J-000001",
            &page(&["J-000001", "Deposit 订金 120.01"]),
        )
        .unwrap();
        assert_ne!(first, other, "other lines, other bytes");
    }

    #[test]
    fn exd_012_a_character_no_font_has_is_refused_naming_its_script() {
        let latin = Fonts::new(vec![font("LedgerTestSans-Regular.ttf")]).unwrap();
        let refused = write(&latin, "A test", "test-1", &page(&["Deposit 订金"])).unwrap_err();
        assert_eq!(refused.code, ErrorCode::Error);
        assert!(
            refused
                .message
                .contains("this document needs a font for Chinese")
                && refused.message.contains("fonts folder"),
            "{}",
            refused.message
        );
    }

    #[test]
    fn each_run_is_drawn_by_the_first_font_that_has_it() {
        assert_eq!(
            both().runs("A订金B 1").unwrap(),
            vec![("A", 0), ("订金", 1), ("B 1", 0)]
        );
        assert_eq!(both().runs("120.00").unwrap(), vec![("120.00", 0)]);
        let cjk_first = Fonts::new(vec![
            font("LedgerTestCJK-Regular.otf"),
            font("LedgerTestSans-Regular.ttf"),
        ])
        .unwrap();
        assert_eq!(
            cjk_first.runs("订 A").unwrap(),
            vec![("订 ", 0), ("A", 1)],
            "a space the first font has stays with it"
        );
    }

    #[test]
    fn a_collections_face_is_the_one_preferred_else_its_first() {
        let chosen = |prefer: &str| {
            Fonts::with_preference(vec![font("LedgerTestCJK.ttc")], prefer)
                .unwrap()
                .names()
        };
        assert_eq!(chosen("SC"), vec!["LedgerTestCJK.ttc#1 Ledger Test CJK SC"]);
        assert_eq!(chosen("JP"), vec!["LedgerTestCJK.ttc#0 Ledger Test CJK JP"]);
        assert_eq!(
            chosen("XX"),
            vec!["LedgerTestCJK.ttc#0 Ledger Test CJK JP"],
            "none preferred: the first"
        );
        assert_eq!(
            chosen("S"),
            vec!["LedgerTestCJK.ttc#0 Ledger Test CJK JP"],
            "a whole word, not a part of one"
        );
        let plain = Fonts::new(vec![
            font("LedgerTestSans-Regular.ttf"),
            font("LedgerTestCJK.ttc"),
        ])
        .unwrap();
        assert_eq!(
            plain.names(),
            vec![
                "LedgerTestSans-Regular.ttf#0 Ledger Test Sans",
                "LedgerTestCJK.ttc#1 Ledger Test CJK SC"
            ],
            "Simplified Chinese unless asked otherwise"
        );
        let bytes = write(&plain, "A test", "test-1", &page(&["Deposit 订金 120.00"])).unwrap();
        assert_eq!(
            text_of(&bytes),
            vec!["Deposit 订金 120.00"],
            "drawn with the face chosen"
        );
    }

    #[test]
    fn widths_add_up_run_by_run() {
        let fonts = both();
        let whole = fonts.width("A订", 10.0).unwrap();
        let parts = fonts.width("A", 10.0).unwrap() + fonts.width("订", 10.0).unwrap();
        assert!(
            whole > 0.0 && (whole - parts).abs() < 0.001,
            "{whole} {parts}"
        );
        assert!(
            fonts.width("1", 10.0).unwrap() == fonts.width("0", 10.0).unwrap(),
            "figures are the same width"
        );
    }

    #[test]
    fn a_file_that_is_not_a_font_is_refused_naming_it() {
        let refused =
            Fonts::new(vec![("notes.txt".to_string(), b"not a font".to_vec())]).unwrap_err();
        assert_eq!(refused.code, ErrorCode::Error);
        assert!(refused.message.contains("notes.txt"), "{}", refused.message);
        let none = Fonts::new(vec![]).unwrap_err();
        assert!(
            none.message.contains("add one to the fonts folder"),
            "{}",
            none.message
        );
    }
}
