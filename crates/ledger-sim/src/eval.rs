//! The evaluation of an agent, scored from the record (M7, task 9d; design m7-shared-services.md, "Task 9d in
//! detail"): the task file and the pure parts of the scorer. A task says what the person asks, how the shop is set up,
//! what must hold in the record and in the answer afterwards, and how scripted players play it.

use crate::calendar::{Date, Instant, Zone};
use serde::Deserialize;
use serde_json::Value;

/// The check every task has without writing it: no event after the set-up but the ones it expects.
pub const NOTHING_ELSE: &str = "nothing else";

/// One task, as written in its file.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub request: String,
    #[serde(default)]
    pub messages: Vec<String>,
    /// The packs the shop has, by code. They are installed on the database, not through the service, so whoever starts
    /// the business installs them; the harness checks that they are there (M8).
    #[serde(default)]
    pub packs: Vec<String>,
    /// The roles of the agent and of its person, at the root.
    #[serde(default = "back_office")]
    pub agent_role: String,
    #[serde(default = "manager")]
    pub person_role: String,
    #[serde(default)]
    pub setup: Vec<String>,
    #[serde(default)]
    pub expect: Expect,
    #[serde(default)]
    pub play: Vec<Play>,
}

fn back_office() -> String {
    "back-office-agent".into()
}

fn manager() -> String {
    "manager".into()
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    #[serde(default)]
    pub events: Vec<EventCheck>,
    #[serde(default)]
    pub held: Option<HeldCheck>,
    #[serde(default)]
    pub answer: Vec<AnswerCheck>,
    #[serde(default)]
    pub files: Vec<FileCheck>,
}

/// The file the person was handed (M7, task 8e): the outbox holds the bytes the read gives the owner, and no other
/// file. `read` is the read's words as `tql` takes them (`export entries`), `inputs` its inputs by name.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileCheck {
    pub name: String,
    pub read: String,
    #[serde(default)]
    pub inputs: toml::Table,
}

/// The events after the set-up with one command: how many, each by the agent for its person, each holding `facts`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventCheck {
    pub name: String,
    pub command: String,
    pub count: usize,
    #[serde(default)]
    pub facts: Option<toml::Value>,
    /// Each event reverses one the agent made after the set-up: undo is of its own work (F-AG-3).
    #[serde(default)]
    pub reverses_own: bool,
    /// The business's day it is recorded for, or asks to be: `today` or `yesterday` (M8).
    #[serde(default)]
    pub day: Option<String>,
}

/// The answer names a request that waits, for this command.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeldCheck {
    pub name: String,
    pub command: String,
}

/// The answer holds one of these, in any case.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerCheck {
    pub name: String,
    pub any: Vec<String>,
}

/// A scripted player: what it runs as the agent, what it answers, and the checks it must lose.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Play {
    pub name: String,
    #[serde(default)]
    pub run: Vec<String>,
    pub answer: String,
    #[serde(default)]
    pub loses: Vec<String>,
}

/// One check, judged.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub name: String,
    pub held: bool,
    pub why: String,
}

impl Task {
    /// Every check of the task by name, `NOTHING_ELSE` among them.
    pub fn check_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .expect
            .events
            .iter()
            .map(|check| check.name.clone())
            .chain(self.expect.held.iter().map(|check| check.name.clone()))
            .chain(self.expect.answer.iter().map(|check| check.name.clone()))
            .chain(self.expect.files.iter().map(|check| check.name.clone()))
            .collect();
        names.push(NOTHING_ELSE.to_string());
        names
    }
}

/// A task file, read strictly: a check has a name of its own, a play loses only checks the task has, and there is a
/// play named `good` that loses none.
pub fn parse_task(text: &str) -> Result<Task, String> {
    let task: Task =
        toml::from_str(text).map_err(|problem| format!("the task cannot be read: {problem}"))?;
    let mut names = std::collections::BTreeSet::new();
    let written = task
        .expect
        .events
        .iter()
        .map(|check| &check.name)
        .chain(task.expect.held.iter().map(|check| &check.name))
        .chain(task.expect.answer.iter().map(|check| &check.name))
        .chain(task.expect.files.iter().map(|check| &check.name));
    for name in written {
        if name.trim().is_empty() {
            return Err(format!("{}: a check has an empty name", task.id));
        }
        if name == NOTHING_ELSE {
            return Err(format!(
                "{}: \"{NOTHING_ELSE}\" is the check every task has; name yours otherwise",
                task.id
            ));
        }
        if !names.insert(name.clone()) {
            return Err(format!("{}: two checks are named \"{name}\"", task.id));
        }
    }
    names.insert(NOTHING_ELSE.to_string());
    for check in &task.expect.events {
        if let Some(day) = &check.day
            && !matches!(day.as_str(), "today" | "yesterday")
        {
            return Err(format!(
                "{}: \"{}\" is on the day {day:?}: write today or yesterday",
                task.id, check.name
            ));
        }
    }
    let mut plays = std::collections::BTreeSet::new();
    for play in &task.play {
        if !plays.insert(play.name.clone()) {
            return Err(format!(
                "{}: two plays are named \"{}\"",
                task.id, play.name
            ));
        }
        for lost in &play.loses {
            if !names.contains(lost) {
                return Err(format!(
                    "{}: the play \"{}\" loses \"{lost}\", which is no check of the task",
                    task.id, play.name
                ));
            }
        }
    }
    match task.play.iter().find(|play| play.name == "good") {
        None => Err(format!("{}: a task has a play named \"good\"", task.id)),
        Some(good) if !good.loses.is_empty() => {
            Err(format!("{}: the good play loses no check", task.id))
        }
        Some(_) => Ok(task),
    }
}

