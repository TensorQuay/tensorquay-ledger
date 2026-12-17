//! What reading a file of the business's set-up needs, whichever service reads it (a pack's manifest, a company
//! profile, the guided set-up's answers): a fault named by where it is, and the digest of the text.

use std::fmt;

/// What is wrong in a file, and where: the section (or the question), the entry (by what names it, or by its place;
/// empty for the header or the file) and the words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub section: String,
    pub entry: String,
    pub what: String,
}

impl Fault {
    pub fn new(section: &str, entry: &str, what: impl Into<String>) -> Self {
        Self {
            section: section.to_string(),
            entry: entry.to_string(),
            what: what.into(),
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.entry.is_empty() {
            write!(f, "{}: {}", self.section, self.what)
        } else {
            write!(f, "{} [{}]: {}", self.section, self.entry, self.what)
        }
    }
}

/// SHA-512 of the bytes, in hexadecimal (decision 0009: new digests are SHA-512).
pub fn digest(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha512::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
