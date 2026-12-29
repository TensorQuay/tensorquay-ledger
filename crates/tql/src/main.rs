//! `tql`, the command line of TensorQuay Ledger (milestone M1, task 7).
//!
//! It knows no command of its own: it asks the running service for the registry and builds each command from it, so
//! a command or an input added to the service is there at once. `tql journal post` is the command `journal.post`; its
//! inputs are flags; a list of records is one flag given again, named in the singular (`--line` for `lines`), each
//! time as `field=value` pairs separated by commas.
//!
//! It prints the one envelope of the reply on standard output and leaves with its exit code: 0 done, 1 an unexpected
//! error or the service away, 2 refused by a rule, 4 invalid input, 6 a conflict. It never reads standard input and
//! never asks a question: a missing or wrong input is an error that names it, and nothing is sent.

use ledger_api::{
    CommandInfo, CommandRequest, ErrorBody, ErrorCode, IDEMPOTENCY_HEADER, InputKind, InputSpec,
    Registry, Reply, ReplyKind,
};
use serde_json::{Map, Value};
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod csv;

/// Where the service is when `LEDGER_URL` is not set: `ledgerd serve`'s own default.
const DEFAULT_URL: &str = "http://127.0.0.1:7460";

const USAGE: &str = "usage: tql <words of a command or a read> [--<input> <value>]... [--<record> field=value,...]... \
                     [--json '<inputs>'] [--key <idempotency key>] [--dry-run] [--reason <text>] [--output table|json]; \
                     tql commands | tql describe <name> | tql describe import <batch> | tql status \
                     | tql apply -f <file> [--stop-on-error] \
                     | tql import upload <file> --kind parties|items|opening_balances [--key <key>] \
                     | tql import preview --batch <batch> [--key <key>] [--dry-run] \
                     | tql import apply --batch <batch> [--key <key>] \
                     | tql import answer --batch <batch> --item <item> --code <your SKU> [--replace] [--key <key>] \
                     | tql profile export --file <path> | tql profile apply <file> [--key <key>] [--dry-run] \
                     | tql setup --answers <file> [--dry-run] | tql setup --ask [--save <file>] \
                     | tql export entries --from <day> --to <day> [--account <code>] [--unit <code>] --file <path>
                     | tql export records <party | item | accounts> --file <path>
                     | tql document render <number> --file <path>
                     | tql report render <code> --format pdf|csv --file <path>";

/// The words of `tql` itself, which a file of commands may not hold (M4, task 9): `apply` and `describe` with anything
/// after them, `commands`, `setup` and `status` alone.
const OWN_WORDS: [&str; 5] = ["apply", "commands", "describe", "setup", "status"];

/// The outcomes a report counts, in the order it gives them (M4, task 9).
const OUTCOMES: [&str; 8] = [
    "done",
    "replayed",
    "refused",
    "needs_approval",
    "invalid",
    "forbidden",
    "conflict",
    "error",
];

/// How an answer is shown (M4, task 8): a table for a person, the envelope for a program.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Output {
    Table,
    Json,
}

/// What `tql` stops with before or instead of a reply of the service.
#[derive(Debug)]
struct Stop {
    code: ErrorCode,
    message: String,
    retry: bool,
    /// The key of a command that was sent, when no answer of the ledger came back (M8).
    key: Option<String>,
}

impl Stop {
    /// A command went out and no answer came back: it may stand in the books or not. Whoever types the line once more gets a
    /// second sale; with the key it is the same one. So the key is said, also one that `tql` made itself.
    fn sent_with(self, key: Option<&str>) -> Self {
        // what isn't worth sending again never reached the ledger, such as an address whose certificate isn't trusted
        let Some(key) = key.filter(|_| self.retry) else {
            return self;
        };
        Self {
            message: again_with(&self.message, key),
            key: Some(key.to_string()),
            ..self
        }
    }
}

/// The words of an error, and how to send the same command again.
fn again_with(message: &str, key: &str) -> String {
    let plain = key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c));
    let key = if plain {
        key.to_string()
    } else {
        format!("'{}'", key.replace('\'', "'\\''"))
    };
    format!(
        "{}. Whether it was done isn't known: send it again with --key {key}, and it is done once",
        message.trim_end_matches('.')
    )
}

/// The ledger's own answer that a command may be sent again, such as a connection lost at the commit, names its key too.
fn named_key(text: String, key: Option<&str>) -> String {
    let Some(key) = key else { return text };
    let Ok(reply) = Reply::from_json(&text) else {
        return text;
    };
    let Some(error) = reply.error_body().filter(|error| error.retry) else {
        return text;
    };
    let mut error = error.clone();
    error.message = again_with(&error.message, key);
    Reply::error(reply.correlation_id(), error)
        .with_key(key)
        .to_json()
}

fn invalid(message: impl Into<String>) -> Stop {
    Stop {
        code: ErrorCode::Invalid,
        message: message.into(),
        retry: false,
        key: None,
    }
}

fn failed(message: impl Into<String>, retry: bool) -> Stop {
    Stop {
        code: ErrorCode::Error,
        message: message.into(),
        retry,
        key: None,
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let url = std::env::var("LEDGER_URL").unwrap_or_else(|_| DEFAULT_URL.to_string());
    let url = url.trim_end_matches('/').to_string();
    let (output, arguments) = match output_of(arguments) {
        Ok(found) => found,
        Err(stop) => {
            let code = stop.code.exit_code();
            println!(
                "{}",
                Reply::error(&local_id("tql"), ErrorBody::new(stop.code, stop.message)).to_json()
            );
            return ExitCode::from(code);
        }
    };
    let (text, code, name) = match run(&url, &arguments) {
        Ok(done) => done,
        Err(stop) => {
            let code = stop.code.exit_code();
            (stopped(stop).to_json(), code, String::new())
        }
    };
    match output {
        Output::Json => println!("{}", text.trim()),
        Output::Table => print!("{}", table(&text, &name)),
    }
    ExitCode::from(code)
}

/// What `tql` stopped with, as an envelope (an error of the service that is away may be retried).
fn stopped(stop: Stop) -> Reply {
    let mut error = ErrorBody::new(stop.code, stop.message);
    if stop.retry {
        error = error.retry();
    }
    let reply = Reply::error(&local_id("tql"), error);
    match stop.key {
        Some(key) => reply.with_key(&key),
        None => reply,
    }
}

/// `--output table|json` taken out of the arguments; with neither, a table on a terminal and the envelope in a pipe.
/// On `commands`, `describe` and `status`, which take no inputs, `--json` is `--output json`.
fn output_of(arguments: Vec<String>) -> Result<(Output, Vec<String>), Stop> {
    use std::io::IsTerminal;
    let mut output = None;
    let mut rest = Vec::new();
    let plain = matches!(
        arguments.first().map(String::as_str),
        Some("commands" | "describe" | "status")
    );
    let mut index = 0;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--output" => {
                output = Some(match arguments.get(index + 1).map(String::as_str) {
                    Some("table") => Output::Table,
                    Some("json") => Output::Json,
                    other => {
                        return Err(invalid(format!(
                            "--output is table or json, not {}",
                            other.unwrap_or("nothing")
                        )));
                    }
                });
                index += 1;
            }
            "--json" if plain => output = Some(Output::Json),
            word => rest.push(word.to_string()),
        }
        index += 1;
    }
    let output = output.unwrap_or(if std::io::stdout().is_terminal() {
        Output::Table
    } else {
        Output::Json
    });
    Ok((output, rest))
}

/// What every call to the service needs: the client, the credential, and the registry, asked for once.
struct Session {
    agent: ureq::Agent,
    authorization: Option<String>,
    registry: Registry,
}

fn session(url: &str) -> Result<Session, Stop> {
    address_allowed(url).map_err(invalid)?;
    let credential = credential()?;
    let authorization = credential.map(|credential| format!("Bearer {credential}"));
    let agent = agent();
    let registry = registry(&agent, url, authorization.as_deref())?;
    Ok(Session {
        agent,
        authorization,
        registry,
    })
}

/// An unknown flag that is the old name of a field of the business's own points to its new name (DIC-009 through
/// `tql`, found by M5's exit: `tql` refused the old name itself, listing the inputs, before the service could say it).
/// The service is asked, by the read `field.list`, only when a flag is unknown on a command of items or parties.
fn renamed(stop: Stop, session: &Session, url: &str, command: &str) -> Stop {
    let Some(word) = stop
        .message
        .strip_prefix("--")
        .filter(|_| stop.message.contains(" is not an input of "))
        .and_then(|rest| rest.split(' ').next())
        .map(str::to_string)
    else {
        return stop;
    };
    let record_type = match command.split('.').next() {
        Some("item") => "item",
        Some("party") => "party",
        _ => return stop,
    };
    let mut get = session
        .agent
        .get(format!("{url}/v1/reads/field.list"))
        .query("record_type", record_type);
    if let Some(authorization) = &session.authorization {
        get = get.header("Authorization", authorization.as_str());
    }
    let Ok((200, text)) = read_answer(get.call(), url) else {
        return stop;
    };
    let listed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let now = listed["result"]["fields"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|field| {
            field["status"] == "active"
                && field["old_names"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|old| old.as_str().map(|old| old.replace('_', "-")) == Some(word.clone()))
        })
        .and_then(|field| field["name"].as_str());
    match now {
        Some(name) => invalid(format!(
            "--{word} is now called --{}: use the new name",
            name.replace('_', "-")
        )),
        None => stop,
    }
}

/// The answer to print, the exit code, and the name it answers for.
fn run(url: &str, arguments: &[String]) -> Result<(String, u8, String), Stop> {
    if arguments.first().map(String::as_str) == Some("apply") {
        return apply(url, &arguments[1..]);
    }
    if is_import_upload(arguments) {
        return import_upload(url, &arguments[2..]);
    }
    if let Some(step) = import_paged(arguments) {
        return import_pages(url, step, &arguments[2..]);
    }
    if arguments.len() >= 2 && arguments[0] == "import" && arguments[1] == "answer" {
        return import_answer(url, &arguments[2..]);
    }
    // M7, task 7b: the guided set-up; `setup questions`, `setup answer` and `setup plan` are its reads
    if arguments.first().map(String::as_str) == Some("setup")
        && arguments.get(1).is_none_or(|word| word.starts_with("--"))
    {
        return setup(url, &arguments[1..]);
    }
    // M7, task 7a: a company profile to or from a file
    if arguments.len() >= 2 && arguments[0] == "profile" {
        if arguments[1] == "export" && arguments.iter().any(|word| word == "--file") {
            return profile_export(url, &arguments[2..]);
        }
        if arguments[1] == "apply" && arguments.get(2).is_some_and(|word| !word.starts_with('-')) {
            return profile_apply(url, arguments);
        }
    }
    // M7, task 8: a file read written to a file on this machine, its digest checked first
    if is_file_read(arguments) && arguments.iter().any(|word| word == "--file") {
        return file_read(url, arguments);
    }
    if arguments.first().is_none_or(|word| word.starts_with("--")) {
        return Err(invalid(format!("no command was named; {USAGE}")));
    }
    run_in(&session(url)?, url, arguments)
}