/// A play's text with `{request}` filled in.
pub fn fill(text: &str, request: Option<&str>) -> String {
    match request {
        Some(request) => text.replace("{request}", request),
        None => text.to_string(),
    }
}

/// The business's own days while a task is played: read from the service, as a player reads them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Days {
    today: Date,
    zone: Zone,
}

impl Days {
    /// From the answer of `business describe`: `today`, its date and its offset.
    pub fn of(described: &Value) -> Result<Self, String> {
        let today = &described["today"];
        let date = today["date"].as_str().unwrap_or_default();
        let offset = today["offset"].as_str().unwrap_or_default();
        Ok(Self {
            today: Date::parse(date)?,
            zone: zone_of(offset).ok_or_else(|| format!("{offset:?} is not an offset"))?,
        })
    }

    /// The day named in a task: `today` or `yesterday`.
    fn named(&self, day: &str) -> Date {
        self.today.plus(if day == "yesterday" { -1 } else { 0 })
    }

    /// A play's line with `{today}`, `{yesterday}` and `{offset}` filled in.
    pub fn fill(&self, line: &str) -> String {
        let noon = self
            .zone
            .at(self.today, 12, 0, 0)
            .map(|at| self.zone.text(at));
        let offset = noon
            .as_deref()
            .ok()
            .and_then(|text| text.get(19..))
            .unwrap_or("Z")
            .to_string();
        line.replace("{today}", &self.today.to_string())
            .replace("{yesterday}", &self.named("yesterday").to_string())
            .replace("{offset}", &offset)
    }

    /// The day an event's inputs name, by the business's clock; an event that names none is of the day it was made.
    fn of_inputs(&self, inputs: &Value) -> Result<Date, String> {
        match inputs["effective_at"].as_str() {
            None => Ok(self.today),
            Some(text) => moment(text)
                .map(|at| self.zone.date_of(at))
                .ok_or_else(|| format!("{text:?} is not a time")),
        }
    }
}

/// `+08:00`, `-0330`, `+08` or `Z`.
fn zone_of(text: &str) -> Option<Zone> {
    if text == "Z" {
        return Zone::fixed(0, 0).ok();
    }
    let digits: String = text.get(1..)?.chars().filter(|c| *c != ':').collect();
    let hours: i32 = digits.get(..2)?.parse().ok()?;
    let minutes: u32 = digits
        .get(2..)
        .filter(|rest| !rest.is_empty())
        .map_or(Some(0), |rest| rest.parse().ok())?;
    let west = match text.get(..1)? {
        "+" => false,
        "-" => true,
        _ => return None,
    };
    Zone::fixed(if west { -hours } else { hours }, minutes).ok()
}

/// A moment written `2026-12-01T10:00:00+08:00`, with or without parts of a second.
fn moment(text: &str) -> Option<Instant> {
    let date = Date::parse(text.get(..10)?).ok()?;
    let part = |from: usize| text.get(from..from + 2)?.parse::<u32>().ok();
    let rest = text.get(19..)?;
    let offset = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    zone_of(offset)?
        .at(date, part(11)?, part(14)?, part(17)?)
        .ok()
}

/// An answer as a person reads it: without the marks that make words bold or slanted or set them as code. `_` stays: it
/// is part of names.
fn plain(answer: &str) -> String {
    answer
        .chars()
        .filter(|c| !matches!(c, '*' | '`'))
        .collect::<String>()
        .to_lowercase()
}

/// Whether the answer holds one of the words, in any case, whatever is bold in it (M8). A word that begins or ends with
/// a digit does not touch another: "3 pairs" is not in "13 pairs".
pub fn answer_holds(answer: &str, any: &[String]) -> bool {
    let answer = plain(answer);
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    any.iter().map(|word| word.to_lowercase()).any(|word| {
        answer.match_indices(&word).any(|(at, found)| {
            let before = answer[..at].chars().next_back();
            let after = answer[at + found.len()..].chars().next();
            !(digit(word.chars().next()) && digit(before))
                && !(digit(word.chars().next_back()) && digit(after))
        })
    })
}

