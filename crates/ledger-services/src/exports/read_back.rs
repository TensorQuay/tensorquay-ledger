//! The tests' reader (M7, task 8c): a PDF's text read back row by row, as a person reads the page.
//!
//! It follows each text's place through the page's matrices (`q`, `Q`, `cm`, `BT`, `Tm`, `Td`) and its font's
//! character map (`Tf`, then `Tj` or `TJ`), groups the pieces into rows by their height on the page, top row first,
//! and orders each row from the left. A piece's width is its glyphs' widths as its font gives them (the `/W` of its
//! CID font) less the `TJ` adjustments. Two pieces that touch are one word ("Deposit " then "订金"); a piece that
//! starts more than a point past the end of the one before is a new word, so columns stay apart. Each run of spaces
//! is made one.

use lopdf::content::Content;
use lopdf::{Document, Object};
use std::collections::BTreeMap;

type Matrix = [f32; 6];

const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// `first`, then `then`: the PDF's order of matrix products.
fn times(first: &Matrix, then: &Matrix) -> Matrix {
    let [a, b, c, d, e, f] = *first;
    let [a2, b2, c2, d2, e2, f2] = *then;
    [
        a * a2 + b * c2,
        a * b2 + b * d2,
        c * a2 + d * c2,
        c * b2 + d * d2,
        e * a2 + f * c2 + e2,
        e * b2 + f * d2 + f2,
    ]
}

fn number(object: &Object) -> f32 {
    match object {
        Object::Integer(i) => *i as f32,
        Object::Real(r) => *r as f32,
        _ => 0.0,
    }
}

fn matrix(operands: &[Object]) -> Matrix {
    let mut m = IDENTITY;
    for (slot, object) in m.iter_mut().zip(operands) {
        *slot = number(object);
    }
    m
}

struct Piece {
    x: f32,
    y: f32,
    width: f32,
    text: String,
}

/// A font's glyph widths, in thousandths of its size, by CID: its descendant font's `/W` and `/DW`.
struct Widths {
    each: BTreeMap<u32, f32>,
    default: f32,
}

impl Widths {
    fn of(document: &Document, font: &lopdf::Dictionary) -> Widths {
        let resolve = |object: &Object| -> Object {
            match object {
                Object::Reference(id) => document.get_object(*id).cloned().unwrap_or(Object::Null),
                other => other.clone(),
            }
        };
        let mut widths = Widths {
            each: BTreeMap::new(),
            default: 1000.0,
        };
        let Ok(descendants) = font.get(b"DescendantFonts") else {
            return widths;
        };
        let Object::Array(descendants) = resolve(descendants) else {
            return widths;
        };
        let Some(Object::Dictionary(cid)) = descendants.first().map(&resolve) else {
            return widths;
        };
        if let Ok(dw) = cid.get(b"DW") {
            widths.default = number(&resolve(dw));
        }
        let Ok(w) = cid.get(b"W") else { return widths };
        let Object::Array(w) = resolve(w) else {
            return widths;
        };
        let mut at = 0;
        while at < w.len() {
            let first = number(&resolve(&w[at])) as u32;
            match w.get(at + 1).map(&resolve) {
                Some(Object::Array(list)) => {
                    for (i, width) in list.iter().enumerate() {
                        widths
                            .each
                            .insert(first + i as u32, number(&resolve(width)));
                    }
                    at += 2;
                }
                Some(last) => {
                    let width = w.get(at + 2).map(&resolve).map_or(0.0, |o| number(&o));
                    for cid in first..=number(&last) as u32 {
                        widths.each.insert(cid, width);
                    }
                    at += 3;
                }
                None => break,
            }
        }
        widths
    }

    /// The width of a string's glyphs, two bytes to each, in thousandths of the size.
    fn of_string(&self, bytes: &[u8]) -> f32 {
        bytes
            .chunks(2)
            .map(|pair| {
                let cid = pair
                    .iter()
                    .fold(0_u32, |cid, byte| cid * 256 + *byte as u32);
                *self.each.get(&cid).unwrap_or(&self.default)
            })
            .sum()
    }
}