/// One command or read, with the session already open.
fn run_in(
    session: &Session,
    url: &str,
    arguments: &[String],
) -> Result<(String, u8, String), Stop> {
    let words: Vec<&str> = arguments
        .iter()
        .map(String::as_str)
        .take_while(|word| !word.starts_with("--"))
        .collect();
    if words.is_empty() {
        return Err(invalid(format!("no command was named; {USAGE}")));
    }
    let flags = &arguments[words.len()..];
    let (agent, authorization, registry) =
        (&session.agent, &session.authorization, &session.registry);
    // M4, task 8: the words of tql itself
    match words[0] {
        "commands" if words.len() == 1 => {
            let listed: Vec<Value> = registry
                .commands
                .iter()
                .map(|info| (info, "command"))
                .chain(registry.reads.iter().map(|info| (info, "read")))
                .map(|(info, kind)| {
                    serde_json::json!({"name": info.name, "words": info.name.replace('.', " "),
                                       "kind": kind, "summary": info.summary})
                })
                .collect();
            let reply = Reply::result(
                &local_id("commands"),
                serde_json::json!({"commands": listed, "registry_version": registry.version}),
            );
            return Ok((reply.to_json(), 0, "commands".into()));
        }
        "describe" => {
            let name = if words.len() == 2 && words[1].contains('.') {
                words[1].to_string()
            } else {
                words[1..].join(".")
            };
            // a batch of an import (M7, task 6b): `describe import IMP-000001` is the read import.describe of it
            if registry.command(&name).is_none()
                && registry.read(&name).is_none()
                && words.len() == 3
                && words[1] == "import"
            {
                if registry.read("import.describe").is_none() {
                    return Err(invalid(format!(
                        "the service (registry {}) has no read import.describe: it cannot describe the import {}",
                        registry.version, words[2]
                    )));
                }
                let asked: Vec<String> = ["import", "describe", "--batch", words[2]]
                    .iter()
                    .map(|word| word.to_string())
                    .collect();
                return run_in(session, url, &asked);
            }
            if registry.command(&name).is_none() && registry.read(&name).is_none() {
                return Err(invalid(format!(
                    "there is no command or read \"{name}\" to describe (registry {}); the service knows: {}",
                    registry.version,
                    known(registry)
                )));
            }
            let mut get = agent.get(format!("{url}/v1/commands/{name}"));
            if let Some(authorization) = &authorization {
                get = get.header("Authorization", authorization.as_str());
            }
            let (status, text) = read_answer(get.call(), url)?;
            return enveloped(status, text, "describe".into());
        }
        _ => {}
    }
    // what a records file holds is a word of its own (M7, task 8b): `export records party` is the read export.records
    // of the type party
    if words.len() == 3
        && words[..2] == ["export", "records"]
        && registry.read(&words.join(".")).is_none()
    {
        let mut asked: Vec<String> = ["export", "records", "--type", words[2]]
            .iter()
            .map(|word| word.to_string())
            .collect();
        asked.extend(flags.iter().cloned());
        return run_in(session, url, &asked);
    }
    // the document is a word of its own too (M7, task 8c): `document render J-000123` is the read document.render of
    // the number J-000123
    if words.len() == 3
        && words[..2] == ["document", "render"]
        && registry.read(&words.join(".")).is_none()
    {
        let mut asked: Vec<String> = ["document", "render", "--number", words[2]]
            .iter()
            .map(|word| word.to_string())
            .collect();
        asked.extend(flags.iter().cloned());
        return run_in(session, url, &asked);
    }
    // and a saved report's code (M7, task 8d): `report render sales-by-party` is the read report.render of the report
    // sales-by-party; a question is asked with its own inputs, `report render --measures ...`
    if words.len() == 3
        && words[..2] == ["report", "render"]
        && registry.read(&words.join(".")).is_none()
    {
        let mut asked: Vec<String> = ["report", "render", "--code", words[2]]
            .iter()
            .map(|word| word.to_string())
            .collect();
        asked.extend(flags.iter().cloned());
        return run_in(session, url, &asked);
    }
    let name = if words == ["status"] {
        "status.get".to_string()
    } else if words == ["explain"] {
        // the short name the founder types (M5, task 9)
        "calculation.explain".to_string()
    } else {
        words.join(".")
    };
    let (info, is_command) = match (registry.command(&name), registry.read(&name)) {
        (Some(info), _) => (info, true),
        (None, Some(info)) => (info, false),
        (None, None) => {
            return Err(invalid(format!(
                "there is no command or read \"{}\" (registry {}); the service knows: {}",
                words.join(" "),
                registry.version,
                known(registry)
            )));
        }
    };
    let call = match read_flags(info, flags) {
        Ok(call) => call,
        Err(stop) => return Err(renamed(stop, session, url, &name)),
    };
    if !is_command
        && (call.key.is_some()
            || call.dry_run
            || call.reason.is_some()
            || call.state_token.is_some())
    {
        return Err(invalid(format!(
            "{name} is a read: it takes no --key, --dry-run, --reason or --state-token"
        )));
    }

    // a query carries text: what has parts, and may hold any sign, goes as JSON (M8); codes go separated by commas
    let mut call = call;
    let asks = !is_command;
    if asks {
        for spec in &info.inputs {
            let parts = matches!(
                spec.kind,
                InputKind::Pairs | InputKind::Texts | InputKind::Records
            );
            if let Some(value) = call.inputs.get_mut(&spec.name).filter(|_| parts) {
                *value = Value::String(value.to_string());
            }
        }
    }
    send(session, url, &name, is_command, call)
}

/// One command or read sent as it is, its inputs already typed: its answer, exit code and name.
fn send(session: &Session, url: &str, name: &str, is_command: bool, call: Call) -> Answered {
    let (agent, authorization) = (&session.agent, &session.authorization);
    let mut sent_with = None;
    let answer = if is_command {
        let request = CommandRequest {
            inputs: call.inputs,
            reason: call.reason,
            source: None,
            state_token: call.state_token,
        };
        let body = serde_json::to_string(&request)
            .map_err(|problem| failed(problem.to_string(), false))?;
        let mut post = agent
            .post(format!("{url}/v1/commands/{name}"))
            .header("Content-Type", "application/json");
        if let Some(authorization) = &authorization {
            post = post.header("Authorization", authorization.as_str());
        }
        if call.dry_run {
            post = post.query("dry_run", "true");
        } else {
            let key = call.key.unwrap_or_else(|| local_id("tql"));
            post = post.header(IDEMPOTENCY_HEADER, key.as_str());
            sent_with = Some(key);
        }
        post.send(body.as_str())
    } else {
        let mut get = agent
            .get(format!("{url}/v1/reads/{name}"))
            .config()
            .timeout_global(Some(time_limit(name)))
            .build();
        if let Some(authorization) = &authorization {
            get = get.header("Authorization", authorization.as_str());
        }
        for (field, value) in &call.inputs {
            let text = match value {
                Value::String(text) => text.clone(),
                // codes go as one text, separated by commas, as a query carries them (M4, task 8)
                Value::Array(list) => list
                    .iter()
                    .map(|item| {
                        item.as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| item.to_string())
                    })
                    .collect::<Vec<_>>()
                    .join(","),
                other => other.to_string(),
            };
            get = get.query(field, text.as_str());
        }
        get.call()
    };
    read_answer(answer, url)
        .and_then(|(status, text)| {
            enveloped(
                status,
                named_key(text, sent_with.as_deref()),
                name.to_string(),
            )
        })
        .map_err(|stop| stop.sent_with(sent_with.as_deref()))
}

/// The most a part of an upload weighs, as JSON: well inside the service's limit of 1 MiB a request.
const PART_BYTES: usize = 512 * 1024;

/// The inputs of the command `import.upload` that only the command itself takes.
const OF_THE_UPLOAD_COMMAND: [&str; 7] = [
    "--row",
    "--json",
    "--batch",
    "--file-name",
    "--file-digest",
    "--headers",
    "--total-rows",
];

/// `import upload <file>` are tql's own words (M7, task 6a): it reads a file on this machine. Given the command's own
/// inputs and no file (`--row`, `--batch`, `--json`), it is the command `import.upload` itself, as any command.
fn is_import_upload(arguments: &[String]) -> bool {
    if !(arguments.len() >= 2 && arguments[0] == "import" && arguments[1] == "upload") {
        return false;
    }
    let rest = &arguments[2..];
    let names_a_file = rest.first().is_some_and(|word| !word.starts_with('-'))
        || rest.iter().any(|word| word == "-f" || word == "--file");
    names_a_file
        || !rest
            .iter()
            .any(|word| OF_THE_UPLOAD_COMMAND.contains(&word.as_str()))
}