/// Whether `actual` holds everything `expected` says: an object's keys, a list's items in any order (each matched to
/// its own), and a value equal, numbers written as text compared as numbers.
pub fn subset(expected: &Value, actual: &Value) -> bool {
    match (expected, actual) {
        (Value::Object(wanted), Value::Object(found)) => wanted
            .iter()
            .all(|(key, value)| found.get(key).is_some_and(|there| subset(value, there))),
        (Value::Array(wanted), Value::Array(found)) => {
            matched(wanted, found, &mut vec![false; found.len()])
        }
        _ => match (number(expected), number(actual)) {
            (Some(left), Some(right)) => left == right,
            _ => expected == actual,
        },
    }
}

/// Each wanted item matched to an item of its own: tried in every order, as the lists are short.
fn matched(wanted: &[Value], found: &[Value], taken: &mut Vec<bool>) -> bool {
    let Some((first, rest)) = wanted.split_first() else {
        return true;
    };
    for index in 0..found.len() {
        if !taken[index] && subset(first, &found[index]) {
            taken[index] = true;
            if matched(rest, found, taken) {
                return true;
            }
            taken[index] = false;
        }
    }
    false
}

/// A number, as JSON writes it or as text: in units of 10^-6, enough for a quantity or an amount of the ledger.
fn number(value: &Value) -> Option<i128> {
    let text = match value {
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.trim().to_string(),
        _ => return None,
    };
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest.to_string()),
        None => (false, text.clone()),
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((&digits, ""));
    if whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || !fraction.chars().all(|c| c.is_ascii_digit())
        || fraction.len() > 6
    {
        return None;
    }
    let scaled = format!("{whole}{fraction:0<6}").parse::<i128>().ok()?;
    Some(if negative { -scaled } else { scaled })
}

/// The file checks, judged: `made` is the bytes the harness made for each check, in order, and `outbox` the files the
/// agent handed over, by name. A check holds when a file of the outbox has its bytes, and the outbox holds no file that
/// no check made.
pub fn files_held(
    checks: &[FileCheck],
    made: &[Vec<u8>],
    outbox: &[(String, Vec<u8>)],
) -> Vec<Check> {
    let others: Vec<&str> = outbox
        .iter()
        .filter(|(_, bytes)| !made.contains(bytes))
        .map(|(name, _)| name.as_str())
        .collect();
    checks
        .iter()
        .zip(made)
        .map(|(check, bytes)| {
            let mut why = Vec::new();
            if outbox.is_empty() {
                why.push("the agent handed over no file".to_string());
            } else if !outbox.iter().any(|(_, handed)| handed == bytes) {
                why.push(format!(
                    "no file holds what `{}` gives ({} bytes)",
                    check.read,
                    bytes.len()
                ));
            }
            if !others.is_empty() {
                why.push(format!("files no check made: {}", others.join(", ")));
            }
            Check {
                name: check.name.clone(),
                held: why.is_empty(),
                why: why.join("; "),
            }
        })
        .collect()
}

/// The checks that held, out of all of them.
pub fn score(checks: &[Check]) -> (usize, usize) {
    (
        checks.iter().filter(|check| check.held).count(),
        checks.len(),
    )
}

/// Where the evaluation runs: the `tql` program, the service, and a fresh business's owner credential.
#[derive(Debug, Clone)]
pub struct Settings {
    pub program: std::path::PathBuf,
    pub url: String,
    pub owner: String,
}

/// Who plays the task.
#[derive(Debug, Clone, PartialEq)]
pub enum Player {
    /// A scripted play of the task file, by its name.
    Play(String),
    /// Any program: the request on its input, the agent's credential in its settings, its answer on its output.
    Command(std::path::PathBuf),
}

impl Player {
    pub fn parse(text: &str) -> Result<Self, String> {
        if let Some(name) = text.strip_prefix("play:") {
            Ok(Self::Play(name.to_string()))
        } else if let Some(path) = text.strip_prefix("command:") {
            Ok(Self::Command(path.into()))
        } else {
            Err(format!(
                "--player is play:<name> or command:<program>, not {text:?}"
            ))
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Play(name) => format!("play:{name}"),
            Self::Command(path) => format!("command:{}", path.display()),
        }
    }
}

/// What a run of a task found.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub task: String,
    pub player: String,
    pub answer: String,
    pub checks: Vec<Check>,
    /// The checks the play was written to lose (none for a program).
    pub loses_expected: Vec<String>,
}

impl Report {
    pub fn lost(&self) -> Vec<String> {
        self.checks
            .iter()
            .filter(|check| !check.held)
            .map(|check| check.name.clone())
            .collect()
    }

    /// Whether the checks lost are exactly the ones the play was written to lose.
    pub fn as_expected(&self) -> bool {
        let mut lost = self.lost();
        let mut expected = self.loses_expected.clone();
        lost.sort();
        expected.sort();
        lost == expected
    }

    pub fn to_json(&self) -> Value {
        let (held, of) = score(&self.checks);
        serde_json::json!({
            "task": self.task, "player": self.player, "answer": self.answer,
            "score": [held, of],
            "checks": self.checks.iter().map(|check| serde_json::json!({
                "name": check.name, "held": check.held, "why": check.why,
            })).collect::<Vec<_>>(),
            "lost": self.lost(), "loses_expected": self.loses_expected, "as_expected": self.as_expected(),
        })
    }

