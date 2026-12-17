//! The case file format.
//!
//! A case is one small, named proof: what is given, what happens, and what
//! the reply and the record must show. Cases are written before the code they
//! prove. They are read strictly: a case that contradicts itself is refused
//! here, before it can mislead a run.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// The error codes a reply may carry, each with the exit code that goes with it.
const ERROR_CODES: [(&str, u8); 6] = [
    ("error", 1),
    ("refused", 2),
    ("needs_approval", 3),
    ("invalid", 4),
    ("forbidden", 5),
    ("conflict", 6),
];
const HIGHEST_LEVEL: u8 = 4;
const HIGHEST_EXIT_CODE: u8 = 6;

/// One case, as written in a case file.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// An area and three digits, for example `KER-003`. Never reused.
    pub id: String,
    /// What the case proves, in one line.
    pub title: String,
    /// The requirement ids of the PRD that this case covers.
    pub covers: Vec<String>,
    /// The level of proof the case belongs to, 0 to 4.
    pub level: u8,
    /// The simulated world the case runs in, if it needs one.
    #[serde(default)]
    pub world: Option<String>,
    /// The state before the case.
    #[serde(default)]
    pub given: Given,
    /// What happens: one step or more.
    pub when: Vec<Step>,
    /// What the reply and the record must show.
    pub then: Then,
}

/// The state before a case.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Given {
    /// The seed of the simulated world.
    #[serde(default)]
    pub seed: Option<u64>,
    /// A named starting state of that world.
    #[serde(default)]
    pub state: Option<String>,
}

/// One step of a case.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// The arguments given to the command line, as one string.
    pub tql: String,
}

/// What must hold after the steps.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Then {
    /// The exit code of the last step, 0 to 6.
    pub exit_code: u8,
    /// The error the reply must carry, when the exit code is not 0.
    #[serde(default)]
    pub error: Option<ExpectedError>,
    /// `unchanged` when the record must be exactly as before.
    #[serde(default)]
    pub record: Option<String>,
}

/// The error a reply must carry.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedError {
    /// One of the six error codes.
    pub code: String,
    /// The rule that must be named, when a rule refuses.
    #[serde(default)]
    pub rule: Option<String>,
}

/// Why a case, or a directory of cases, could not be read.
#[derive(Debug, Clone, PartialEq)]
pub struct CaseError {
    /// The file the fault is in, when it is known.
    pub file: Option<PathBuf>,
    /// What is wrong, starting with the field at fault.
    pub message: String,
}

impl CaseError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            file: None,
            message: message.into(),
        }
    }

    fn in_file(mut self, file: &Path) -> Self {
        self.file = Some(file.to_path_buf());
        self
    }
}

impl fmt::Display for CaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.file {
            Some(file) => write!(f, "{}: {}", file.display(), self.message),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for CaseError {}

/// Read one case from the text of a case file.
pub fn parse_case(text: &str) -> Result<Case, CaseError> {
    let case: Case = toml::from_str(text).map_err(|e| CaseError::new(e.to_string()))?;
    validate(&case)?;
    Ok(case)
}

/// What a directory of case files holds: the cases that can be run, and the files that cannot be read.
#[derive(Debug, Clone, PartialEq)]
pub struct Scan {
    /// The well-formed cases, sorted by id.
    pub cases: Vec<Case>,
    /// One entry for each file that is not a well-formed case, in path order.
    pub broken: Vec<CaseError>,
}

/// Read every case file under a directory. A file that is not a well-formed case is listed as broken;
/// it does not stop the others from being read.
///
/// A file must be named after the id of its case, and an id may appear once.
pub fn scan_dir(dir: &Path) -> Result<Scan, CaseError> {
    let mut files = Vec::new();
    collect(dir, &mut files).map_err(|e| CaseError::new(e.to_string()).in_file(dir))?;
    files.sort();
    let mut by_id: BTreeMap<String, (PathBuf, Case)> = BTreeMap::new();
    let mut broken = Vec::new();
    for file in files {
        match read_case_file(&file, &by_id) {
            Ok(case) => {
                by_id.insert(case.id.clone(), (file, case));
            }
            Err(error) => broken.push(error),
        }
    }
    let cases = by_id.into_values().map(|(_, case)| case).collect();
    Ok(Scan { cases, broken })
}

fn read_case_file(
    file: &Path,
    seen: &BTreeMap<String, (PathBuf, Case)>,
) -> Result<Case, CaseError> {
    let text = fs::read_to_string(file).map_err(|e| CaseError::new(e.to_string()).in_file(file))?;
    let case = parse_case(&text).map_err(|e| e.in_file(file))?;
    if file.file_stem().and_then(|s| s.to_str()) != Some(case.id.as_str()) {
        return Err(
            CaseError::new(format!("id: the file must be named {}.toml", case.id)).in_file(file),
        );
    }
    if let Some((first, _)) = seen.get(&case.id) {
        let message = format!(
            "id: {} is used twice, here and in {}",
            case.id,
            first.display()
        );
        return Err(CaseError::new(message).in_file(file));
    }
    Ok(case)
}

/// Read every case file under a directory, sorted by id. Any file that is not a well-formed case is an error.
pub fn load_dir(dir: &Path) -> Result<Vec<Case>, CaseError> {
    let scan = scan_dir(dir)?;
    match scan.broken.into_iter().next() {
        Some(error) => Err(error),
        None => Ok(scan.cases),
    }
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(&path, files)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("toml") {
            files.push(path);
        }
    }
    Ok(())
}