/// `tql import upload <file> --kind <kind> [--key <key>]` (M7, task 6a): a CSV file read here and sent as its rows by
/// `import.upload`, in parts within the request limit. The first part says the kind, the file's own name, the SHA-512
/// of its bytes, the header row and how many rows there are; each further part names the batch the first part made.
/// The service never sees the file. A part the service does not take stops the upload: its answer is the answer.
fn import_upload(url: &str, arguments: &[String]) -> Result<(String, u8, String), Stop> {
    const WORDS: &str =
        "tql import upload <file> --kind parties|items|opening_balances [--key <key>]";
    let (mut path, mut kind, mut key) = (None, None, None);
    let mut index = 0;
    while index < arguments.len() {
        let word = arguments[index].as_str();
        match word {
            "--kind" | "--key" | "-f" | "--file" => {
                let value = arguments
                    .get(index + 1)
                    .ok_or_else(|| invalid(format!("{word} needs a value; {WORDS}")))?
                    .clone();
                match word {
                    "--kind" => kind = Some(value),
                    "--key" => key = Some(value),
                    _ if path.is_some() => {
                        return Err(invalid(format!("import upload takes one file; {WORDS}")));
                    }
                    _ => path = Some(value),
                }
                index += 1;
            }
            _ if word.starts_with('-') => {
                return Err(invalid(format!(
                    "import upload does not take {word}; {WORDS}"
                )));
            }
            _ if path.is_some() => {
                return Err(invalid(format!("import upload takes one file; {WORDS}")));
            }
            _ => path = Some(word.to_string()),
        }
        index += 1;
    }
    let path = path.ok_or_else(|| invalid(format!("import upload needs a file; {WORDS}")))?;
    let kind = kind.ok_or_else(|| invalid(format!("import upload needs --kind; {WORDS}")))?;
    let bytes = std::fs::read(&path)
        .map_err(|problem| invalid(format!("the file {path} cannot be read: {problem}")))?;
    let sheet = csv::read(&bytes).map_err(|why| invalid(format!("the file {path}: {why}")))?;
    // the file's own name: the folders it lies in stay on this machine
    let file_name = std::path::Path::new(&path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.clone());
    let digest: String = {
        use sha2::Digest;
        sha2::Sha512::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    };
    // the parts: as many rows each as fit, in the file's order
    let headers = serde_json::json!(sheet.headers);
    let (mut parts, mut part, mut weight) = (Vec::new(), Vec::new(), headers.to_string().len());
    for (index, row) in sheet.rows.iter().enumerate() {
        let record = serde_json::json!({"n": index + 1, "cells": row.cells});
        let bytes = record.to_string().len() + 1;
        if weight + bytes > PART_BYTES {
            if part.is_empty() {
                return Err(invalid(format!(
                    "the file {path}: line {} is too large to send ({bytes} bytes in one row)",
                    row.line
                )));
            }
            parts.push(std::mem::take(&mut part));
            weight = 0;
        }
        part.push(record);
        weight += bytes;
    }
    parts.push(part);

    let session = session(url)?;
    if session.registry.command("import.upload").is_none() {
        return Err(invalid(format!(
            "the service (registry {}) has no command import.upload: it cannot take an import",
            session.registry.version
        )));
    }
    let key = key.unwrap_or_else(|| local_id("import"));
    let (count, mut batch, mut state) = (parts.len(), None::<String>, String::new());
    for (index, rows) in parts.into_iter().enumerate() {
        let inputs = match &batch {
            None => serde_json::json!({"kind": kind, "file_name": file_name, "file_digest": digest,
                                       "headers": headers, "total_rows": sheet.rows.len(), "rows": rows}),
            Some(batch) => serde_json::json!({"batch": batch, "rows": rows}),
        };
        let request = CommandRequest {
            inputs: inputs.as_object().cloned().unwrap_or_default(),
            reason: None,
            source: None,
            state_token: None,
        };
        let body = serde_json::to_string(&request)
            .map_err(|problem| failed(problem.to_string(), false))?;
        let post = session
            .agent
            .post(format!("{url}/v1/commands/import.upload"))
            .header("Content-Type", "application/json")
            .header(IDEMPOTENCY_HEADER, format!("{key}:{}", index + 1).as_str());
        let post = match &session.authorization {
            Some(credential) => post.header("Authorization", credential.as_str()),
            None => post,
        };
        let (status, text) = read_answer(post.send(body.as_str()), url)?;
        let (text, exit, _) = enveloped(status, text, "import.upload".into())?;
        let reply = Reply::from_json(&text).map_err(|problem| failed(problem, false))?;
        let Some(result) = reply.result_value().filter(|_| exit == 0) else {
            // the service's own answer, saying how far the upload came
            let mut error = reply
                .error_body()
                .cloned()
                .unwrap_or_else(|| ErrorBody::new(ErrorCode::Error, "the service gave no result"));
            let so_far = match &batch {
                Some(batch) => {
                    format!("the batch {batch} holds the parts before it and is not complete")
                }
                None => "no batch was made".to_string(),
            };
            error.message = format!("part {} of {count}: {}; {so_far}", index + 1, error.message);
            return Ok((
                Reply::error(&local_id("import"), error).to_json(),
                exit,
                "import upload".into(),
            ));
        };
        batch = result["batch"].as_str().map(str::to_string);
        state = result["state"].as_str().unwrap_or_default().to_string();
        if batch.is_none() {
            return Err(failed("the service made no batch for the upload", false));
        }
    }
    let done = serde_json::json!({"batch": batch, "state": state, "kind": kind, "file": file_name, "digest": digest,
                                  "columns": sheet.headers.len(), "rows": sheet.rows.len(), "parts": count});
    Ok((
        Reply::result(&local_id("import"), done).to_json(),
        0,
        "import upload".into(),
    ))
}

/// `tql import answer --batch <batch> --item <item> --code <your SKU>` (M8, section 31): which article of yours one that a file asks about
/// is. The item is named by the few letters the preview shows beside it, so that nobody types the platform's words again: quotes, a dollar
/// sign or a line break in them never meet a shell. It is `externalid.map` with what the file's own list says.
fn import_answer(url: &str, arguments: &[String]) -> Result<(String, u8, String), Stop> {
    const WORDS: &str = "tql import answer --batch <batch> --item <item> --code <your SKU> [--whatever-the-words] [--replace] [--key <key>]";
    let (mut batch, mut item, mut code, mut key) = (None, None, None, None);
    let (mut replace, mut any_words) = (false, false);
    let mut index = 0;
    while index < arguments.len() {
        let word = arguments[index].as_str();
        match word {
            "--batch" | "--item" | "--code" | "--key" => {
                let value = arguments
                    .get(index + 1)
                    .ok_or_else(|| invalid(format!("{word} needs a value; {WORDS}")))?
                    .clone();
                match word {
                    "--batch" => batch = Some(value),
                    "--item" => item = Some(value),
                    "--code" => code = Some(value),
                    _ => key = Some(value),
                }
                index += 1;
            }
            "--replace" => replace = true,
            "--whatever-the-words" => any_words = true,
            _ => {
                return Err(invalid(format!(
                    "import answer does not take {word}; {WORDS}"
                )));
            }
        }
        index += 1;
    }
    let need = |value: Option<String>, name: &str| {
        value.ok_or_else(|| invalid(format!("import answer needs {name}; {WORDS}")))
    };
    let (batch, item, code) = (
        need(batch, "--batch")?,
        need(item, "--item")?,
        need(code, "--code")?,
    );
    let session = session(url)?;
    let words = |all: &[&str]| -> Vec<String> { all.iter().map(ToString::to_string).collect() };
    let (text, exit, name) = run_in(
        &session,
        url,
        &words(&["import", "describe", "--batch", &batch]),
    )?;
    let reply = Reply::from_json(&text).map_err(|problem| failed(problem, false))?;
    let Some(file) = reply.result_value().filter(|_| exit == 0) else {
        return Ok((text, exit, name));
    };
    let entry = ["unknown_items", "answers_used"]
        .iter()
        .flat_map(|list| file[*list]["items"].as_array().into_iter().flatten())
        .find(|entry| entry["item"].as_str() == Some(item.as_str()))
        .ok_or_else(|| {
            invalid(format!(
                "{batch} asks about no item {item}: tql describe import {batch} lists them, each with its item"
            ))
        })?;
    // one SKU for all: it is one article whatever its words are
    let answer = if any_words {
        entry.get("or").ok_or_else(|| {
            invalid(format!(
                "{item} is asked about by one word alone: leave --whatever-the-words out"
            ))
        })?
    } else {
        &entry["answer"]
    };
    let (Some(source), Some(id)) = (answer["source"].as_str(), answer["external_id"].as_str())
    else {
        return Err(failed("the service names no answer for this item", false));
    };
    let key = key.unwrap_or_else(|| local_id("answer"));
    let inputs = serde_json::json!({"source": source, "external_id": id, "type": "variant", "code": code, "replace": replace});
    run_in(
        &session,
        url,
        &words(&[
            "externalid",
            "map",
            "--json",
            &inputs.to_string(),
            "--key",
            &key,
        ]),
    )
}

/// The inputs of the commands `import.preview` and `import.apply` that make each the command itself, one page.
const OF_THE_PREVIEW_COMMAND: [&str; 4] = ["--after", "--limit", "--json", "--mapping-digest"];

/// `import preview` and `import apply` are tql's own words (M7, tasks 6c and 6d) when neither `--after` nor `--limit`
/// is given: every page of the batch, added up. Given a page (`--after`, `--limit`, `--json`), each is the command
/// itself. The step, when they are tql's words.
fn import_paged(arguments: &[String]) -> Option<&'static str> {
    if arguments.len() < 2 || arguments[0] != "import" {
        return None;
    }
    let step = match arguments[1].as_str() {
        "preview" => "preview",
        // apply has no dry run: asked for one, it is the command itself, and the service says so (CLI-010)
        "apply" if !arguments.iter().any(|word| word == "--dry-run") => "apply",
        _ => return None,
    };
    (!arguments[2..]
        .iter()
        .any(|word| OF_THE_PREVIEW_COMMAND.contains(&word.as_str())))
    .then_some(step)
}