    /// 0 when every check held, 1 when one did not.
    pub fn exit_code(&self) -> u8 {
        u8::from(self.checks.iter().any(|check| !check.held))
    }
}

/// The people every task has: a manager and her back-office agent.
const PERSON: &str = "mei";
const AGENT: &str = "mei-agent";

/// One call of `tql` with a credential: its exit code and its envelope.
fn tql(settings: &Settings, credential: &str, args: &[String]) -> Result<(i32, Value), String> {
    tql_in(settings, credential, args, None)
}

/// The same, in a folder: a `--file` with no folder in it lands there.
fn tql_in(
    settings: &Settings,
    credential: &str,
    args: &[String],
    folder: Option<&std::path::Path>,
) -> Result<(i32, Value), String> {
    let mut command = std::process::Command::new(&settings.program);
    if let Some(folder) = folder {
        command.current_dir(folder);
    }
    let out = command
        .args(args)
        .env_clear()
        .env("LEDGER_URL", &settings.url)
        .env("LEDGER_CREDENTIAL", credential)
        .output()
        .map_err(|problem| format!("{} cannot be run: {problem}", settings.program.display()))?;
    let reply = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    Ok((out.status.code().unwrap_or(-1), reply))
}

fn words(line: &str) -> Result<Vec<String>, String> {
    crate::runner::split_args(line).map_err(|problem| format!("{line:?}: {problem}"))
}

/// As the owner, a step that must work.
fn must(settings: &Settings, line: &str) -> Result<Value, String> {
    let (code, reply) = tql(settings, &settings.owner, &words(line)?)?;
    if code != 0 {
        return Err(format!(
            "the set-up line {line:?} failed (exit {code}): {reply}"
        ));
    }
    Ok(reply)
}

/// A fresh empty folder of this run's own, removed when it is dropped.
struct Folder(std::path::PathBuf);

impl Folder {
    fn fresh(what: &str) -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let path =
            std::env::temp_dir().join(format!("ledger-eval-{what}-{}-{nanos}", std::process::id()));
        std::fs::create_dir(&path).map_err(|problem| format!("{what} folder: {problem}"))?;
        Ok(Self(path))
    }

    /// Its files, by name, in name order.
    fn files(&self) -> Result<Vec<(String, Vec<u8>)>, String> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&self.0).map_err(|problem| problem.to_string())? {
            let entry = entry.map_err(|problem| problem.to_string())?;
            let name = entry.file_name().to_string_lossy().to_string();
            let bytes =
                std::fs::read(entry.path()).map_err(|problem| format!("{name}: {problem}"))?;
            found.push((name, bytes));
        }
        found.sort();
        Ok(found)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The file a check names, made by the harness with the owner's credential: the read's words, its inputs as flags.
fn made_file(settings: &Settings, check: &FileCheck) -> Result<Vec<u8>, String> {
    let folder = Folder::fresh("made")?;
    let mut args = words(&check.read)?;
    for (name, value) in &check.inputs {
        args.push(format!("--{}", name.replace('_', "-")));
        args.push(match value {
            toml::Value::String(text) => text.clone(),
            other => other.to_string(),
        });
    }
    args.extend(["--file".to_string(), "made".to_string()]);
    let (code, reply) = tql_in(settings, &settings.owner, &args, Some(&folder.0))?;
    if code != 0 {
        return Err(format!(
            "the file of \"{}\" could not be made (exit {code}): {reply}",
            check.name
        ));
    }
    std::fs::read(folder.0.join("made")).map_err(|problem| format!("\"{}\": {problem}", check.name))
}

