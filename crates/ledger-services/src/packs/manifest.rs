//! A pack's manifest: one TOML file, data only. Here it is read and its header checked. Its sections are kept as they
//! are; what a section may hold is the planner's to know (`plan.rs`), from the commands of the registry.

use std::fmt;
use toml::{Table, Value};

/// What is wrong in a manifest, and where (the fault of any file of the set-up: `ledger-control::files`).
pub use ledger_control::files::Fault;

/// What a pack brings: a domain, a country or a trade. Its rules are written in the layer of its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Domain,
    Country,
    Trade,
}

impl Kind {
    /// The layer of a pack's rules (M5): a domain pack writes module rules.
    pub fn layer(self) -> &'static str {
        match self {
            Kind::Domain => "module",
            Kind::Country => "country",
            Kind::Trade => "trade",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Domain => "domain",
            Kind::Country => "country",
            Kind::Trade => "trade",
        }
    }
}

/// A pack's version: `major.minor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let (major, minor) = text.split_once('.')?;
        let plain = |part: &str| {
            !part.is_empty() && part.len() <= 9 && part.bytes().all(|b| b.is_ascii_digit())
        };
        if !plain(major) || !plain(minor) {
            return None;
        }
        Some(Self {
            major: major.parse().ok()?,
            minor: minor.parse().ok()?,
        })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// A pack this one requires: its code, and `1.x` (any minor of that major) or `1.2` (that version only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    pub code: String,
    pub major: u32,
    pub minor: Option<u32>,
}

impl Requirement {
    pub fn is_met_by(&self, version: Version) -> bool {
        version.major == self.major && self.minor.is_none_or(|minor| minor == version.minor)
    }

    /// The range as the manifest writes it.
    pub fn range(&self) -> String {
        match self.minor {
            Some(minor) => format!("{}.{minor}", self.major),
            None => format!("{}.x", self.major),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub code: String,
    pub kind: Kind,
    pub version: Version,
    pub publisher: String,
    pub requires: Vec<Requirement>,
    /// The module a domain pack belongs to (M8, task 2c): only a module ships one, and its code is the module's name.
    pub module: Option<String>,
    /// A pack for tests, never for a real shop: its code begins with `ref-` (M8, task 7a).
    pub for_tests: bool,
}

/// Who reviewed a pack (M8, task 7a): a person with the profession for it, the day, and what they looked at. Only the file
/// says it, so a pack becomes reviewed by a new version and never by a setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    pub by: String,
    pub on: String,
    pub scope: String,
}

/// One section as the file has it: its name and its entries, in the file's order.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub name: String,
    pub entries: Vec<Table>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub header: Header,
    pub review: Option<Review>,
    /// The SHA-512 of the file's bytes, in hexadecimal.
    pub digest: String,
    pub sections: Vec<Section>,
}

/// How the code of a pack for tests begins: a business that holds one is known by it.
pub const FOR_TESTS: &str = "ref-";

/// A pack's code: lower-case letters, digits and hyphens, a letter first.
fn is_code(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && text.len() <= 64
}

impl Manifest {
    /// Read a manifest: the file as TOML, its header checked, its sections kept. Every fault of the header is given,
    /// not only the first.
    pub fn parse(text: &str) -> Result<Self, Vec<Fault>> {
        let table: Table = text.parse().map_err(|problem: toml::de::Error| {
            let line = problem
                .span()
                .map(|span| 1 + text[..span.start.min(text.len())].matches('\n').count())
                .unwrap_or(1);
            vec![Fault::new(
                "the file",
                "",
                format!("line {line}: it is not TOML: {}", problem.message()),
            )]
        })?;
        let mut faults = Vec::new();
        let header = match table.get("pack") {
            Some(Value::Table(pack)) => header(pack, &mut faults),
            Some(_) => {
                faults.push(Fault::new(
                    "pack",
                    "",
                    "[pack] is a table: code, kind, version, publisher, requires",
                ));
                None
            }
            None => {
                faults.push(Fault::new(
                    "pack",
                    "",
                    "there is no [pack]: every manifest begins with its header",
                ));
                None
            }
        };
        let review = table
            .get("review")
            .and_then(|value| review(value, &mut faults));
        let mut sections = Vec::new();
        for (name, value) in &table {
            if name == "pack" || name == "review" {
                continue;
            }
            // a module's content is filed under its name (M8, task 2c): [[stock.location_kinds]] is the section
            // `stock.location_kinds`
            if let Value::Table(module) = value {
                for (inner, value) in module {
                    section(
                        &format!("{name}.{inner}"),
                        value,
                        &mut sections,
                        &mut faults,
                    );
                }
                continue;
            }
            section(name, value, &mut sections, &mut faults);
        }
        match header {
            Some(header) if faults.is_empty() => Ok(Self {
                header,
                review,
                digest: digest(text.as_bytes()),
                sections,
            }),
            _ => Err(faults),
        }
    }
}

/// One section of the file, named as the file files it: a list of entries, or a fault.
fn section(name: &str, value: &Value, sections: &mut Vec<Section>, faults: &mut Vec<Fault>) {
    let entries: Option<Vec<Table>> = value
        .as_array()
        .and_then(|items| items.iter().map(|item| item.as_table().cloned()).collect());
    match entries {
        Some(entries) => sections.push(Section {
            name: name.to_string(),
            entries,
        }),
        None => faults.push(Fault::new(
            name,
            "",
            format!("a section is a list of entries: write [[{name}]]"),
        )),
    }
}

