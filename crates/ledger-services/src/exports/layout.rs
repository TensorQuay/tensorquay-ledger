//! What the layouts over `pdf` share (M7, tasks 8c and 8d): the template, how a text too wide for its column is set,
//! amounts as a person reads them, and the ID of a file made from what it shows. The voucher and the report page use
//! them; neither knows the other.

use super::pdf::{Fonts, Line};
use ledger_api::ErrorBody;
use ledger_control::currencies::written;
use serde_json::Value;
use sha2::Digest;

/// Where things go on the page, in points: the built-in template of the voucher and the report page.
#[derive(Debug, Clone)]
pub struct Template {
    pub margin: f32,
    pub size: f32,
    pub title_size: f32,
    pub leading: f32,
}

impl Default for Template {
    fn default() -> Self {
        Template {
            margin: 56.0,
            size: 9.5,
            title_size: 16.0,
            leading: 14.0,
        }
    }
}

/// How a column's text is set when it is wider than the column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fit {
    /// a name: cut, ending in "..."
    Cut,
    /// a key (a code, a SKU, a line's number): never cut, set smaller
    Smaller,
    /// an amount: never cut, set smaller, flush right
    Right,
}

/// An amount in minor units as a person reads it: the currency's decimals, thousands apart ("1,234.50", "-3.00",
/// "1,500" for yen).
pub fn shown(minor: i64, currency: &str) -> String {
    let plain = written(minor, currency);
    let (units, decimals) = match plain.split_once('.') {
        Some((units, decimals)) => (units, Some(decimals)),
        None => (plain.as_str(), None),
    };
    let mut grouped = String::new();
    for (i, digit) in units.chars().enumerate() {
        if i > 0 && (units.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let sign = if minor < 0 { "-" } else { "" };
    match decimals {
        Some(decimals) => format!("{sign}{grouped}.{decimals}"),
        None => format!("{sign}{grouped}"),
    }
}

/// A value of an answer as text: a text as it is, nothing as nothing, anything else as JSON writes it.
pub fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// `text` cut to `width`, ending in "..." when it was cut.
pub fn fit(fonts: &Fonts, text: &str, size: f32, width: f32) -> Result<String, ErrorBody> {
    if fonts.width(text, size)? <= width {
        return Ok(text.to_string());
    }
    let mut kept: Vec<char> = text.chars().collect();
    while !kept.is_empty() {
        kept.pop();
        let tried: String = kept.iter().collect::<String>().trim_end().to_string() + "...";
        if fonts.width(&tried, size)? <= width {
            return Ok(tried);
        }
    }
    Ok("...".to_string())
}

/// `text` in lines no wider than `width`, broken at a space when the line has one, else between characters.
pub fn wrap(fonts: &Fonts, text: &str, size: f32, width: f32) -> Result<Vec<String>, ErrorBody> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for c in text.chars() {
        current.push(c);
        if fonts.width(&current, size)? > width {
            let at = current.trim_end().rfind(' ').filter(|at| *at > 0);
            let rest = match at {
                Some(at) => current.split_off(at + 1),
                None => current.pop().map(String::from).unwrap_or_default(),
            };
            lines.push(current.trim_end().to_string());
            current = rest;
        }
    }
    if !current.trim().is_empty() {
        lines.push(current.trim_end().to_string());
    }
    Ok(lines)
}

/// A cell's text set at `y` in its column (from `x`, `width` wide), with `room` to run into: a name cut to the room,
/// a key set smaller to fit it, an amount set smaller to fit its column and flush right.
#[allow(clippy::too_many_arguments)]
pub fn cell(
    fonts: &Fonts,
    x: f32,
    width: f32,
    fit_as: Fit,
    y: f32,
    size: f32,
    room: f32,
    text: &str,
) -> Result<Line, ErrorBody> {
    let room = if fit_as == Fit::Right {
        width
    } else {
        room.max(width)
    };
    let wide = fonts.width(text, size)?;
    let cell_size = if fit_as != Fit::Cut && wide > room {
        size * room / wide
    } else {
        size
    };
    let line = |x: f32, size: f32, text: String| Line { x, y, size, text };
    Ok(match fit_as {
        Fit::Cut => line(x, size, fit(fonts, text, size, room)?),
        Fit::Smaller => line(x, cell_size, text.to_string()),
        Fit::Right => line(
            x + width - fonts.width(text, cell_size)?,
            cell_size,
            text.to_string(),
        ),
    })
}

/// The ID of a file made from `shown`: the first 16 bytes of its SHA-512, so the same content gives the same bytes.
pub fn id_of(shown: &Value) -> String {
    let bytes = serde_json::to_vec(shown).unwrap_or_default();
    sha2::Sha512::digest(&bytes)
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}