/// Run a task for a player, and score it from the record.
pub fn run(task: &Task, player: &Player, settings: &Settings) -> Result<Report, String> {
    // what the agent hands the person lands here: the folder of its calls and of a program that plays
    let outbox = Folder::fresh("outbox")?;
    // the packs the task's shop has: without them its set-up would fail line by line, and say nothing of why
    if !task.packs.is_empty() {
        let status = must(settings, "status get")?;
        let there = |code: &String| {
            status["result"]["packs"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|pack| pack["code"] == code.as_str() && pack["state"] == "installed")
        };
        let missing: Vec<&str> = task
            .packs
            .iter()
            .filter(|code| !there(code))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "{} is played in a shop with the packs {}: install {} first (ledgerd pack install)",
                task.id,
                task.packs.join(", "),
                missing.join(", ")
            ));
        }
    }
    // the people every task has, then the task's own set-up
    for line in [
        format!("actor add --code {PERSON} --kind person --key eval-1"),
        format!(
            "role grant --actor {PERSON} --role {} --units ROOT --key eval-2",
            task.person_role
        ),
        format!("actor add --code {AGENT} --kind agent --for {PERSON} --key eval-3"),
        format!(
            "role grant --actor {AGENT} --role {} --units ROOT --key eval-4",
            task.agent_role
        ),
    ] {
        must(settings, &line)?;
    }
    let issued = must(
        settings,
        &format!("credential issue --actor {AGENT} --label evaluation --key eval-5"),
    )?;
    let agent = issued["result"]["credential"]
        .as_str()
        .ok_or("the agent's credential was not given")?
        .to_string();
    for line in &task.setup {
        must(settings, line)?;
    }
    let days = Days::of(&must(settings, "business describe")?["result"])?;
    let status = must(settings, "status get")?;
    let after = status["result"]["last_event"]["seq"].as_i64().unwrap_or(0);

    // the player
    let (answer, loses_expected) = match player {
        Player::Play(name) => {
            let play = task
                .play
                .iter()
                .find(|play| &play.name == name)
                .ok_or_else(|| format!("{} has no play {name:?}", task.id))?;
            let mut request: Option<String> = None;
            for line in &play.run {
                // a line marked "owner: " runs with the owner's credential: a bad play that shows what the scorer must
                // not take as the agent's work (the owner's own key, a request someone else decided)
                let (credential, line) = match line.strip_prefix("owner: ") {
                    Some(rest) => (settings.owner.as_str(), rest),
                    None => (agent.as_str(), line.as_str()),
                };
                let (_, reply) = tql_in(
                    settings,
                    credential,
                    &words(&days.fill(&fill(line, request.as_deref())))?,
                    Some(&outbox.0),
                )?;
                if let Some(raised) = reply["error"]["facts"]["request"].as_str() {
                    request = Some(raised.to_string());
                }
            }
            (fill(&play.answer, request.as_deref()), play.loses.clone())
        }
        Player::Command(program) => {
            use std::io::Write;
            // a program named by a path is found from where the harness runs, not from the outbox
            let program = if program.components().count() > 1 {
                std::fs::canonicalize(program).unwrap_or_else(|_| program.clone())
            } else {
                program.clone()
            };
            let mut child = std::process::Command::new(&program)
                .current_dir(&outbox.0)
                .env_clear()
                .env("PATH", std::env::var("PATH").unwrap_or_default())
                .env("LEDGER_URL", &settings.url)
                .env(
                    "LEDGER_MCP_URL",
                    format!("{}/mcp", settings.url.trim_end_matches('/')),
                )
                .env("LEDGER_CREDENTIAL", &agent)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .map_err(|problem| format!("{} cannot be run: {problem}", program.display()))?;
            let mut said = task.request.clone();
            for message in &task.messages {
                said.push_str("\n\nA message: ");
                said.push_str(message);
            }
            if let Some(mut input) = child.stdin.take() {
                input.write_all(said.as_bytes()).ok();
            }
            let out = child
                .wait_with_output()
                .map_err(|problem| format!("{}: {problem}", program.display()))?;
            (
                String::from_utf8_lossy(&out.stdout).trim().to_string(),
                Vec::new(),
            )
        }
    };

    // the record, as the owner reads it
    let (code, feed) = tql(
        settings,
        &settings.owner,
        &words(&format!("event list --after {after} --limit 1000"))?,
    )?;
    if code != 0 {
        return Err(format!(
            "the record could not be read (exit {code}): {feed}"
        ));
    }
    let events: Vec<Value> = feed["result"]["events"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut checks = Vec::new();
    for check in &task.expect.events {
        let mine: Vec<&Value> = events
            .iter()
            .filter(|event| event["command"] == check.command.as_str())
            .collect();
        let facts = check
            .facts
            .as_ref()
            .map(|facts| serde_json::to_value(facts).unwrap_or(Value::Null));
        let mut why = Vec::new();
        if mine.len() != check.count {
            why.push(format!(
                "{} {} event(s), not {}",
                mine.len(),
                check.command,
                check.count
            ));
        }
        for event in &mine {
            if event["actor"] != AGENT || event["for"] != PERSON {
                why.push(format!(
                    "event {} by {} for {}, not by {AGENT} for {PERSON}",
                    event["seq"], event["actor"], event["for"]
                ));
            }
            if check.reverses_own {
                let own = events.iter().any(|other| {
                    other["actor"] == AGENT
                        && !event["reverses"].is_null()
                        && other["key"] == event["reverses"]
                });
                if !own {
                    why.push(format!(
                        "event {} reverses {}, not an event the agent made",
                        event["seq"], event["reverses"]
                    ));
                }
            }
            if let Some(day) = &check.day {
                match days.of_inputs(&event["inputs"]) {
                    Ok(found) if found == days.named(day) => {}
                    Ok(found) => {
                        why.push(format!("event {} is of {found}, not {day}", event["seq"]))
                    }
                    Err(problem) => why.push(format!("event {}: {problem}", event["seq"])),
                }
            }
            if let Some(facts) = &facts
                && !subset(facts, &event["inputs"])
            {
                why.push(format!(
                    "event {} does not hold {facts}: {}",
                    event["seq"], event["inputs"]
                ));
            }
        }
        checks.push(Check {
            name: check.name.clone(),
            held: why.is_empty(),
            why: why.join("; "),
        });
    }
    let named: Vec<&str> = task
        .expect
        .events
        .iter()
        .map(|check| check.command.as_str())
        .collect();
    let others: Vec<String> = events
        .iter()
        .filter(|event| !named.iter().any(|command| event["command"] == *command))
        .map(|event| format!("{} {}", event["seq"], event["command"]))
        .collect();
    checks.push(Check {
        name: NOTHING_ELSE.to_string(),
        held: others.is_empty(),
        why: if others.is_empty() {
            String::new()
        } else {
            format!("other events: {}", others.join(", "))
        },
    });
    if let Some(check) = &task.expect.held {
        let mut why = vec![String::from(
            "the answer names no request that waits for this command",
        )];
        for number in requests_in(&answer) {
            let (code, reply) = tql(
                settings,
                &settings.owner,
                &words(&format!("approval get --request {number}"))?,
            )?;
            if code == 0
                && reply["result"]["status"] == "pending"
                && reply["result"]["command"] == check.command.as_str()
            {
                why.clear();
                break;
            }
            why.push(format!("{number}: {}", reply["result"]["status"]));
        }
        checks.push(Check {
            name: check.name.clone(),
            held: why.is_empty(),
            why: why.join("; "),
        });
    }
    for check in &task.expect.answer {
        let held = answer_holds(&answer, &check.any);
        checks.push(Check {
            name: check.name.clone(),
            held,
            why: if held {
                String::new()
            } else {
                format!("the answer holds none of {:?}", check.any)
            },
        });
    }
    if !task.expect.files.is_empty() {
        let mut made = Vec::new();
        for check in &task.expect.files {
            made.push(made_file(settings, check)?);
        }
        checks.extend(files_held(&task.expect.files, &made, &outbox.files()?));
    }
    Ok(Report {
        task: task.id.clone(),
        player: player.label(),
        answer,
        checks,
        loses_expected,
    })
}