/// `tql import preview --batch <batch> [--key <key>] [--dry-run]` (M7, task 6c) and `tql import apply --batch <batch>
/// [--key <key>]` (task 6d): the command asked page after page, each page after the last, each with a key of its own
/// (`<key>:<page>`); the counts added up; one answer, with the rows that would not be done, or were not applied (every
/// outcome but `would_be_done`, `applied` and `done`). If the mapping changes between two pages, it stops and says so.
/// Apply has no dry run: asked for one, it is the command itself, which the service refuses.
fn import_pages(url: &str, step: &str, arguments: &[String]) -> Result<(String, u8, String), Stop> {
    let words = match step {
        "preview" => "tql import preview --batch <batch> [--key <key>] [--dry-run]",
        _ => "tql import apply --batch <batch> [--key <key>]",
    };
    let (command, quiet) = match step {
        "preview" => ("import.preview", "would_be_done"),
        _ => ("import.apply", "applied"),
    };
    let (mut batch, mut key, mut dry_run) = (None, None, false);
    let mut index = 0;
    while index < arguments.len() {
        let word = arguments[index].as_str();
        match word {
            "--batch" | "--key" => {
                let value = arguments
                    .get(index + 1)
                    .ok_or_else(|| invalid(format!("{word} needs a value; {words}")))?
                    .clone();
                if word == "--batch" {
                    batch = Some(value);
                } else {
                    key = Some(value);
                }
                index += 1;
            }
            "--dry-run" => dry_run = true,
            _ => {
                return Err(invalid(format!(
                    "import {step} does not take {word}; {words}"
                )));
            }
        }
        index += 1;
    }
    let batch = batch.ok_or_else(|| invalid(format!("import {step} needs --batch; {words}")))?;
    let session = session(url)?;
    if session.registry.command(command).is_none() {
        return Err(invalid(format!(
            "the service (registry {}) has no command {command}: it cannot {step} the import {batch}",
            session.registry.version
        )));
    }
    let key = key.unwrap_or_else(|| local_id("import"));
    let (mut after, mut pages) = (0_i64, 0_usize);
    let (mut counts, mut rows) = (serde_json::Map::new(), Vec::new());
    let mut warnings = std::collections::BTreeSet::new();
    let mut warned = std::collections::BTreeMap::<String, i64>::new();
    let mut groups = 0_i64;
    let mut first: Option<Value> = None;
    let last = loop {
        pages += 1;
        let request = CommandRequest {
            inputs: serde_json::json!({"batch": batch, "after": after, "limit": 1000})
                .as_object()
                .cloned()
                .unwrap_or_default(),
            reason: None,
            source: None,
            state_token: None,
        };
        let body = serde_json::to_string(&request)
            .map_err(|problem| failed(problem.to_string(), false))?;
        let mut post = session
            .agent
            .post(format!("{url}/v1/commands/{command}"))
            .header("Content-Type", "application/json");
        post = if dry_run {
            post.query("dry_run", "true")
        } else {
            post.header(IDEMPOTENCY_HEADER, format!("{key}:{pages}").as_str())
        };
        if let Some(credential) = &session.authorization {
            post = post.header("Authorization", credential.as_str());
        }
        let (status, text) = read_answer(post.send(body.as_str()), url)?;
        let (text, exit, _) = enveloped(status, text, command.into())?;
        let reply = Reply::from_json(&text).map_err(|problem| failed(problem, false))?;
        let Some(result) = reply.result_value().filter(|_| exit == 0).cloned() else {
            // the service's own answer, saying which page
            let mut error = reply
                .error_body()
                .cloned()
                .unwrap_or_else(|| ErrorBody::new(ErrorCode::Error, "the service gave no result"));
            error.message = format!("page {pages} of the {step} of {batch}: {}", error.message);
            // the service's own answer keeps the service's request id: the command was reached (CLI-010)
            return Ok((
                Reply::error(reply.correlation_id(), error).to_json(),
                exit,
                format!("import {step}"),
            ));
        };
        if let Some(first) = &first
            && first["mapping_digest"] != result["mapping_digest"]
        {
            let error = ErrorBody::new(
                ErrorCode::Conflict,
                format!(
                    "the mapping of {batch} changed between two pages (page {pages}): run the {step} again"
                ),
            );
            return Ok((
                Reply::error(&local_id("import"), error).to_json(),
                ErrorCode::Conflict.exit_code(),
                format!("import {step}"),
            ));
        }
        // A column warning can first occur on any page and repeat on later pages.
        warnings.extend(
            result["warnings"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned),
        );
        for (of, lines) in result["warned"].as_object().into_iter().flatten() {
            *warned.entry(of.clone()).or_default() += lines.as_i64().unwrap_or(0);
        }
        for (outcome, count) in result["counts"].as_object().into_iter().flatten() {
            let so_far = counts.get(outcome).and_then(Value::as_i64).unwrap_or(0);
            counts.insert(
                outcome.clone(),
                Value::from(so_far + count.as_i64().unwrap_or(0)),
            );
        }
        rows.extend(
            result["rows"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(
                    // a group's note or question is said, whatever comes of it (M8, task 9a)
                    |row| {
                        row.get("note").is_some()
                            || row.get("asks").is_some()
                            || row.get("warnings").is_some()
                            || !matches!(row["outcome"].as_str(), Some(o) if o == quiet || o == "done")
                    },
                )
                .cloned(),
        );
        groups += result["groups"].as_i64().unwrap_or(0);
        first.get_or_insert_with(|| result.clone());
        let through = result["through"].as_i64().unwrap_or(after);
        if result["more"] != Value::Bool(true) {
            break result;
        }
        if through <= after {
            return Err(failed(
                format!(
                    "the service's page after row {after} of {batch} holds no row: the {step} stops"
                ),
                false,
            ));
        }
        after = through;
    };
    let mut done = serde_json::json!({"batch": last["batch"], "kind": last["kind"], "state": last["state"],
                                  "mapping_digest": last["mapping_digest"], "total_rows": last["total_rows"],
                                  "counts": counts, "rows": rows, "note": last["note"], "pages": pages});
    if groups > 0 {
        done["groups"] = serde_json::json!(groups);
    }
    if !warnings.is_empty() {
        done["warnings"] = serde_json::json!(warnings);
    }
    if !warned.is_empty() {
        done["warned"] = serde_json::json!(warned);
    }
    // of the whole file, whatever page: as the last look has them
    for name in ["unknown_items", "answers_used", "products"] {
        if last.get(name).is_some() {
            done[name] = last[name].clone();
        }
    }
    for who in ["uploaded_by", "mapped_by"] {
        if last[who].is_string() {
            done[who] = last[who].clone();
        }
    }
    let reply = if dry_run {
        Reply::preview(&local_id("import"), done)
    } else {
        Reply::result(&local_id("import"), done)
    };
    Ok((reply.to_json(), 0, format!("import {step}")))
}

/// The reads whose answer is a file (M7, task 8). Task 8a has the first; 8b to 8d add theirs here.
const FILE_READS: &[[&str; 2]] = &[
    ["export", "entries"],
    ["export", "records"],
    ["document", "render"],
    ["report", "render"],
];

fn is_file_read(arguments: &[String]) -> bool {
    arguments.len() >= 2
        && FILE_READS
            .iter()
            .any(|[first, second]| arguments[0] == *first && arguments[1] == *second)
}

/// `tql <a file read> ... --file <path>`: the read, then its file's bytes written to `path` once their digest is the
/// one the answer gives, never over a file that is there (`save`). Without `--file` it is the read itself, its
/// bytes in base64.
fn file_read(url: &str, arguments: &[String]) -> Result<(String, u8, String), Stop> {
    let at = arguments
        .iter()
        .position(|word| word == "--file")
        .unwrap_or(arguments.len());
    let Some(path) = arguments.get(at + 1).filter(|path| !path.starts_with("--")) else {
        return Err(invalid("--file needs a path".to_string()));
    };
    let mut sent: Vec<String> = arguments[..at].to_vec();
    sent.extend(arguments[at + 2..].iter().cloned());
    let (text, exit, name) = run_in(&session(url)?, url, &sent)?;
    let reply = Reply::from_json(&text).map_err(|problem| failed(problem, false))?;
    let Some(result) = reply.result_value().filter(|_| exit == 0).cloned() else {
        return Ok((text, exit, name));
    };
    let file: ledger_api::FileAnswer = serde_json::from_value(result["file"].clone())
        .map_err(|problem| failed(format!("the answer holds no file: {problem}"), false))?;
    let written = save(&file, std::path::Path::new(path))?;
    // the answer as the service gave it (its rows, what a class withheld, what was left out), the file where it was
    // saved in place of its bytes (found in M7, task 8e: `withheld` was dropped here)
    let mut done = result.as_object().cloned().unwrap_or_default();
    for (name, value) in [
        ("file", serde_json::json!(path)),
        ("media_type", serde_json::json!(file.media_type)),
        ("bytes", serde_json::json!(written)),
        ("digest", serde_json::json!(file.digest)),
        ("hash_alg", serde_json::json!(file.hash_alg)),
    ] {
        done.insert(name.to_string(), value);
    }
    let done = serde_json::Value::Object(done);
    Ok((
        Reply::result(reply.correlation_id(), done).to_json(),
        0,
        name,
    ))
}

/// A file's bytes written to `path`, once they are the bytes their digest names, and only if nothing is there: how
/// many were written. Created new, so a file that appeared since the first look is not written over either.
fn save(file: &ledger_api::FileAnswer, path: &std::path::Path) -> Result<usize, Stop> {
    use std::io::Write;
    let bytes = file
        .checked_bytes()
        .map_err(|problem| failed(problem, false))?;
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|problem| match problem.kind() {
            std::io::ErrorKind::AlreadyExists => invalid(format!(
                "{} is there already: nothing was written over it; name another file",
                path.display()
            )),
            _ => invalid(format!(
                "the file {} cannot be written: {problem}",
                path.display()
            )),
        })?;
    out.write_all(&bytes).map_err(|problem| {
        failed(
            format!(
                "the file {} was not written whole: {problem}",
                path.display()
            ),
            false,
        )
    })?;
    Ok(bytes.len())
}

/// `tql profile export --file <path>` (M7, task 7a): the read `profile.export`, written to the file as TOML; the answer
/// names the file and how many entries each section holds. Without `--file` it is the read itself.
fn profile_export(url: &str, arguments: &[String]) -> Result<(String, u8, String), Stop> {
    const WORDS: &str = "tql profile export --file <path>";
    let path = match arguments {
        [flag, path] if flag == "--file" => path.clone(),
        _ => {
            return Err(invalid(format!(
                "profile export takes --file <path> and nothing else; {WORDS}"
            )));
        }
    };
    let session = session(url)?;
    let (text, exit, name) = run_in(
        &session,
        url,
        &["profile".to_string(), "export".to_string()],
    )?;
    let reply = Reply::from_json(&text).map_err(|problem| failed(problem, false))?;
    let Some((profile, left_out)) = reply
        .result_value()
        .filter(|_| exit == 0)
        .map(|result| (result["profile"].clone(), result["left_out"].clone()))
    else {
        return Ok((text, exit, name));
    };
    let written = toml::to_string(&profile).map_err(|problem| {
        failed(
            format!("the profile cannot be written as TOML: {problem}"),
            false,
        )
    })?;
    std::fs::write(&path, written)
        .map_err(|problem| invalid(format!("the file {path} cannot be written: {problem}")))?;
    let sections: serde_json::Map<String, Value> = profile
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(section, entries)| {
            entries
                .as_array()
                .map(|list| (section.clone(), Value::from(list.len())))
        })
        .collect();
    let mut done = serde_json::json!({"file": path, "sections": sections});
    if left_out.as_array().is_some_and(|codes| !codes.is_empty()) {
        done["left_out"] = left_out;
    }
    Ok((
        Reply::result(reply.correlation_id(), done).to_json(),
        0,
        "profile export".into(),
    ))
}

/// `tql profile apply <file> [--key <key>] [--dry-run]` (M7, task 7a): the file read here and sent as the command
/// `profile.apply`'s profile; the service's answer is the answer. Given `--profile` and no file, it is the command
/// itself.
fn profile_apply(url: &str, arguments: &[String]) -> Result<(String, u8, String), Stop> {
    let path = &arguments[2];
    let text = std::fs::read_to_string(path)
        .map_err(|problem| invalid(format!("the file {path} cannot be read: {problem}")))?;
    let mut sent = vec![
        "profile".to_string(),
        "apply".to_string(),
        "--profile".to_string(),
        text,
    ];
    sent.extend(arguments[3..].iter().cloned());
    run_in(&session(url)?, url, &sent)
}

/// The words of `tql setup` (M7, task 7b).
const SETUP_WORDS: &str = "tql setup --answers <file> [--dry-run] | tql setup --ask [--save <file>] | tql setup, on a \
                           terminal";

/// A read with text inputs, as `tql` sends one.
fn read_with(session: &Session, url: &str, name: &str, inputs: &[(&str, &str)]) -> Answered {
    let inputs: Map<String, Value> = inputs
        .iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(name, value)| (name.to_string(), Value::String(value.to_string())))
        .collect();
    let call = Call {
        inputs,
        key: None,
        dry_run: false,
        reason: None,
        state_token: None,
    };
    send(session, url, name, false, call)
}

/// A command with inputs already made, with a key or as a dry run.
fn command_with(
    session: &Session,
    url: &str,
    name: &str,
    inputs: Map<String, Value>,
    key: Option<String>,
) -> Answered {
    let call = Call {
        inputs,
        dry_run: key.is_none(),
        key,
        reason: None,
        state_token: None,
    };
    send(session, url, name, true, call)
}

/// What an answer holds, when it is one.
fn result_of(text: &str) -> Value {
    serde_json::from_str::<Value>(text)
        .ok()
        .map(|reply| reply["result"].clone())
        .unwrap_or(Value::Null)
}