/// Each page's rows, in reading order.
pub fn rows(bytes: &[u8]) -> Vec<Vec<String>> {
    let document = Document::load_mem(bytes).expect("a PDF the reader can open");
    let mut pages = Vec::new();
    for (_, page) in document.get_pages() {
        let fonts = document.get_page_fonts(page).expect("the page's fonts");
        let mut encodings = BTreeMap::new();
        let mut widths = BTreeMap::new();
        for (name, font) in &fonts {
            widths.insert(name.clone(), Widths::of(&document, font));
            encodings.insert(
                name.clone(),
                font.get_font_encoding(&document)
                    .expect("the font's encoding"),
            );
        }
        let content =
            Content::decode(&document.get_page_content(page)).expect("the page's content");
        let (mut ctm, mut saved, mut tm) = (IDENTITY, Vec::new(), IDENTITY);
        let (mut font, mut size) = (Vec::new(), 0.0_f32);
        let mut pieces = Vec::new();
        for operation in &content.operations {
            let operands = &operation.operands;
            match operation.operator.as_str() {
                "q" => saved.push(ctm),
                "Q" => ctm = saved.pop().unwrap_or(IDENTITY),
                "cm" => ctm = times(&matrix(operands), &ctm),
                "BT" => tm = IDENTITY,
                "Tm" => tm = matrix(operands),
                "Td" => {
                    tm = times(
                        &[
                            1.0,
                            0.0,
                            0.0,
                            1.0,
                            number(&operands[0]),
                            number(&operands[1]),
                        ],
                        &tm,
                    )
                }
                "Tf" => {
                    font = operands[0].as_name().expect("a font's name").to_vec();
                    size = number(&operands[1]);
                }
                "Tj" | "TJ" => {
                    let encoding = encodings.get(&font).expect("a font the page names");
                    let glyphs = widths.get(&font).expect("a font the page names");
                    let (mut text, mut thousandths) = (String::new(), 0.0);
                    let mut strings: Vec<&Object> = operands.iter().rev().collect();
                    while let Some(object) = strings.pop() {
                        match object {
                            Object::Array(inner) => strings.extend(inner.iter().rev()),
                            Object::String(bytes, _) => {
                                text.push_str(&encoding.bytes_to_string(bytes).expect("decoded"));
                                thousandths += glyphs.of_string(bytes);
                            }
                            adjustment => thousandths -= number(adjustment),
                        }
                    }
                    let at = times(&tm, &ctm);
                    let scale = at[0].abs().max(at[3].abs());
                    pieces.push(Piece {
                        x: at[4],
                        y: at[5],
                        width: thousandths / 1000.0 * size * scale,
                        text,
                    });
                }
                _ => {}
            }
        }
        pages.push(in_rows(pieces));
    }
    pages
}

/// Every page's rows, one after the other.
pub fn text_of(bytes: &[u8]) -> Vec<String> {
    rows(bytes).into_iter().flatten().collect()
}

fn in_rows(mut pieces: Vec<Piece>) -> Vec<String> {
    pieces.sort_by(|p, q| q.y.total_cmp(&p.y).then(p.x.total_cmp(&q.x)));
    let mut rows: Vec<(f32, Vec<Piece>)> = Vec::new();
    for piece in pieces {
        match rows.last_mut() {
            Some((y, row)) if (*y - piece.y).abs() < 0.5 => row.push(piece),
            _ => rows.push((piece.y, vec![piece])),
        }
    }
    rows.into_iter()
        .map(|(_, row)| {
            let mut line = String::new();
            let mut reach = f32::MIN;
            for piece in row {
                if piece.x > reach + 1.0 && !line.is_empty() {
                    line.push(' ');
                }
                reach = piece.x + piece.width;
                line.push_str(&piece.text);
            }
            line.split_whitespace().collect::<Vec<_>>().join(" ")
        })
        .filter(|line| !line.is_empty())
        .collect()
}