/// `[review]`: by, on and scope, all three and nothing else.
fn review(value: &Value, faults: &mut Vec<Fault>) -> Option<Review> {
    const KEYS: [&str; 3] = ["by", "on", "scope"];
    let before = faults.len();
    let mut fault = |what: String| faults.push(Fault::new("review", "", what));
    let Some(table) = value.as_table() else {
        fault("[review] is a table: by, on, scope".into());
        return None;
    };
    for key in table.keys() {
        if !KEYS.contains(&key.as_str()) {
            fault(format!(
                "{key}: a review has by, on and scope, nothing else"
            ));
        }
    }
    let mut said = KEYS.map(|key| {
        let text = table
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        if text.is_empty() {
            fault(format!(
                "{key}: a review names who made it (by), the day (on) and what they looked at (scope)"
            ));
        }
        text.to_string()
    });
    if !said[1].is_empty() && !is_day(&said[1]) {
        fault(format!(
            "on: a day, such as \"2027-01-31\", not {:?}",
            said[1]
        ));
    }
    let [by, on, scope] = &mut said;
    (faults.len() == before).then(|| Review {
        by: std::mem::take(by),
        on: std::mem::take(on),
        scope: std::mem::take(scope),
    })
}

/// Written as a day is, year first. Whether there is such a day, and that it isn't still to come, the database says at the
/// install, by the business's clock.
fn is_day(text: &str) -> bool {
    text.len() == 10
        && text.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

fn header(pack: &Table, faults: &mut Vec<Fault>) -> Option<Header> {
    let before = faults.len();
    let mut fault = |what: String| faults.push(Fault::new("pack", "", what));
    for key in pack.keys() {
        if ![
            "code",
            "kind",
            "version",
            "publisher",
            "requires",
            "module",
            "for_tests",
        ]
        .contains(&key.as_str())
        {
            fault(format!(
                "{key}: the header has code, kind, version, publisher, requires, module and for_tests, nothing else"
            ));
        }
    }
    let text = |key: &str| pack.get(key).and_then(Value::as_str);
    let code = match text("code") {
        Some(code) if is_code(code) => code.to_string(),
        _ => {
            fault(
                "code: a pack's code is lower-case letters, digits and hyphens, a letter first"
                    .into(),
            );
            String::new()
        }
    };
    let kind = match text("kind") {
        Some("domain") => Kind::Domain,
        Some("country") => Kind::Country,
        Some("trade") => Kind::Trade,
        _ => {
            fault("kind: a pack is of the kind domain, country or trade".into());
            Kind::Domain
        }
    };
    let version = match text("version").and_then(Version::parse) {
        Some(version) => version,
        None => {
            fault("version: a pack's version is major.minor, such as 1.0".into());
            Version { major: 0, minor: 0 }
        }
    };
    let publisher = match text("publisher") {
        Some(publisher) if !publisher.trim().is_empty() => publisher.to_string(),
        _ => {
            fault("publisher: a pack names who publishes it".into());
            String::new()
        }
    };
    let for_tests = match pack.get("for_tests") {
        None => false,
        Some(Value::Boolean(said)) => *said,
        Some(_) => {
            fault("for_tests: true or false".into());
            false
        }
    };
    if for_tests && !code.starts_with(FOR_TESTS) {
        fault(format!(
            "for_tests: the code of a pack for tests begins with {FOR_TESTS}"
        ));
    }
    let mut requires = Vec::new();
    match pack.get("requires") {
        None => {}
        Some(Value::Array(items)) => {
            for item in items {
                let code = item
                    .get("code")
                    .and_then(Value::as_str)
                    .filter(|code| is_code(code));
                let range = item
                    .get("version")
                    .and_then(Value::as_str)
                    .and_then(|range| {
                        let (major, minor) = range.split_once('.')?;
                        let major = Version::parse(&format!("{major}.0"))?.major;
                        if minor == "x" {
                            Some((major, None))
                        } else {
                            Some((major, Some(Version::parse(range)?.minor)))
                        }
                    });
                match (code, range) {
                    (Some(code), Some((major, minor))) => requires.push(Requirement {
                        code: code.to_string(),
                        major,
                        minor,
                    }),
                    _ => fault("requires: each is { code = \"a-pack\", version = \"1.x\" } or an exact version, \"1.2\"".into()),
                }
            }
        }
        Some(_) => {
            fault("requires: a list, such as [{ code = \"a-pack\", version = \"1.x\" }]".into())
        }
    }
    // the module a domain pack belongs to: its own code, as a module's name is (M8, task 2c)
    let module = match pack.get("module") {
        None => None,
        Some(Value::String(module)) if *module == code && kind == Kind::Domain => {
            Some(module.clone())
        }
        Some(_) => {
            fault(format!(
                "module: only a module's domain pack names a module, and its code is the module's name: kind = \"domain\", \
                 module = {code:?}"
            ));
            None
        }
    };
    (faults.len() == before).then_some(Header {
        code,
        kind,
        version,
        publisher,
        requires,
        module,
        for_tests,
    })
}

/// SHA-512 of the bytes, in hexadecimal (decision 0009), as every file of the set-up is digested.
pub(crate) use ledger_control::files::digest;
