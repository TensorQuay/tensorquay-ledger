//! The suite runner.
//!
//! It runs a case against a command-line program, step by step, and judges the
//! last step against what the case expects. It knows nothing of the service:
//! it sees only arguments, exit codes and replies, as an agent or a script does.

use crate::case::{Case, Then, scan_dir};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// The four fields every reply carries, with the kind of value each must hold.
const ENVELOPE: [(&str, &str); 4] = [
    ("ok", "true or false"),
    ("type", "a text"),
    ("schema_version", "a number"),
    ("correlation_id", "a text"),
];

/// How to run cases.
#[derive(Debug, Clone)]
pub struct RunConfig {
    /// The command-line program to drive.
    pub program: PathBuf,
    /// The longest a single step may take.
    pub time_limit: Duration,
    /// Variables given to the program, such as where the service is.
    pub env: Vec<(String, String)>,
    /// The arguments that make the program print a hash of the whole record. It is needed by any case that
    /// expects the record unchanged.
    pub state_hash: Option<String>,
}

impl RunConfig {
    /// A configuration for one program, with a time limit of 30 seconds for a step.
    pub fn new(program: PathBuf) -> Self {
        Self {
            program,
            time_limit: Duration::from_secs(30),
            env: Vec::new(),
            state_hash: None,
        }
    }
}

/// The verdict on one case.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Everything the case expects is true.
    Pass,
    /// The case ran and something it expects is not true. Every reason is listed.
    Fail(Vec<String>),
    /// The case could not be run at all. This is never a pass.
    Error(String),
}

/// What happened when one step ran.
#[derive(Debug, Clone, PartialEq)]
pub struct StepRun {
    /// The arguments given to the program.
    pub args: Vec<String>,
    /// The exit code, or nothing if the step was stopped or ended by a signal.
    pub exit_code: Option<i32>,
    /// What the program wrote as its reply.
    pub stdout: String,
    /// What the program wrote beside its reply.
    pub stderr: String,
    /// Whether the step was stopped for taking too long.
    pub timed_out: bool,
}

/// The result of running one case.
#[derive(Debug, Clone, PartialEq)]
pub struct CaseResult {
    /// The id of the case.
    pub id: String,
    /// The requirement ids the case covers.
    pub covers: Vec<String>,
    /// The verdict.
    pub outcome: Outcome,
    /// The steps that ran, in order.
    pub steps: Vec<StepRun>,
}

/// Run one case. Steps run in order; each but the last must succeed; the last is judged.
pub fn run_case(case: &Case, config: &RunConfig) -> CaseResult {
    let mut steps = Vec::new();
    let last = case.when.len().saturating_sub(1);
    let done = |outcome: Outcome, steps: Vec<StepRun>| CaseResult {
        id: case.id.clone(),
        covers: case.covers.clone(),
        outcome,
        steps,
    };
    // A case that expects the record unchanged is judged on the record itself, read before and after.
    let must_be_unchanged = case.then.record.as_deref() == Some("unchanged");
    let before = match (must_be_unchanged, &config.state_hash) {
        (false, _) => None,
        (true, None) => {
            let reason =
                "the case expects the record unchanged, but no state hash command is configured";
            return done(Outcome::Error(String::from(reason)), steps);
        }
        (true, Some(command)) => match state_hash(config, command) {
            Ok(hash) => Some((command, hash)),
            Err(reason) => return done(Outcome::Error(reason), steps),
        },
    };
    for (index, step) in case.when.iter().enumerate() {
        let number = index + 1;
        let args = match split_args(&step.tql) {
            Ok(args) => args,
            Err(reason) => return done(Outcome::Error(format!("step {number}: {reason}")), steps),
        };
        let run = match run_step(config, args) {
            Ok(run) => run,
            Err(reason) => return done(Outcome::Error(format!("step {number}: {reason}")), steps),
        };
        let (timed_out, exit_code) = (run.timed_out, run.exit_code);
        steps.push(run);
        if timed_out {
            let reason = format!("step {number}: timed out after {:?}", config.time_limit);
            return done(Outcome::Fail(vec![reason]), steps);
        }
        if index != last && exit_code != Some(0) {
            let reason = format!(
                "step {number}: an earlier step must succeed, but its exit code was {}",
                shown(exit_code)
            );
            return done(Outcome::Fail(vec![reason]), steps);
        }
    }
    let mut outcome = match steps.last() {
        Some(run) => judge(&case.then, run),
        None => Outcome::Error(String::from("the case has no step")),
    };
    if let Some((command, before)) = before {
        match state_hash(config, command) {
            Err(reason) => outcome = Outcome::Error(reason),
            Ok(after) if after != before => {
                let reason = format!(
                    "record: changed, though the case expects it unchanged (hash {before} before, {after} after)"
                );
                outcome = match outcome {
                    Outcome::Pass => Outcome::Fail(vec![reason]),
                    Outcome::Fail(mut reasons) => {
                        reasons.push(reason);
                        Outcome::Fail(reasons)
                    }
                    error => error,
                };
            }
            Ok(_) => {}
        }
    }
    done(outcome, steps)
}