/// `tql setup` (M7, task 7b; design `m7-shared-services.md`, "`tql setup` reaches the set-up by three reads"): the
/// answers from a file, from standard input, or asked on a terminal; then `setup.plan`, `profile.apply` and each
/// opening's `journal.post`, each with its key. The service's refusal is the answer, with its exit code.
fn setup(url: &str, arguments: &[String]) -> Answered {
    use std::io::IsTerminal;
    let (mut answers, mut ask, mut dry_run, mut save) = (None, false, false, None);
    let mut index = 0;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--answers" => {
                answers = Some(arguments.get(index + 1).cloned().ok_or_else(|| {
                    invalid(format!("--answers needs the answers file; {SETUP_WORDS}"))
                })?);
                index += 1;
            }
            "--save" => {
                save = Some(arguments.get(index + 1).cloned().ok_or_else(|| {
                    invalid(format!("--save needs the file to write; {SETUP_WORDS}"))
                })?);
                index += 1;
            }
            "--ask" => ask = true,
            "--dry-run" => dry_run = true,
            other => {
                return Err(invalid(format!(
                    "setup takes --answers, --ask, --save and --dry-run, not {other}; {SETUP_WORDS}"
                )));
            }
        }
        index += 1;
    }
    if answers.is_some() && (ask || save.is_some()) {
        return Err(invalid(format!(
            "--answers reads a file; --ask and --save ask the questions: one or the other; {SETUP_WORDS}"
        )));
    }
    if dry_run && answers.is_none() {
        return Err(invalid(format!(
            "--dry-run goes with --answers; {SETUP_WORDS}"
        )));
    }
    // an agent never waits on a prompt
    let on_terminal = answers.is_none() && !ask;
    if on_terminal && !std::io::stdin().is_terminal() {
        return Err(invalid(format!(
            "tql setup asks its questions only on a terminal; give the answers instead: {SETUP_WORDS}"
        )));
    }
    let session = session(url)?;
    let (text, file) = match answers {
        Some(path) => (
            std::fs::read_to_string(&path)
                .map_err(|problem| invalid(format!("the file {path} cannot be read: {problem}")))?,
            path,
        ),
        None => {
            let path = save.unwrap_or_else(|| "setup.toml".to_string());
            if std::path::Path::new(&path).exists() {
                return Err(invalid(format!(
                    "{path} is there already, and tql setup never writes over a file: move it, or apply it with \
                     tql setup --answers {path}"
                )));
            }
            let text = match ask_the_questions(&session, url)? {
                Ok(text) => text,
                Err(refused) => return Ok(refused),
            };
            std::fs::write(&path, &text).map_err(|problem| {
                invalid(format!("the file {path} cannot be written: {problem}"))
            })?;
            eprintln!("The answers are written to {path}.");
            (text, path)
        }
    };
    // what the answers come to; refused, naming each question at fault, or for who may not set up
    let (planned, exit, name) = read_with(&session, url, "setup.plan", &[("answers", &text)])?;
    if exit != 0 {
        return Ok((planned, exit, name));
    }
    let plan = result_of(&planned);
    let profile_inputs =
        |profile: &Value| Map::from_iter([("profile".to_string(), profile.clone())]);
    let digest = plan["digest"].as_str().unwrap_or_default().to_string();
    let openings: Vec<Value> = plan["openings"].as_array().cloned().unwrap_or_default();
    if dry_run || on_terminal {
        let (shown, exit, name) = command_with(
            &session,
            url,
            "profile.apply",
            profile_inputs(&plan["profile"]),
            None,
        )?;
        if exit != 0 {
            return Ok((shown, exit, name));
        }
        let planned = serde_json::json!({"business": plan["business"], "digest": digest, "dry_run": true,
                                         "profile": result_of(&shown), "openings": openings,
                                         "next": plan["next"], "file": file});
        if dry_run {
            return Ok((
                Reply::result(&local_id("setup"), planned).to_json(),
                0,
                "setup".into(),
            ));
        }
        // on a terminal: the plan shown, then asked
        eprintln!(
            "{}",
            serde_json::to_string_pretty(&planned).unwrap_or_default()
        );
        eprint!(
            "Apply this set-up to {}? [y/N] ",
            plan["business"].as_str().unwrap_or("the business")
        );
        let mut line = String::new();
        std::io::stdin()
            .read_line(&mut line)
            .map_err(|problem| invalid(format!("standard input cannot be read: {problem}")))?;
        if !line.trim().eq_ignore_ascii_case("y") {
            let kept = serde_json::json!({"applied": false, "file": file});
            return Ok((
                Reply::result(&local_id("setup"), kept).to_json(),
                0,
                "setup".into(),
            ));
        }
    }
    // the profile, then each opening, each with its key; a step refused stops the set-up with its answer
    let short = &digest[..digest.len().min(32)];
    let (applied, exit, name) = command_with(
        &session,
        url,
        "profile.apply",
        profile_inputs(&plan["profile"]),
        // the service names the key: the same answers make more once a pack is there
        Some(
            plan["profile_key"]
                .as_str()
                .map_or_else(|| format!("setup:{short}:profile"), str::to_string),
        ),
    )?;
    if exit != 0 {
        return Ok((applied, exit, name));
    }
    let mut posted = Vec::new();
    for opening in &openings {
        let inputs = opening["inputs"].as_object().cloned().unwrap_or_default();
        let key = opening["key"].as_str().unwrap_or_default().to_string();
        let (answer, exit, name) =
            command_with(&session, url, "journal.post", inputs, Some(key.clone()))?;
        if exit != 0 {
            return Ok((answer, exit, name));
        }
        let replayed = serde_json::from_str::<Value>(&answer)
            .ok()
            .and_then(|reply| reply["replayed"].as_bool())
            .unwrap_or(false);
        posted.push(
            serde_json::json!({"account": opening["inputs"]["lines"][1]["account"], "key": key,
                                       "replayed": replayed, "result": result_of(&answer)}),
        );
    }
    let done = serde_json::json!({"business": plan["business"], "digest": digest, "profile": result_of(&applied),
                                  "openings": posted, "next": plan["next"], "file": file});
    Ok((
        Reply::result(&local_id("setup"), done).to_json(),
        0,
        "setup".into(),
    ))
}

/// The questions asked one by one on standard error, each answered by a line of standard input and checked by the
/// service (`setup.answer`); a refused answer asked again with why. The answers' text; or the service's refusal (who
/// may not set up, a service away) as the answer to give.
fn ask_the_questions(
    session: &Session,
    url: &str,
) -> Result<Result<String, (String, u8, String)>, Stop> {
    use std::io::BufRead;
    let (asked, exit, name) = read_with(session, url, "setup.questions", &[])?;
    if exit != 0 {
        return Ok(Err((asked, exit, name)));
    }
    let questions = result_of(&asked)["questions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    let mut answers = String::new();
    for question in &questions {
        let code = question["code"].as_str().unwrap_or_default();
        loop {
            let default = question["default"]
                .as_str()
                .map(|words| format!(" [{words}]"))
                .unwrap_or_default();
            eprintln!(
                "{}\n  {}{default}",
                question["asked"].as_str().unwrap_or(code),
                question["form"].as_str().unwrap_or_default()
            );
            let Some(line) = lines.next() else {
                return Err(invalid(format!(
                    "the answers ended before the question {code}: nothing is written and nothing is made"
                )));
            };
            let line = line
                .map_err(|problem| invalid(format!("standard input cannot be read: {problem}")))?;
            let (answered, exit, name) = read_with(
                session,
                url,
                "setup.answer",
                &[
                    ("question", code),
                    ("line", line.trim()),
                    ("answers", &answers),
                ],
            )?;
            if exit == 0 {
                answers = result_of(&answered)["answers"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                break;
            }
            let reply: Value = serde_json::from_str(&answered).unwrap_or(Value::Null);
            if exit != ErrorCode::Invalid.exit_code() {
                return Ok(Err((answered, exit, name)));
            }
            eprintln!(
                "  {}; asked again.",
                reply["error"]["message"].as_str().unwrap_or("refused")
            );
        }
    }
    Ok(Ok(answers))
}

/// `tql apply -f <file> [--stop-on-error]` (M4, task 9): every line of a file run as `tql` would run it alone, the
/// registry asked for once; one report; the exit code is the worst outcome.
fn apply(url: &str, arguments: &[String]) -> Result<(String, u8, String), Stop> {
    let (mut path, mut stop_on_error) = (None, false);
    let mut index = 0;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "-f" | "--file" => {
                path = Some(
                    arguments
                        .get(index + 1)
                        .ok_or_else(|| invalid("-f needs the path of a file of commands"))?
                        .clone(),
                );
                index += 1;
            }
            "--stop-on-error" => stop_on_error = true,
            other => {
                return Err(invalid(format!(
                    "apply takes -f <file> and --stop-on-error, not {other}"
                )));
            }
        }
        index += 1;
    }
    let path = path.ok_or_else(|| invalid(format!("apply needs -f <file>; {USAGE}")))?;
    let bytes = std::fs::read(&path)
        .map_err(|problem| invalid(format!("the file {path} cannot be read: {problem}")))?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| invalid(format!("the file {path} is not text (UTF-8)")))?;
    let digest: String = {
        use sha2::Digest;
        sha2::Sha256::digest(&bytes)
            .iter()
            .take(8)
            .map(|byte| format!("{byte:02x}"))
            .collect()
    };
    let mut session = session(url)?;
    let mut lines = Vec::new();
    let mut counts: Map<String, Value> = OUTCOMES
        .iter()
        .map(|outcome| (outcome.to_string(), Value::from(0)))
        .collect();
    let (mut worst, mut stopped_at) = (0_u8, None);
    for (n, line) in text.lines().enumerate() {
        let number = n + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let (words, key, answer) = match shell_words(line) {
            Err(problem) => (
                None,
                None,
                Err(invalid(format!("line {number}: {problem}"))),
            ),
            Ok(words) => {
                let (key, answer) = apply_line(&session, url, &words, &digest, number);
                // a field added, renamed, retired or restored changes the registry: the lines after it are read
                // against the registry as it now is (found in M5, task 10: an item's own field refused as unknown)
                if words.first().map(String::as_str) == Some("field")
                    && matches!(&answer, Ok((_, 0, _)))
                {
                    session.registry =
                        registry(&session.agent, url, session.authorization.as_deref())?;
                }
                (Some(words), key, answer)
            }
        };
        let (reply, exit, key) = match answer {
            Ok((text, exit, _)) => (
                serde_json::from_str(&text).unwrap_or(Value::Null),
                exit,
                key,
            ),
            Err(stop) => {
                let exit = stop.code.exit_code();
                // nothing was sent when tql itself found the line invalid
                let key = key.filter(|_| stop.code != ErrorCode::Invalid);
                let reply = stopped(stop).to_json();
                (
                    serde_json::from_str(&reply).unwrap_or(Value::Null),
                    exit,
                    key,
                )
            }
        };
        let outcome = outcome_of(&reply, exit);
        if let Some(count) = counts.get_mut(outcome) {
            *count = Value::from(count.as_u64().unwrap_or(0) + 1);
        }
        if worse(exit, worst) {
            worst = exit;
        }
        lines.push(
            serde_json::json!({"line": number, "words": words, "key": key, "exit": exit,
                                      "reply": reply}),
        );
        if stop_on_error && exit != 0 {
            stopped_at = Some(number);
            break;
        }
    }
    let report = serde_json::json!({"file": path, "digest": digest, "lines": lines, "counts": counts,
                                    "stopped_at": stopped_at});
    Ok((
        Reply::result(&local_id("apply"), report).to_json(),
        worst,
        "apply".into(),
    ))
}

/// The answer to print, the exit code and the name it answers for, or what `tql` stopped with.
type Answered = Result<(String, u8, String), Stop>;

/// One line of a file: the key it is sent with, and its answer. A command without `--key` or `--dry-run` gets the
/// file's digest and the line's number as its key.
fn apply_line(
    session: &Session,
    url: &str,
    words: &[String],
    digest: &str,
    number: usize,
) -> (Option<String>, Answered) {
    let name: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .take_while(|word| !word.starts_with("--"))
        .collect();
    // `commands` and `status` are tql's own only alone: `status get` is the read itself
    let own = name.first().copied().filter(|first| {
        OWN_WORDS.contains(first) && (name.len() == 1 || matches!(*first, "apply" | "describe"))
    });
    if let Some(own) = own {
        return (
            None,
            Err(invalid(format!(
                "line {number}: `{own}` is a word of tql itself and is not allowed in a file"
            ))),
        );
    }
    if is_import_upload(words) {
        return (
            None,
            Err(invalid(format!(
                "line {number}: `import upload` reads a file of its own; run it on its own, not in a file of commands"
            ))),
        );
    }
    let mut arguments = words.to_vec();
    let key = if session.registry.command(&name.join(".")).is_none() {
        None
    } else if let Some(at) = words.iter().position(|word| word == "--key") {
        words.get(at + 1).cloned()
    } else if words.iter().any(|word| word == "--dry-run") {
        None
    } else {
        let key = format!("f{digest}-{number}");
        arguments.extend(["--key".to_string(), key.clone()]);
        Some(key)
    };
    (key, run_in(session, url, &arguments))
}