fn validate(case: &Case) -> Result<(), CaseError> {
    if !is_case_id(&case.id) {
        return Err(CaseError::new(format!(
            "id: `{}` is not an area and three digits, such as KER-003",
            case.id
        )));
    }
    if case.title.trim().is_empty() {
        return Err(CaseError::new("title: a case says what it proves"));
    }
    if case.covers.is_empty() {
        return Err(CaseError::new(
            "covers: a case names at least one requirement",
        ));
    }
    if let Some(bad) = case.covers.iter().find(|c| !is_requirement_id(c)) {
        return Err(CaseError::new(format!(
            "covers: `{bad}` is not a requirement id, such as F-CM-1"
        )));
    }
    if case.level > HIGHEST_LEVEL {
        return Err(CaseError::new(format!(
            "level: {} is not a level from 0 to {HIGHEST_LEVEL}",
            case.level
        )));
    }
    if case.when.is_empty() {
        return Err(CaseError::new("when: a case needs at least one step"));
    }
    if case.when.iter().any(|step| step.tql.trim().is_empty()) {
        return Err(CaseError::new("when: a step is empty"));
    }
    validate_then(&case.then)
}

fn validate_then(then: &Then) -> Result<(), CaseError> {
    if then.exit_code > HIGHEST_EXIT_CODE {
        return Err(CaseError::new(format!(
            "then.exit_code: {} is not an exit code from 0 to {HIGHEST_EXIT_CODE}",
            then.exit_code
        )));
    }
    if let Some(record) = &then.record
        && record != "unchanged"
    {
        return Err(CaseError::new(format!(
            "then.record: `{record}` is not known; use `unchanged`"
        )));
    }
    match &then.error {
        None if then.exit_code == 0 => Ok(()),
        None => Err(CaseError::new(format!(
            "then.exit_code: {} is a failure, so the case must say which error it expects",
            then.exit_code
        ))),
        Some(error) => {
            let Some((_, exit)) = ERROR_CODES.iter().find(|(code, _)| *code == error.code) else {
                return Err(CaseError::new(format!(
                    "then.error.code: `{}` is not an error code",
                    error.code
                )));
            };
            if *exit != then.exit_code {
                return Err(CaseError::new(format!(
                    "then.exit_code: {} does not go with the error code `{}`, which exits with {exit}",
                    then.exit_code, error.code
                )));
            }
            Ok(())
        }
    }
}

/// An area of two to four capitals or digits starting with a capital, a dash, three digits.
fn is_case_id(id: &str) -> bool {
    let Some((area, number)) = id.split_once('-') else {
        return false;
    };
    (2..=4).contains(&area.len())
        && area.starts_with(|c: char| c.is_ascii_uppercase())
        && area
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        && number.len() == 3
        && number.chars().all(|c| c.is_ascii_digit())
}

/// `F-`, two capitals, a dash, a number: the form of a requirement id in the PRD.
fn is_requirement_id(id: &str) -> bool {
    let mut parts = id.split('-');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some("F"), Some(group), Some(number), None)
            if group.len() == 2
                && group.chars().all(|c| c.is_ascii_uppercase())
                && !number.is_empty()
                && number.chars().all(|c| c.is_ascii_digit())
    )
}
