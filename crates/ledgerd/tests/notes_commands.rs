//! Every `tql` line of the public notes and of the skill names a command that is there, with options it has (milestone M8). Two
//! commands in the notes didn't exist and six options were wrong.
//!
//! By rule, without a list of exceptions: a line is read from a block of code or from between backquotes; what stands in `<...>` is
//! a value; `...` leaves something out. A command or a read is one of this build's registry; `tql`'s own words are those its usage
//! names. An option is an input (its `_` written `-`; a list's also in the singular), or one of `tql`'s own.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The notes: README, CONTRIBUTING, the documents that aren't designs or decisions, and the agent's skill.
fn notes() -> Vec<PathBuf> {
    let root = root();
    let mut files = vec![
        root.join("README.md"),
        root.join("CONTRIBUTING.md"),
        root.join("agent/ledger/SKILL.md"),
    ];
    for entry in std::fs::read_dir(root.join("docs")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|end| end == "md") {
            files.push(path);
        }
    }
    files.sort();
    files
}

/// The lines of a note that call `tql`, each with its number: in a block, continued by a backslash or not, or between backquotes,
/// which may hold the end of one line and the beginning of the next.
fn lines(text: &str) -> Vec<(usize, String)> {
    let (mut found, mut block, mut open) = (Vec::new(), false, None::<(usize, String)>);
    let mut quoted = None::<(usize, String)>;
    for (n, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            block = !block;
            continue;
        }
        if !block {
            if line.trim().is_empty() {
                quoted = None; // a paragraph ends, and what was open in it
            }
            for (i, piece) in line.split('`').enumerate() {
                if i > 0 {
                    // a backquote stands here: it ends what is quoted, or begins it
                    quoted = match quoted.take() {
                        Some(done) => {
                            found.push(done);
                            None
                        }
                        None => Some((n + 1, String::new())),
                    };
                }
                if let Some((_, words)) = &mut quoted {
                    words.push_str(piece);
                }
            }
            if let Some((_, words)) = &mut quoted {
                words.push(' ');
            }
            continue;
        }
        let (from, mut whole) = open.take().unwrap_or((n + 1, String::new()));
        whole.push_str(line.trim_end().trim_end_matches('\\'));
        if line.trim_end().ends_with('\\') {
            whole.push(' ');
            open = Some((from, whole));
        } else {
            found.push((from, whole));
        }
    }
    found
}

/// The words after `tql` of a line that calls it, whatever stands before it (`VARIABLE=value`, a path); none when it doesn't, as
/// where a file of settings gives something the name (`tql = "..."`).
fn call(line: &str) -> Option<Vec<String>> {
    let line = line.split(" #").next().unwrap_or(line).trim();
    let words = words(line);
    let at = words
        .iter()
        .position(|word| word == "tql" || word.ends_with("/tql"))?;
    let called = words[..at].iter().all(|word| word.contains('='));
    let named = words.get(at + 1).is_some_and(|word| word == "=");
    (called && !named).then(|| words[at + 1..].to_vec())
}

/// A line's words as a shell reads them: quotes hold a word together, and so does `<...>`.
fn words(line: &str) -> Vec<String> {
    let (mut words, mut word, mut quote, mut angle) = (Vec::new(), String::new(), None, 0);
    for c in line.chars() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, ' ') if angle == 0 => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            _ => {
                angle += i32::from(c == '<') - i32::from(c == '>' && angle > 0);
                word.push(c);
            }
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

fn options(words: &[String]) -> impl Iterator<Item = String> + '_ {
    words
        .iter()
        .filter(|word| word.starts_with("--") && word.len() > 2)
        .map(|word| {
            word.trim_start_matches("--")
                .split('=')
                .next()
                .unwrap_or_default()
                .trim_end_matches(']')
                .to_string()
        })
}

/// `tql`'s own words and options, as its usage names them: `describe`, `apply`, `import upload`...
fn own() -> (BTreeMap<String, BTreeSet<String>>, BTreeSet<String>) {
    let out = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name("tql"))
        .env_clear()
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    let usage = text
        .split("usage: ")
        .nth(1)
        .expect("tql says its usage")
        .split("\",\"")
        .next()
        .unwrap()
        .replace("\\n", " ");
    let mut calls = usage.split("tql ").skip(1);
    // the first form is any command's: its options are everybody's
    let common = options(&words(&calls.next().unwrap().replace(['[', ']'], " "))).collect();
    let mut own: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for form in calls {
        let form = words(&form.replace(['[', ']', '|'], " "));
        let name: Vec<&str> = form
            .iter()
            .map(String::as_str)
            .take_while(|word| !word.starts_with(['-', '<']))
            .collect();
        own.entry(name.join(" "))
            .or_default()
            .extend(options(&form));
    }
    (own, common)
}

#[test]
fn every_command_of_the_notes_is_there_with_its_options() {
    let registry = support::registry();
    let known: BTreeMap<String, BTreeSet<String>> = registry
        .commands
        .iter()
        .chain(&registry.reads)
        .map(|info| {
            let inputs = info.inputs.iter().flat_map(|input| {
                let name = input.name.replace('_', "-");
                let one = name.strip_suffix('s').map(str::to_string);
                std::iter::once(name).chain(one)
            });
            (info.name.replace('.', " "), inputs.collect())
        })
        .collect();
    let (own, common) = own();
    assert!(
        own.contains_key("describe") && common.contains("key"),
        "{own:?} {common:?}"
    );
    let (mut read, mut wrong) = (0, Vec::new());
    for path in notes() {
        let text = std::fs::read_to_string(&path).unwrap();
        for (n, line) in lines(&text) {
            let Some(words) = call(&line) else { continue };
            if words.is_empty() {
                continue; // the program's name alone
            }
            read += 1;
            let place = format!(
                "{}:{n}: {}",
                path.file_name().unwrap().to_string_lossy(),
                line.trim()
            );
            let name = |count: usize| {
                words
                    .iter()
                    .take(count)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .replace('.', " ")
            };
            // the longest name that is one: `import upload` before `import`
            let Some(inputs) = [2, 1]
                .iter()
                .find_map(|count| known.get(&name(*count)).or_else(|| own.get(&name(*count))))
            else {
                if !words[0].starts_with(['<', '.']) {
                    wrong.push(format!("{place}\n    no such command"));
                }
                continue;
            };
            let ours = own.get(&name(2)).or_else(|| own.get(&name(1)));
            for option in options(&words) {
                let there = inputs.contains(&option)
                    || common.contains(&option)
                    || ours.is_some_and(|ours| ours.contains(&option));
                if !there && !option.contains('<') {
                    wrong.push(format!("{place}\n    no such option: --{option}"));
                }
            }
        }
    }
    assert!(
        read > 100,
        "the notes have more than a hundred such lines: {read} read"
    );
    assert!(
        wrong.is_empty(),
        "{} of {read}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