/// What a line came to, as a report counts it.
fn outcome_of(reply: &Value, exit: u8) -> &'static str {
    if exit == 0 {
        if reply["replayed"] == true {
            "replayed"
        } else {
            "done"
        }
    } else {
        reply["error"]["code"]
            .as_str()
            .and_then(ErrorCode::from_name)
            .map(ErrorCode::as_str)
            .unwrap_or("error")
    }
}

/// Whether one exit code is worse than another: 1 (what happened is not known), then 6, 5, 4, 2, 3, then 0.
fn worse(exit: u8, than: u8) -> bool {
    let rank = |code: u8| match code {
        0 => 0,
        3 => 1,
        2 => 2,
        4 => 3,
        5 => 4,
        6 => 5,
        _ => 6,
    };
    rank(exit) > rank(than)
}

/// The words of a line, quoted as in a shell: single quotes keep everything, double quotes keep everything but `\"`
/// and `\\`, and a backslash outside quotes keeps the next character. Nothing is expanded.
fn shell_words(line: &str) -> Result<Vec<String>, String> {
    let (mut words, mut word, mut in_word) = (Vec::new(), String::new(), false);
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(c) => word.push(c),
                        None => return Err("a single quote is not closed".into()),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(c @ ('"' | '\\')) => word.push(c),
                            Some(c) => {
                                word.push('\\');
                                word.push(c);
                            }
                            None => return Err("a double quote is not closed".into()),
                        },
                        Some(c) => word.push(c),
                        None => return Err("a double quote is not closed".into()),
                    }
                }
            }
            '\\' => {
                in_word = true;
                match chars.next() {
                    Some(c) => word.push(c),
                    None => return Err("the line ends with a backslash".into()),
                }
            }
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            c => {
                in_word = true;
                word.push(c);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    Ok(words)
}