/// Compare the last step with what the case expects, and list every difference.
fn judge(then: &Then, run: &StepRun) -> Outcome {
    let mut reasons = Vec::new();
    let expected_exit = i32::from(then.exit_code);
    if run.exit_code != Some(expected_exit) {
        reasons.push(format!(
            "exit code: expected {expected_exit}, actual {}",
            shown(run.exit_code)
        ));
    }
    match serde_json::from_str::<Value>(run.stdout.trim()) {
        Err(_) => reasons.push(format!("reply: not JSON: {}", first_words(&run.stdout))),
        Ok(reply) => judge_reply(then, run, &reply, &mut reasons),
    }
    if reasons.is_empty() {
        Outcome::Pass
    } else {
        Outcome::Fail(reasons)
    }
}

fn judge_reply(then: &Then, run: &StepRun, reply: &Value, reasons: &mut Vec<String>) {
    for (field, kind) in ENVELOPE {
        let present = match (field, reply.get(field)) {
            ("ok", Some(value)) => value.is_boolean(),
            ("schema_version", Some(value)) => value.is_number(),
            (_, Some(value)) => value.is_string(),
            (_, None) => false,
        };
        if !present {
            reasons.push(format!("reply: `{field}` is missing or is not {kind}"));
        }
    }
    if let Some(ok) = reply.get("ok").and_then(Value::as_bool) {
        let succeeded = run.exit_code == Some(0);
        if ok != succeeded {
            reasons.push(format!(
                "reply: `ok` is {ok} but the exit code is {}",
                shown(run.exit_code)
            ));
        }
    }
    if let Some(expected) = &then.error {
        let code = reply
            .pointer("/error/code")
            .and_then(Value::as_str)
            .unwrap_or("none");
        if code != expected.code {
            reasons.push(format!(
                "error code: expected `{}`, actual `{code}`",
                expected.code
            ));
        }
        if let Some(rule) = &expected.rule {
            let actual = reply
                .pointer("/error/rule/id")
                .and_then(Value::as_str)
                .unwrap_or("none");
            if actual != rule {
                reasons.push(format!("rule: expected `{rule}`, actual `{actual}`"));
            }
        }
    }
}

/// Run one step, stopping it if it takes longer than the time limit.
fn run_step(config: &RunConfig, args: Vec<String>) -> Result<StepRun, String> {
    let mut child = Command::new(&config.program)
        .args(&args)
        .envs(config.env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", config.program.display()))?;
    let stdout = read_in_background(child.stdout.take());
    let stderr = read_in_background(child.stderr.take());
    let deadline = Instant::now() + config.time_limit;
    let mut timed_out = false;
    let exit_code = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status.code(),
            None if Instant::now() >= deadline => {
                timed_out = true;
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            None => thread::sleep(Duration::from_millis(10)),
        }
    };
    // After a stop, whatever the program left running may still hold the pipes: do not wait for them.
    let patience = if timed_out {
        Duration::from_millis(200)
    } else {
        Duration::from_secs(2)
    };
    Ok(StepRun {
        args,
        exit_code,
        stdout: stdout.recv_timeout(patience).unwrap_or_default(),
        stderr: stderr.recv_timeout(patience).unwrap_or_default(),
        timed_out,
    })
}

fn read_in_background<R: Read + Send + 'static>(source: Option<R>) -> mpsc::Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut source) = source {
            let _ = source.read_to_string(&mut text);
        }
        let _ = sender.send(text);
    });
    receiver
}

/// Split a step's text into arguments as a shell would: spaces separate, quotes group and are removed.
pub fn split_args(text: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    for c in text.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => current.push(c),
            None if c == '\'' || c == '"' => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            None => {
                current.push(c);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return Err(format!("a quote is opened and never closed in `{text}`"));
    }
    if started {
        args.push(current);
    }
    Ok(args)
}

fn shown(exit_code: Option<i32>) -> String {
    exit_code.map_or_else(|| String::from("none"), |code| code.to_string())
}

fn first_words(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    if line.is_empty() {
        String::from("(nothing)")
    } else {
        line.chars().take(80).collect()
    }
}