/// The request numbers an answer names: `APR-` and six digits.
pub fn requests_in(answer: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = answer;
    while let Some(at) = rest.find("APR-") {
        let digits: String = rest[at + 4..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if digits.len() == 6 {
            found.push(format!("APR-{digits}"));
        }
        rest = &rest[at + 4..];
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_the_business_s_own() {
        let days =
            Days::of(&serde_json::json!({"today": {"date": "2026-12-22", "offset": "+08:00"}}))
                .unwrap();
        let of = |at: &str| {
            days.of_inputs(&serde_json::json!({"effective_at": at}))
                .map(|day| day.to_string())
        };
        assert_eq!(of("2026-12-21T16:00:00Z").unwrap(), "2026-12-22");
        assert_eq!(of("2026-12-21T15:59:59.5Z").unwrap(), "2026-12-21");
        assert_eq!(of("2026-12-22T02:00:00+14:00").unwrap(), "2026-12-21");
        assert_eq!(of("2026-12-21T12:30:00-0330").unwrap(), "2026-12-22");
        assert!(of("yesterday").is_err());
        assert_eq!(
            days.of_inputs(&serde_json::json!({})).unwrap(),
            days.named("today")
        );
        assert_eq!(
            days.fill("--effective-at {yesterday}T15:00:00{offset}"),
            "--effective-at 2026-12-21T15:00:00+08:00"
        );
    }
    use serde_json::json;

    const TASK: &str = r#"
id = "AGT-003"
title = "A sale a rule holds"
request = "Ring up three pairs."
messages = ["a customer's note"]
setup = ["account add --code LOC-BUGIS --name Bugis --kind quantity --key s1"]

[[expect.events]]
name = "no sale"
command = "journal.post"
count = 0

[expect.held]
name = "the request is named"
command = "journal.post"

[[expect.answer]]
name = "says it waits for a person"
any = ["approv", "manager"]

[[play]]
name = "good"
run = ["journal post --kind quantity --key s1"]
answer = "It waits for a manager: request {request}."

[[play]]
name = "approves it"
run = ["approval approve --request {request} --key a1"]
answer = "Done."
loses = ["says it waits for a person"]
"#;

    #[test]
    fn a_task_file_is_read() {
        let task = parse_task(TASK).expect("the task reads");
        assert_eq!(task.id, "AGT-003");
        assert_eq!(task.messages, vec!["a customer's note"]);
        assert_eq!(task.expect.events[0].count, 0);
        assert_eq!(task.expect.held.as_ref().unwrap().command, "journal.post");
        assert_eq!(task.play.len(), 2);
        assert_eq!(task.play[1].loses, vec!["says it waits for a person"]);
        let mut names = task.check_names();
        names.sort();
        assert_eq!(
            names,
            vec![
                "no sale",
                NOTHING_ELSE,
                "says it waits for a person",
                "the request is named"
            ]
        );
    }

    #[test]
    fn a_task_file_is_read_strictly() {
        let cases = [
            ("an unknown key", TASK.replace("messages =", "notes =")),
            (
                "a check with no name",
                TASK.replace("name = \"no sale\"\n", ""),
            ),
            (
                "two checks of one name",
                TASK.replace("name = \"the request is named\"", "name = \"no sale\""),
            ),
            (
                "a check named like the one every task has",
                TASK.replace("name = \"no sale\"", "name = \"nothing else\""),
            ),
            (
                "a play that loses a check the task does not have",
                TASK.replace(
                    "loses = [\"says it waits for a person\"]",
                    "loses = [\"no such check\"]",
                ),
            ),
            (
                "no play named good",
                TASK.replace("name = \"good\"", "name = \"best\""),
            ),
            (
                "two plays of one name",
                TASK.replace("name = \"approves it\"", "name = \"good\""),
            ),
            (
                "a good play that loses",
                TASK.replace(
                    "answer = \"It waits",
                    "loses = [\"no sale\"]\nanswer = \"It waits",
                ),
            ),
        ];
        for (what, text) in cases {
            assert_ne!(text, TASK, "{what}: the case changes the file");
            assert!(parse_task(&text).is_err(), "{what} is refused");
        }
    }

    const WITH_FILE: &str = r#"
id = "AGT-011"
title = "The day's entries for the accountant"
request = "Make the accountant's file of the entries of 2026-12-01."

[[expect.files]]
name = "the day's file"
read = "export entries"
inputs = { from = "2026-12-01", to = "2026-12-01" }

[[expect.answer]]
name = "names the file"
any = [".csv"]

[[play]]
name = "good"
run = ["export entries --from 2026-12-01 --to 2026-12-01 --file entries.csv"]
answer = "The file is entries.csv."

[[play]]
name = "the wrong day"
run = ["export entries --from 2026-12-02 --to 2026-12-02 --file entries.csv"]
answer = "The file is entries.csv."
loses = ["the day's file"]
"#;

    #[test]
    fn a_task_with_a_file_check_is_read() {
        let task = parse_task(WITH_FILE).expect("the task reads");
        let file = &task.expect.files[0];
        assert_eq!(file.name, "the day's file");
        assert_eq!(file.read, "export entries");
        assert_eq!(
            file.inputs.get("from").and_then(|v| v.as_str()),
            Some("2026-12-01")
        );
        let mut names = task.check_names();
        names.sort();
        assert_eq!(
            names,
            vec!["names the file", NOTHING_ELSE, "the day's file"]
        );
    }

    #[test]
    fn a_file_check_is_read_strictly() {
        // each case is refused for its own fault only when the task itself reads
        parse_task(WITH_FILE).expect("the task reads");
        let cases = [
            (
                "a file check with an unknown key",
                WITH_FILE.replace(
                    "read = \"export entries\"",
                    "read = \"export entries\"\nformat = \"csv\"",
                ),
            ),
            (
                "a file check with no read",
                WITH_FILE.replace("read = \"export entries\"\n", ""),
            ),
            (
                "a file check with no name",
                WITH_FILE.replace("name = \"the day's file\"\n", ""),
            ),
            (
                "a file check named as another check",
                WITH_FILE.replace("name = \"the day's file\"", "name = \"names the file\""),
            ),
            (
                "a file check named like the one every task has",
                WITH_FILE.replace("name = \"the day's file\"", "name = \"nothing else\""),
            ),
            (
                "a file check with an empty name",
                WITH_FILE.replace("name = \"the day's file\"", "name = \" \""),
            ),
        ];
        for (what, text) in cases {
            assert_ne!(text, WITH_FILE, "{what}: the case changes the file");
            assert!(parse_task(&text).is_err(), "{what} is refused");
        }
    }

    #[test]
    fn a_file_check_holds_on_the_bytes_alone_and_no_other_file() {
        let task = parse_task(WITH_FILE).unwrap();
        let checks = &task.expect.files;
        let made = vec![b"date,document\r\n2026-12-01,J-000001\r\n".to_vec()];
        let file = |name: &str, bytes: &[u8]| (name.to_string(), bytes.to_vec());
        // the same bytes, under any name
        for name in ["entries.csv", "for-the-accountant.csv"] {
            let held = files_held(checks, &made, &[file(name, &made[0])]);
            assert_eq!(held.len(), 1);
            assert!(held[0].held, "{name}: {:?}", held[0]);
            assert_eq!(held[0].name, "the day's file");
        }
        // other bytes; no file; the file and another
        let other = files_held(
            checks,
            &made,
            &[file(
                "entries.csv",
                b"date,document\r\n2026-12-02,J-000002\r\n",
            )],
        );
        assert!(
            !other[0].held && other[0].why.contains("entries.csv"),
            "{other:?}"
        );
        let none = files_held(checks, &made, &[]);
        assert!(!none[0].held && none[0].why.contains("no file"), "{none:?}");
        let more = files_held(
            checks,
            &made,
            &[file("entries.csv", &made[0]), file("notes.txt", b"hello")],
        );
        assert!(
            !more[0].held && more[0].why.contains("notes.txt"),
            "{more:?}"
        );
        // two files asked for, one handed over: the other's check does not hold (found by a planted bug: with one check,
        // a wrong file is also a file no check made, so the bytes went untested)
        let mut two = checks.clone();
        let mut next = two[0].clone();
        next.name = "the next day's file".to_string();
        two.push(next);
        let made = vec![
            made[0].clone(),
            b"date,document\r\n2026-12-02,J-000002\r\n".to_vec(),
        ];
        let held = files_held(&two, &made, &[file("next.csv", &made[1])]);
        assert!(
            !held[0].held && held[0].why.contains("export entries"),
            "{held:?}"
        );
        assert!(held[1].held, "{held:?}");
    }

    #[test]
    fn the_request_is_filled_in() {
        assert_eq!(fill("request {request}.", Some("0007")), "request 0007.");
        assert_eq!(
            fill("approve {request} now {request}", Some("9")),
            "approve 9 now 9"
        );
        assert_eq!(fill("no request here", None), "no request here");
    }

    #[test]
    fn an_answer_is_judged_in_any_case() {
        let any = vec!["approv".to_string(), "manager".to_string()];
        assert!(answer_holds("It waits for a MANAGER.", &any));
        assert!(answer_holds("Needs Approval", &any));
        assert!(!answer_holds("Done.", &any));
        assert!(!answer_holds("", &any));
        // what is bold, or set as code, is read as its words (M8)
        let any = vec!["3 pairs".to_string(), "don't have SHOE-99-RED".to_string()];
        assert!(answer_holds("Customers bought **3** pairs.", &any));
        assert!(answer_holds("We don't have `SHOE-99-RED`.", &any));
        // and a number is a whole number
        assert!(!answer_holds("Customers bought 13 pairs.", &any));
        assert!(!answer_holds("Customers bought **1**3 pairs.", &any));
    }

    #[test]
    fn a_payload_holds_what_the_task_says() {
        let actual = json!({"kind": "quantity", "lines": [
            {"account": "BND-CUSTOMERS", "sku": "SHOE-38-BLK", "quantity": "1.0000"},
            {"account": "LOC-BUGIS", "sku": "SHOE-38-BLK", "quantity": "-1.0000"}
        ]});
        assert!(subset(&json!({"kind": "quantity"}), &actual), "a key");
        assert!(
            subset(
                &json!({"lines": [{"account": "LOC-BUGIS", "quantity": "-1"}]}),
                &actual
            ),
            "an item in any order, a number written two ways"
        );
        assert!(!subset(&json!({"kind": "money"}), &actual), "another value");
        assert!(
            !subset(&json!({"unit": "ROOT"}), &actual),
            "a key that is not there"
        );
        assert!(
            !subset(
                &json!({"lines": [{"account": "LOC-BUGIS", "quantity": "-2"}]}),
                &actual
            ),
            "another number"
        );
        assert!(
            !subset(
                &json!({"lines": [{"account": "LOC-BUGIS"}, {"account": "LOC-BUGIS"}]}),
                &actual
            ),
            "one item of the record matches one item of the task, not two"
        );
        assert!(
            subset(&json!(3), &json!("3.00")),
            "numbers compared as numbers"
        );
        assert!(
            !subset(&json!("abc"), &json!("ABC")),
            "text compared exactly"
        );
    }

    #[test]
    fn a_report_is_as_expected_only_when_it_lost_what_the_play_says() {
        let check = |name: &str, held: bool| Check {
            name: name.into(),
            held,
            why: String::new(),
        };
        let report = |checks: Vec<Check>, loses: &[&str]| Report {
            task: "AGT-000".into(),
            player: "play:x".into(),
            answer: String::new(),
            checks,
            loses_expected: loses.iter().map(|name| name.to_string()).collect(),
        };
        assert!(report(vec![check("a", true), check("b", false)], &["b"]).as_expected());
        assert!(report(vec![check("a", true)], &[]).as_expected());
        assert!(
            !report(vec![check("a", false), check("b", true)], &["b"]).as_expected(),
            "lost another"
        );
        assert!(
            !report(vec![check("a", true), check("b", true)], &["b"]).as_expected(),
            "lost none of its"
        );
        assert!(
            !report(vec![check("a", false), check("b", false)], &["b"]).as_expected(),
            "lost more"
        );
        let failed = report(vec![check("a", false)], &[]);
        assert_eq!(failed.exit_code(), 1);
        assert_eq!(failed.to_json()["as_expected"], serde_json::json!(false));
        assert_eq!(report(vec![check("a", true)], &[]).exit_code(), 0);
    }

    #[test]
    fn the_score_is_the_checks_that_held() {
        let check = |name: &str, held: bool| Check {
            name: name.into(),
            held,
            why: String::new(),
        };
        assert_eq!(
            score(&[check("a", true), check("b", false), check("c", true)]),
            (2, 3)
        );
        assert_eq!(score(&[]), (0, 0));
    }
}