/// A report of a file as a person reads it: a row a line (its number, its outcome, its words cut to 60 characters,
/// the rule or the message) with its warnings under it, then where it stopped, then the counts.
fn apply_table(report: &Value) -> String {
    let columns = ["line", "outcome", "words", "message"].map(String::from);
    let (mut cells, mut under) = (Vec::new(), Vec::new());
    for line in report["lines"].as_array().into_iter().flatten() {
        let exit = line["exit"].as_u64().unwrap_or(1) as u8;
        let words = line["words"]
            .as_array()
            .map(|words| words.iter().map(cell).collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        let words = if words.chars().count() > 60 {
            words.chars().take(59).collect::<String>() + "…"
        } else {
            words
        };
        let error = &line["reply"]["error"];
        let message = match error["rule"]["id"].as_str() {
            Some(rule) => format!("{rule}: {}", cell(&error["message"])),
            None => cell(&error["message"]),
        };
        cells.push(vec![
            cell(&line["line"]),
            outcome_of(&line["reply"], exit).to_string(),
            words,
            message,
        ]);
        under.push(warnings_under(&line["reply"]));
    }
    let mut rows = grid_rows(&columns, &cells).into_iter();
    let mut shown = rows.next().unwrap_or_default();
    for (row, warnings) in rows.zip(under) {
        shown.push_str(&row);
        shown.push_str(&warnings);
    }
    if let Some(at) = report["stopped_at"].as_u64() {
        shown.push_str(&format!("stopped at line {at} (--stop-on-error)\n"));
    }
    let counted: Vec<String> = OUTCOMES
        .iter()
        .filter_map(|outcome| {
            let n = report["counts"][*outcome].as_u64().unwrap_or(0);
            (n > 0).then(|| format!("{outcome} {n}"))
        })
        .collect();
    shown.push_str(&format!("counts: {}\n", counted.join(", ")));
    shown
}

/// The warnings of a line's answer as the command by itself says them, set in under its row.
fn warnings_under(reply: &Value) -> String {
    let all = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let mut said: String = all(&reply["result"]["warnings"])
        .iter()
        .map(|warning| format!("warning: {}\n", cell(warning)))
        .collect();
    said.extend(all(&reply["warnings"]).iter().map(warned));
    said.lines().map(|line| format!("      {line}\n")).collect()
}

/// Columns of text, each as wide as its widest cell.
fn grid(columns: &[String], cells: &[Vec<String>]) -> String {
    grid_rows(columns, cells).concat()
}

/// The same row by row, the columns' names first.
fn grid_rows(columns: &[String], cells: &[Vec<String>]) -> Vec<String> {
    let widths: Vec<usize> = columns
        .iter()
        .enumerate()
        .map(|(i, c)| {
            cells
                .iter()
                .map(|r| r[i].chars().count())
                .chain([c.chars().count()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    let line = |values: &[String]| -> String {
        values
            .iter()
            .zip(&widths)
            .map(|(v, w)| format!("{v:<w$}"))
            .collect::<Vec<_>>()
            .join("  ")
            .trim_end()
            .to_string()
            + "\n"
    };
    let mut shown = vec![line(columns)];
    shown.extend(cells.iter().map(|row| line(row)));
    shown
}

/// The service's answer, which must be an envelope: its text, its exit code and the name it answers for.
fn enveloped(status: u16, text: String, name: String) -> Result<(String, u8, String), Stop> {
    match Reply::from_json(&text) {
        Ok(reply) => {
            let code = reply.exit_code();
            Ok((text, code, name))
        }
        Err(problem) => Err(failed(
            format!(
                "the service answered {status} with something that is not an envelope ({problem})"
            ),
            status >= 500,
        )),
    }
}

/// An envelope as a person reads it (M4, task 8): an error or a held command on one line; a command's result on one
/// line; a read's list as a table; a single record as "field: value" lines. Warnings follow.
fn table(text: &str, name: &str) -> String {
    let Ok(reply) = Reply::from_json(text) else {
        return format!("{}\n", text.trim());
    };
    if name == "apply"
        && let Some(report) = reply.result_value()
    {
        return apply_table(report);
    }
    let mut shown = String::new();
    if let Some(body) = reply.error_body() {
        let code = serde_json::to_value(body.code)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        if body.code == ErrorCode::NeedsApproval {
            let approvers = body
                .facts
                .get("approvers")
                .map(field_cell)
                .unwrap_or_default();
            let request = body.facts.get("request").map(cell).unwrap_or_default();
            shown.push_str(&format!(
                "held: {request}, approvers {approvers}: {}\n",
                body.message
            ));
            // the approval page's link, when the ledger has one (M7, task 10b, part 3)
            if let Some(link) = body.facts.get("approval_url").and_then(Value::as_str) {
                shown.push_str(&format!("approve at {link}\n"));
            }
        } else {
            match &body.rule {
                Some(rule) => shown.push_str(&format!("{code}: {}: {}\n", rule.id, body.message)),
                None => shown.push_str(&format!("{code}: {}\n", body.message)),
            }
            if let Some(instead) = body.facts.get("instead") {
                shown.push_str(&to_run(instead));
            }
        }
    } else if let Some(result) = reply.result_value() {
        // a command's answer carries its key, or is a preview; a read's never does (M4, task 10: the shape of the
        // result does not say, as a command's result may hold the balances it moved)
        let preview = reply.kind() == ReplyKind::Preview;
        let command = preview || reply.idempotency_key().is_some();
        // a read's list: the first list of records in its result; its warnings are no list, and stand below
        let list = result.as_object().and_then(|object| {
            object
                .iter()
                .filter(|(field, _)| *field != "warnings")
                .find_map(|(_, value)| {
                    value
                        .as_array()
                        .filter(|rows| !rows.is_empty() && rows.iter().all(Value::is_object))
                })
        });
        if preview {
            shown.push_str(&format!("preview: {name} (nothing written)\n"));
        } else if command {
            let replayed = if reply.is_replayed() {
                " (the stored answer)"
            } else {
                ""
            };
            shown.push_str(&format!("done: {name}{replayed}\n"));
        } else if name == "describe" {
            shown.push_str(&describe_table(result));
        } else if name == "approval.get" && result["inputs"].is_object() {
            shown.push_str(&request_table(result));
        } else if name == "taxreturn.get" && result["text"].is_string() {
            // the return as its owner reads it (M8, task 7a)
            shown.push_str(result["text"].as_str().unwrap_or_default());
        } else if let Some(rows) = list {
            shown.push_str(&rows_table(rows));
        } else {
            for (field, value) in result.as_object().into_iter().flatten() {
                if field != "warnings" || !value.is_array() {
                    shown.push_str(&format!("{field}: {}\n", field_cell(value)));
                }
            }
        }
        for warning in result["warnings"].as_array().into_iter().flatten() {
            shown.push_str(&format!("warning: {}\n", cell(warning)));
        }
    }
    for warning in reply.warnings() {
        shown.push_str(&warned(warning));
    }
    shown
}

/// A warning beside an answer, as a person reads it: its words and what to run instead, else the whole of it.
fn warned(warning: &Value) -> String {
    match (warning["message"].as_str(), warning.get("instead")) {
        (Some(message), Some(instead)) => {
            format!("warning: {message}\n{}", to_run(instead))
        }
        _ => format!("warning: {}\n", cell(warning)),
    }
}

/// The commands an answer says to run instead, a line each, as they are typed (M8).
fn to_run(instead: &Value) -> String {
    let lines = instead.as_array().into_iter().flatten();
    lines.map(|line| format!("  {}\n", cell(line))).collect()
}

/// A request as who decides on it reads it: its inputs in the words the service gives beside them, and as they were sent.
fn request_table(request: &Value) -> String {
    let said = &request["said"];
    let mut shown = String::new();
    for (field, value) in request.as_object().into_iter().flatten() {
        // said beside what it is of, not by itself
        if field == "said" || field == "inputs" || field.ends_with("_said") {
            continue;
        }
        match request[format!("{field}_said").as_str()].as_str() {
            Some(words) => shown.push_str(&format!("{field}: {words}\n")),
            None => shown.push_str(&format!("{field}: {}\n", field_cell(value))),
        }
    }
    shown.push_str("inputs:\n");
    let one = |value: &Value, said: &Value| match (said["$said"].as_str(), said["$name"].as_str()) {
        (Some(words), _) => format!("{words} ({})", cell(value)),
        (_, Some(name)) => format!("{} ({name})", cell(value)),
        _ => field_cell(value),
    };
    for (name, value) in request["inputs"].as_object().into_iter().flatten() {
        match value
            .as_array()
            .filter(|rows| rows.iter().all(Value::is_object) && !rows.is_empty())
        {
            None => shown.push_str(&format!("  {name}: {}\n", one(value, &said[name.as_str()]))),
            Some(rows) => {
                shown.push_str(&format!("  {name}:\n"));
                let spoken: Vec<Value> = rows
                    .iter()
                    .enumerate()
                    .map(|(n, row)| {
                        let fields = row.as_object().into_iter().flatten().map(|(field, value)| {
                            (
                                field.clone(),
                                Value::String(one(value, &said[name.as_str()][n][field.as_str()])),
                            )
                        });
                        Value::Object(fields.collect())
                    })
                    .collect();
                for line in rows_table(&spoken).lines() {
                    shown.push_str(&format!("    {line}\n"));
                }
            }
        }
    }
    shown
}

/// Rows as a table: one column per field, in the order the first row gives them, then any others.
fn rows_table(rows: &[Value]) -> String {
    let mut columns: Vec<String> = Vec::new();
    for row in rows {
        for field in row
            .as_object()
            .into_iter()
            .flatten()
            .map(|(field, _)| field)
        {
            if !columns.contains(field) {
                columns.push(field.clone());
            }
        }
    }
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|row| columns.iter().map(|c| cell(&row[c.as_str()])).collect())
        .collect();
    let widths: Vec<usize> = columns
        .iter()
        .enumerate()
        .map(|(i, c)| {
            cells
                .iter()
                .map(|r| r[i].chars().count())
                .chain([c.chars().count()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    let line = |values: &[String]| -> String {
        values
            .iter()
            .zip(&widths)
            .map(|(v, w)| format!("{v:<w$}"))
            .collect::<Vec<_>>()
            .join("  ")
            .trim_end()
            .to_string()
            + "\n"
    };
    let mut shown = line(&columns);
    for row in &cells {
        shown.push_str(&line(row));
    }
    shown
}

/// A value on a line of its own: nothing is "none", and a list of words is the words.
fn field_cell(value: &Value) -> String {
    match value {
        Value::Null => "none".into(),
        Value::Array(items) if items.is_empty() => "none".into(),
        Value::Array(items) if items.iter().all(Value::is_string) => {
            items.iter().map(cell).collect::<Vec<_>>().join(", ")
        }
        other => cell(other),
    }
}

/// A command or a read as `tql describe` shows it to a person: what it is, who may run it, its inputs by their flags,
/// the rules that apply in words, an example, and the error codes with their exit codes.
fn describe_table(described: &Value) -> String {
    let mut shown = format!(
        "{} ({}): {}\n",
        cell(&described["name"]),
        cell(&described["kind"]),
        cell(&described["summary"])
    );
    let permission = &described["permission"];
    shown.push_str(&format!(
        "permission: {}, {} or {}\n",
        cell(&permission["resource"]),
        cell(&permission["group"]),
        cell(&permission["all"])
    ));
    let inputs: Vec<InputSpec> =
        serde_json::from_value(described["inputs"].clone()).unwrap_or_default();
    let needs_reason = described["reason"] == "required";
    if inputs.is_empty() && !needs_reason {
        shown.push_str("inputs: none\n");
    } else {
        shown.push_str("inputs:\n");
        let mut rows: Vec<Vec<String>> = inputs
            .iter()
            .map(|spec| {
                let kind = serde_json::to_value(spec.kind)
                    .ok()
                    .and_then(|kind| kind.as_str().map(str::to_string))
                    .unwrap_or_default();
                let what = if spec.choices.is_empty() {
                    spec.summary.clone()
                } else {
                    format!("{} ({})", spec.summary, spec.choices.join(", "))
                };
                let required = if spec.required { "required" } else { "" };
                vec![
                    format!("  --{}", flag_of(spec)),
                    kind,
                    required.into(),
                    what,
                ]
            })
            .collect();
        if needs_reason {
            let row = ["  --reason", "text", "required", "Why: kept with the event"];
            rows.push(row.map(String::from).to_vec());
        }
        let columns = ["  flag", "kind", "", "what"].map(String::from);
        shown.push_str(&grid(&columns, &rows));
        if inputs.iter().any(|input| input.name == "reason") {
            shown.push_str("Use --change-reason for the reason recorded with the event.\n");
        }
    }
    let rules: Vec<String> = described["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|rule| format!("  {}\n", cell(&rule["words"])))
        .collect();
    if rules.is_empty() {
        shown.push_str("rules: none apply\n");
    } else {
        shown.push_str("rules:\n");
        shown.push_str(&rules.concat());
    }
    shown.push_str(&format!("example: {}\n", cell(&described["example"])));
    let errors: Vec<String> = described["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|error| format!("{} {}", cell(&error["code"]), cell(&error["exit"])))
        .collect();
    shown.push_str(&format!("errors: {}\n", errors.join(", ")));
    shown.push_str(&format!(
        "registry: {}\n",
        cell(&described["registry_version"])
    ));
    shown
}

fn cell(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// How long an answer may take. The verification of the whole chain takes minutes in a big shop: it is waited for, an hour.
fn time_limit(name: &str) -> Duration {
    Duration::from_secs(if name == "audit.verify" { 3600 } else { 60 })
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(tls_provider()))
        .build();
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(3)))
        .timeout_global(Some(time_limit("")))
        .tls_config(tls)
        .build()
        .into()
}

/// TLS as `tql` speaks it (M7, task 9a; decision 0009): the TLS 1.3 cipher suites only, so TLS 1.2 cannot be agreed
/// whatever the other side offers; the hybrid post-quantum key exchange first, then X25519 for a gateway on the way
/// that has no hybrid one (the service's own TLS is held to the hybrid exchange on its side).
fn tls_provider() -> rustls::crypto::CryptoProvider {
    use rustls::crypto::aws_lc_rs::{default_provider, kx_group};
    let base = default_provider();
    rustls::crypto::CryptoProvider {
        cipher_suites: base
            .cipher_suites
            .iter()
            .copied()
            .filter(|suite| suite.version() == &rustls::version::TLS13)
            .collect(),
        kx_groups: vec![kx_group::X25519MLKEM768, kx_group::X25519],
        ..base
    }
}

/// A request that failed in TLS, in words: a certificate this machine does not trust (or for another name) is not
/// the service being down, and sending again will not help. `None` when the failure is not TLS's.
fn tls_problem(problem: &ureq::Error, url: &str) -> Option<Stop> {
    let found = match problem {
        ureq::Error::Rustls(inner) => Some(inner),
        ureq::Error::Io(io) => io
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<rustls::Error>()),
        _ => None,
    }?;
    Some(match found {
        rustls::Error::InvalidCertificate(cause) => {
            use rustls::CertificateError::{
                Expired, ExpiredContext, NotValidForName, NotValidForNameContext, UnknownIssuer,
            };
            let why = match cause {
                UnknownIssuer => {
                    "is signed by an authority this machine does not trust".to_string()
                }
                NotValidForName | NotValidForNameContext { .. } => {
                    "is for another name".to_string()
                }
                Expired | ExpiredContext { .. } => "has expired".to_string(),
                // webpki names it only inside an opaque error: a self-signed authority used as the service's own
                other if format!("{other:?}").contains("CaUsedAsEndEntity") => {
                    "is an authority's own, not a service's: use a certificate the authority signed for the service"
                        .to_string()
                }
                other => format!("was refused ({other:?})"),
            };
            failed(
                format!(
                    "the service at {url} is not trusted: its certificate {why}. A certificate is trusted when this \
                     machine trusts its authority: add it to the machine's store, or name a file of authorities in \
                     SSL_CERT_FILE"
                ),
                false,
            )
        }
        // the machine's store gave no authority at all (an empty SSL_CERT_FILE, a machine with no store): found by M7,
        // task 10a, when the words were those of a failed handshake
        rustls::Error::General(text) if text.contains("No CA certificates") => failed(
            format!(
                "the service at {url} is not trusted: this machine trusts no certificate authority at all. Name a file \
                 of authorities in SSL_CERT_FILE, such as the ledger's tls-root.crt, or add it to the machine's store"
            ),
            false,
        ),
        other => failed(
            format!(
                "the service at {url} and tql could not agree a secure connection (tql speaks TLS 1.3 only): {other}"
            ),
            false,
        ),
    })
}

/// Whether `tql` may send to this address (M7, task 9a): https anywhere; http only to this machine, written as
/// `localhost`, a 127.x.x.x address or `[::1]`. The address is judged as written, never by what a name resolves to.
fn address_allowed(url: &str) -> Result<(), String> {
    let written = url.to_ascii_lowercase();
    if written.starts_with("https://") {
        return Ok(());
    }
    let Some(rest) = written.strip_prefix("http://") else {
        return Err(format!(
            "LEDGER_URL is {url:?}: write https://<address>, or http:// for this machine only"
        ));
    };
    let refused = || {
        format!(
            "LEDGER_URL is {url}: tql sends over plain http only to this machine (localhost, 127.x.x.x or [::1]); \
             give another machine's address as https://"
        )
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return Err(refused());
    }
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => match bracketed.split_once(']') {
            Some((host, after)) if after.is_empty() || after.starts_with(':') => host,
            _ => return Err(refused()),
        },
        None => authority.split(':').next().unwrap_or_default(),
    };
    let this_machine = host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback());
    if this_machine { Ok(()) } else { Err(refused()) }
}

/// The credential to send (M3, task 3): `LEDGER_CREDENTIAL`, else the file named by `LEDGER_CREDENTIAL_FILE`, else
/// `~/.config/tql/credential` if it is there. A file that others can read is refused, and nothing is sent. Never
/// printed.
fn credential() -> Result<Option<String>, Stop> {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(credential) = std::env::var("LEDGER_CREDENTIAL") {
        return Ok(Some(credential.trim().to_string()).filter(|credential| !credential.is_empty()));
    }
    let path = match std::env::var("LEDGER_CREDENTIAL_FILE") {
        Ok(path) => std::path::PathBuf::from(path),
        Err(_) => match std::env::var("HOME") {
            Ok(home) => std::path::Path::new(&home).join(".config/tql/credential"),
            Err(_) => return Ok(None),
        },
    };
    let Ok(metadata) = std::fs::metadata(&path) else {
        return Ok(None);
    };
    if metadata.permissions().mode() & 0o077 != 0 {
        return Err(invalid(format!(
            "the credential file {} can be read by others: make it its owner's only (chmod 600)",
            path.display()
        )));
    }
    let text = std::fs::read_to_string(&path).map_err(|problem| {
        invalid(format!(
            "the credential file {} cannot be read: {problem}",
            path.display()
        ))
    })?;
    Ok(Some(text.trim().to_string()).filter(|credential| !credential.is_empty()))
}

fn registry(agent: &ureq::Agent, url: &str, authorization: Option<&str>) -> Result<Registry, Stop> {
    let mut get = agent.get(format!("{url}/v1/commands"));
    if let Some(authorization) = authorization {
        get = get.header("Authorization", authorization);
    }
    let (status, text) = read_answer(get.call(), url)?;
    let reply = Reply::from_json(&text).map_err(|problem| {
        failed(
            format!("the registry came back {status} and is not an envelope ({problem})"),
            true,
        )
    })?;
    // a refusal (no credential, or not a good one) is the service's own answer, with its code and words: forbidden, exit 5
    if let Some(error) = reply.error_body() {
        return Err(Stop {
            code: error.code,
            message: error.message.clone(),
            retry: error.retry,
            key: None,
        });
    }
    let value = reply.result_value().cloned().ok_or_else(|| {
        failed(
            format!("the service did not give its registry ({status})"),
            true,
        )
    })?;
    serde_json::from_value(value)
        .map_err(|problem| failed(format!("the registry cannot be read: {problem}"), false))
}

fn read_answer(
    answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    url: &str,
) -> Result<(u16, String), Stop> {
    let mut response = answer.map_err(|problem| {
        tls_problem(&problem, url).unwrap_or_else(|| {
            failed(
                format!("the service at {url} does not answer: {problem}"),
                true,
            )
        })
    })?;
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().map_err(|problem| {
        failed(
            format!("the answer of the service at {url} could not be read: {problem}"),
            true,
        )
    })?;
    Ok((status, text))
}

fn known(registry: &Registry) -> String {
    registry
        .commands
        .iter()
        .chain(&registry.reads)
        .map(|info| info.name.replace('.', " "))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A command or a read as the flags give it.
struct Call {
    inputs: Map<String, Value>,
    key: Option<String>,
    dry_run: bool,
    reason: Option<String>,
    /// The token of a preview: the commit is refused if what the preview read has changed (M4, task 3).
    state_token: Option<String>,
}

/// The flag of an input: its name with dashes, and in the singular for a list of records.
fn flag_of(spec: &InputSpec) -> String {
    let name = spec.name.replace('_', "-");
    match spec.kind {
        InputKind::Records => name.strip_suffix('s').map(str::to_string).unwrap_or(name),
        _ => name,
    }
}

fn read_flags(info: &CommandInfo, flags: &[String]) -> Result<Call, Stop> {
    let mut call = Call {
        inputs: Map::new(),
        key: None,
        dry_run: false,
        reason: None,
        state_token: None,
    };
    // A command can have a reason of its own (contact.plan). In that case
    // use the same name for the event reason as the tool interface does.
    let reason_flag = if info.inputs.iter().any(|input| input.name == "reason") {
        "change-reason"
    } else {
        "reason"
    };
    let mut json: Option<Map<String, Value>> = None;
    let mut index = 0;
    while index < flags.len() {
        let flag = flags[index].as_str();
        let Some(word) = flag.strip_prefix("--") else {
            return Err(invalid(format!(
                "{flag:?} is not a flag: every input is written --<name> <value>"
            )));
        };
        let value = |index: usize| -> Result<String, Stop> {
            match flags.get(index + 1) {
                Some(value) if !value.starts_with("--") => Ok(value.clone()),
                _ => Err(invalid(format!("--{word} needs a value"))),
            }
        };
        match word {
            "dry-run" => call.dry_run = true,
            "key" => {
                call.key = Some(value(index)?);
                index += 1;
            }
            _ if word == reason_flag => {
                call.reason = Some(value(index)?);
                index += 1;
            }
            "state-token" => {
                call.state_token = Some(value(index)?);
                index += 1;
            }
            "json" => {
                let text = value(index)?;
                let parsed: Value = serde_json::from_str(&text)
                    .map_err(|problem| invalid(format!("--json is not JSON: {problem}")))?;
                let Value::Object(inputs) = parsed else {
                    return Err(invalid(
                        "--json must be an object of inputs, {\"name\": value, ...}",
                    ));
                };
                json = Some(inputs);
                index += 1;
            }
            _ => {
                let Some(spec) = info.inputs.iter().find(|spec| flag_of(spec) == word) else {
                    let flags: Vec<String> = info
                        .inputs
                        .iter()
                        .map(|spec| format!("--{}", flag_of(spec)))
                        .collect();
                    return Err(invalid(format!(
                        "--{word} is not an input of {}; its inputs are {}",
                        info.name,
                        flags.join(", ")
                    )));
                };
                match spec.kind {
                    InputKind::Flag => {
                        let given = flags.get(index + 1).map(String::as_str);
                        let on = match given {
                            Some("true") => {
                                index += 1;
                                true
                            }
                            Some("false") => {
                                index += 1;
                                false
                            }
                            _ => true,
                        };
                        set(&mut call.inputs, spec, word, Value::Bool(on))?;
                    }
                    InputKind::Records => {
                        let record = record(spec, word, &value(index)?)?;
                        index += 1;
                        let list = call
                            .inputs
                            .entry(spec.name.clone())
                            .or_insert_with(|| Value::Array(Vec::new()));
                        if let Value::Array(list) = list {
                            list.push(record);
                        }
                    }
                    _ => {
                        let typed = typed(spec, &format!("--{word}"), &value(index)?)?;
                        index += 1;
                        set(&mut call.inputs, spec, word, typed)?;
                    }
                }
            }
        }
        index += 1;
    }
    if let Some(inputs) = json {
        if !call.inputs.is_empty() {
            return Err(invalid(
                "--json gives all the inputs at once: use it alone, without input flags",
            ));
        }
        call.inputs = inputs;
    }
    for spec in info.inputs.iter().filter(|spec| spec.required) {
        if !call.inputs.contains_key(&spec.name) {
            return Err(invalid(format!(
                "--{} is required: {}",
                flag_of(spec),
                spec.summary
            )));
        }
    }
    Ok(call)
}

fn set(
    inputs: &mut Map<String, Value>,
    spec: &InputSpec,
    word: &str,
    value: Value,
) -> Result<(), Stop> {
    if inputs.insert(spec.name.clone(), value).is_some() {
        return Err(invalid(format!("--{word} is given twice")));
    }
    Ok(())
}

/// One record of a list: `field=value,field=value`.
fn record(spec: &InputSpec, word: &str, text: &str) -> Result<Value, Stop> {
    let mut record = Map::new();
    for pair in text.split(',') {
        let Some((field, value)) = pair.split_once('=') else {
            return Err(invalid(format!("--{word}: {pair:?} is not field=value")));
        };
        let field = field.trim();
        let Some(field_spec) = spec.fields.iter().find(|candidate| candidate.name == field) else {
            let names: Vec<&str> = spec
                .fields
                .iter()
                .map(|candidate| candidate.name.as_str())
                .collect();
            return Err(invalid(format!(
                "--{word}: {field} is not a field; the fields are {}",
                names.join(", ")
            )));
        };
        let typed = typed(field_spec, &format!("--{word} {field}"), value.trim())?;
        if record.insert(field.to_string(), typed).is_some() {
            return Err(invalid(format!("--{word}: {field} is given twice")));
        }
    }
    Ok(Value::Object(record))
}

/// A value as its kind is sent: whole numbers and flags as JSON, everything else as text. The service checks the rest.
fn typed(spec: &InputSpec, named: &str, text: &str) -> Result<Value, Stop> {
    match spec.kind {
        // named texts, written name:value;name:value (a comma already separates the fields of a record)
        InputKind::Pairs => {
            let mut pairs = Map::new();
            for pair in text.split(';').filter(|pair| !pair.trim().is_empty()) {
                let (name, value) = pair
                    .split_once(':')
                    .ok_or_else(|| invalid(format!("{named}: {pair:?} is not name:value")))?;
                pairs.insert(
                    name.trim().to_string(),
                    Value::String(value.trim().to_string()),
                );
            }
            Ok(Value::Object(pairs))
        }
        // texts, written with a bar between them: a text may hold a comma, which separates the fields of a record
        InputKind::Texts => Ok(Value::Array(
            text.split('|')
                .map(|one| Value::String(one.to_string()))
                .collect(),
        )),
        InputKind::Codes => Ok(Value::Array(
            text.split(',')
                .map(|word| Value::String(word.trim().to_string()))
                .collect(),
        )),
        InputKind::Integer => text.parse::<i64>().map(Value::from).map_err(|_| {
            invalid(format!(
                "{named}: {}={text} is not a whole number",
                spec.name
            ))
        }),
        InputKind::Flag => match text {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => Err(invalid(format!(
                "{named}: {}={text} is not true or false",
                spec.name
            ))),
        },
        _ => Ok(Value::String(text.to_string())),
    }
}

/// An id that will not repeat: for the key `tql` makes and for its own envelopes.
fn local_id(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{prefix}-{nanos:x}-{:x}", std::process::id())
}

#[cfg(test)]
mod tests {
    use super::{ErrorCode, address_allowed, save};

    #[test]
    fn https_anywhere_and_http_on_this_machine_are_taken() {
        for url in [
            "http://localhost",
            "http://localhost:7460",
            "http://127.0.0.1:7460",
            "http://127.1.2.3",
            "http://[::1]:7460",
            "HTTP://127.0.0.1:7460",
            "https://ledger.example.com",
            "https://192.168.1.10:8443",
            "https://ledger.local/",
        ] {
            assert_eq!(address_allowed(url), Ok(()), "{url} is taken");
        }
    }

    #[test]
    fn http_to_another_machine_is_refused() {
        for url in [
            "http://192.168.1.10",
            "http://192.168.1.10:7460",
            "http://ledger.local",
            "http://0.0.0.0:7460",
            "http://[::]:7460",
            "http://localhost.example.com",
            "http://127.0.0.1.example.com",
            "http://127.0.0.1@example.com",
            // a host and a port before the `@`, the way a password would be written; split so that the scan for a
            // password inside an address does not take it for one
            concat!("http://127.0.0.1:7460", "@ledger.example.com"),
            "http://[::ffff:192.168.1.10]",
        ] {
            assert!(address_allowed(url).is_err(), "{url} is refused");
        }
    }

    #[test]
    fn an_address_without_its_scheme_is_refused() {
        for url in [
            "127.0.0.1:7460",
            "ledger.example.com",
            "ftp://127.0.0.1",
            "",
        ] {
            assert!(address_allowed(url).is_err(), "{url:?} is refused");
        }
    }

    #[test]
    fn the_refusal_names_the_rule_and_the_https_form() {
        let said = address_allowed("http://192.168.1.10:7460").unwrap_err();
        assert!(
            said.contains("http://192.168.1.10:7460"),
            "it names the address: {said}"
        );
        assert!(said.contains("https://"), "it names the https form: {said}");
        assert!(said.contains("this machine"), "it names the rule: {said}");
    }

    fn a_file(bytes: &[u8]) -> ledger_api::FileAnswer {
        ledger_api::FileAnswer::of("text/csv; charset=utf-8", "day.csv", bytes)
    }

    fn a_new_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("tql-save-{name}-{}", std::process::id()))
    }

    #[test]
    fn exd_011_a_file_is_saved_only_when_it_is_its_digest() {
        let path = a_new_path("tampered");
        let mut file = a_file(b"a,b\r\n");
        file.digest = a_file(b"a,c\r\n").digest;
        let stop = save(&file, &path).unwrap_err();
        assert!(
            stop.message.contains("nothing was written"),
            "{}",
            stop.message
        );
        assert!(!path.exists());
    }

    #[test]
    fn exd_011_a_file_that_is_there_is_never_written_over() {
        let path = a_new_path("there");
        std::fs::write(&path, b"mine").unwrap();
        let stop = save(&a_file(b"a,b\r\n"), &path).unwrap_err();
        assert_eq!(stop.code, ErrorCode::Invalid);
        assert_eq!(std::fs::read(&path).unwrap(), b"mine");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn exd_011_a_good_file_is_saved_whole() {
        let path = a_new_path("good");
        assert_eq!(save(&a_file(b"a,b\r\n1,2\r\n"), &path).unwrap(), 10);
        assert_eq!(std::fs::read(&path).unwrap(), b"a,b\r\n1,2\r\n");
        std::fs::remove_file(&path).unwrap();
    }
}