/// Ask the program for a hash of the whole record.
fn state_hash(config: &RunConfig, command: &str) -> Result<String, String> {
    let args = split_args(command).map_err(|e| format!("state hash: {e}"))?;
    let run = run_step(config, args).map_err(|e| format!("state hash: {e}"))?;
    if run.timed_out || run.exit_code != Some(0) || run.stdout.trim().is_empty() {
        return Err(format!(
            "state hash: the program did not give one (exit code {})",
            shown(run.exit_code)
        ));
    }
    Ok(run.stdout.trim().to_string())
}

/// The cases that passed and failed for one requirement.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tally {
    /// Ids of the cases that passed, sorted.
    pub passed: Vec<String>,
    /// Ids of the cases that failed or could not be run, sorted.
    pub failed: Vec<String>,
}

/// The result of running a directory of cases.
#[derive(Debug, Clone, PartialEq)]
pub struct SuiteReport {
    /// One result for each well-formed case, in id order.
    pub results: Vec<CaseResult>,
    /// One line for each case file that could not be read. These are never passes.
    pub broken: Vec<String>,
}

impl SuiteReport {
    /// How many cases passed.
    pub fn passed(&self) -> usize {
        self.results
            .iter()
            .filter(|r| r.outcome == Outcome::Pass)
            .count()
    }

    /// How many cases ran and failed.
    pub fn failed(&self) -> usize {
        self.results
            .iter()
            .filter(|r| matches!(r.outcome, Outcome::Fail(_)))
            .count()
    }

    /// How many cases could not be run.
    pub fn errors(&self) -> usize {
        self.results
            .iter()
            .filter(|r| matches!(r.outcome, Outcome::Error(_)))
            .count()
    }

    /// 0 only if at least one case ran, every case passed and no file was broken; 1 otherwise.
    pub fn exit_code(&self) -> i32 {
        let all_passed = !self.results.is_empty()
            && self.passed() == self.results.len()
            && self.broken.is_empty();
        if all_passed { 0 } else { 1 }
    }

    /// The cases that passed and failed, for each requirement they cover.
    pub fn by_requirement(&self) -> BTreeMap<String, Tally> {
        let mut by: BTreeMap<String, Tally> = BTreeMap::new();
        for result in &self.results {
            for requirement in &result.covers {
                let tally = by.entry(requirement.clone()).or_default();
                if result.outcome == Outcome::Pass {
                    tally.passed.push(result.id.clone());
                } else {
                    tally.failed.push(result.id.clone());
                }
            }
        }
        by
    }

    /// The report as text. It holds no time and no path of this machine, so two runs of one suite give the same text.
    pub fn to_text(&self) -> String {
        let mut text = format!(
            "cases: {}   passed: {}   failed: {}   could not run: {}   broken case files: {}\n",
            self.results.len(),
            self.passed(),
            self.failed(),
            self.errors(),
            self.broken.len()
        );
        for result in &self.results {
            match &result.outcome {
                Outcome::Pass => {}
                Outcome::Fail(reasons) => {
                    for reason in reasons {
                        text.push_str(&format!("FAIL {}  {reason}\n", result.id));
                    }
                }
                Outcome::Error(reason) => {
                    text.push_str(&format!("ERROR {}  {reason}\n", result.id))
                }
            }
        }
        for broken in &self.broken {
            text.push_str(&format!("BROKEN {broken}\n"));
        }
        text.push_str("by requirement:\n");
        for (requirement, tally) in self.by_requirement() {
            let failed = if tally.failed.is_empty() {
                String::new()
            } else {
                format!(" ({})", tally.failed.join(", "))
            };
            text.push_str(&format!(
                "  {requirement}  {} passed, {} failed{failed}\n",
                tally.passed.len(),
                tally.failed.len()
            ));
        }
        text.push_str(if self.exit_code() == 0 {
            "result: all passed\n"
        } else {
            "result: NOT all passed\n"
        });
        text
    }
}

/// Run every case under a directory, in id order. One failure does not stop the others.
pub fn run_suite(dir: &Path, config: &RunConfig) -> SuiteReport {
    match scan_dir(dir) {
        Err(error) => SuiteReport {
            results: Vec::new(),
            broken: vec![error.to_string()],
        },
        Ok(scan) => SuiteReport {
            results: scan
                .cases
                .iter()
                .map(|case| run_case(case, config))
                .collect(),
            broken: scan
                .broken
                .iter()
                .map(|error| relative(dir, error.to_string()))
                .collect(),
        },
    }
}

/// Name a broken file by its path inside the suite, so the report is the same on every machine.
fn relative(dir: &Path, message: String) -> String {
    let prefix = format!("{}/", dir.display());
    message.replace(&prefix, "")
}
