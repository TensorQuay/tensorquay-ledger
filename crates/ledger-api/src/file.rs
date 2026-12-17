//! A file a read answers (milestone M7, task 8; design `m7-shared-services.md`, "Task 8 in detail"): what it is, its
//! name, its bytes and their digest. `ledger-services` makes it; `tql` checks the digest and writes the bytes to the
//! person's file; the agent, over MCP, gets the same answer.
//! The formula guard is here too, in one place: the files Ledger writes put a `'` before a text that a
//! spreadsheet would take as a formula, and an import (`tql import upload`) takes it off again.

use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::Digest;

/// The digest's algorithm (decision 0009: new digests are SHA-512).
pub const FILE_HASH_ALG: &str = "sha512";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileAnswer {
    /// `text/csv; charset=utf-8` or `application/pdf`.
    pub media_type: String,
    /// The name the file is offered under, such as `entries-2026-11-01-2026-11-30.csv`.
    pub file_name: String,
    /// The bytes, base64 (the standard alphabet, padded).
    pub bytes: String,
    /// The bytes' digest, in hexadecimal.
    pub digest: String,
    pub hash_alg: String,
}

impl FileAnswer {
    /// The answer for these bytes.
    pub fn of(media_type: &str, file_name: &str, bytes: &[u8]) -> Self {
        Self {
            media_type: media_type.to_string(),
            file_name: file_name.to_string(),
            bytes: base64::engine::general_purpose::STANDARD.encode(bytes),
            digest: hex_sha512(bytes),
            hash_alg: FILE_HASH_ALG.to_string(),
        }
    }

    /// The bytes, once they are read and their digest is the one given; otherwise why not.
    pub fn checked_bytes(&self) -> Result<Vec<u8>, String> {
        if self.hash_alg != FILE_HASH_ALG {
            return Err(format!(
                "the file's digest is {}, which this tql does not check",
                self.hash_alg
            ));
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&self.bytes)
            .map_err(|problem| format!("the file's bytes do not read: {problem}"))?;
        if hex_sha512(&bytes) != self.digest {
            return Err(
                "the file's bytes are not those its digest names: nothing was written".to_string(),
            );
        }
        Ok(bytes)
    }
}

/// The characters a spreadsheet may take as the start of a formula. A text cell of a file Ledger writes that begins
/// with one, after any `'` already there, gets a leading `'`: a party named `=HYPERLINK(...)` stays a name, and `'=x`
/// is written `''=x`. The import takes one `'` off again, so every value reads back as it was written.
pub const FORMULA_STARTS: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];

/// Whether a text would start a formula: its first character after any leading `'`.
pub fn looks_like_a_formula(text: &str) -> bool {
    text.trim_start_matches('\'').starts_with(FORMULA_STARTS)
}

/// A text as a file of Ledger's writes it, before CSV quoting.
pub fn guarded(text: &str) -> std::borrow::Cow<'_, str> {
    if looks_like_a_formula(text) {
        format!("'{text}").into()
    } else {
        text.into()
    }
}

/// The guard taken off a value read from a file: a `'` before what would start a formula goes; any other value is left
/// as it is. A spreadsheet does the same when it saves a cell typed `'=x`.
pub fn unguarded(value: &str) -> &str {
    match value.strip_prefix('\'') {
        Some(rest) if looks_like_a_formula(rest) => rest,
        _ => value,
    }
}

fn hex_sha512(bytes: &[u8]) -> String {
    sha2::Sha512::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exd_011_the_bytes_come_back_with_their_digest() {
        let file = FileAnswer::of("text/csv; charset=utf-8", "day.csv", b"a,b\r\n1,2\r\n");
        assert_eq!(file.hash_alg, "sha512");
        assert_eq!(file.digest.len(), 128);
        assert_eq!(file.checked_bytes().unwrap(), b"a,b\r\n1,2\r\n");
    }

    #[test]
    fn exd_011_bytes_that_are_not_their_digests_are_refused() {
        let mut file = FileAnswer::of("text/csv; charset=utf-8", "day.csv", b"a,b\r\n");
        file.bytes = base64::engine::general_purpose::STANDARD.encode(b"a,c\r\n");
        assert!(
            file.checked_bytes()
                .unwrap_err()
                .contains("nothing was written")
        );
        let mut other = FileAnswer::of("text/csv; charset=utf-8", "day.csv", b"a,b\r\n");
        other.hash_alg = "md5".into();
        assert!(other.checked_bytes().is_err());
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
            "\tTAB",
            "\rCR",
        ] {
            assert_eq!(unguarded(&guarded(value)), value, "{value:?}");
        }
        for start in FORMULA_STARTS {
            assert!(
                guarded(&format!("{start}SUM(A1)")).starts_with('\''),
                "{start:?}"
            );
        }
        assert_eq!(guarded("'=x"), "''=x");
        assert_eq!(
            guarded("'hello"),
            "'hello",
            "an apostrophe before plain text is left alone"
        );
        assert_eq!(guarded("A=B"), "A=B", "only the start counts");
        assert_eq!(
            unguarded("'hello"),
            "'hello",
            "a file's own apostrophe before plain text stays"
        );
    }
}
