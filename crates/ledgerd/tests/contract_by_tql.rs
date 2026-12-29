//! The contract, every line of it, through `tql` and the real service (milestone M8). The first end-to-end run over all
//! phases found a read that could not be asked from `tql` at all, and a command whose own example was refused: each was
//! right by itself, and no test asked for the whole list. Here every read is asked with every input it has, and every
//! command's own example is sent as `describe` gives it. Written before the code.

use ledger_api::{InputKind, InputSpec};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;

mod support;
use support::Service;

fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{} is not built: run the whole check first",
        path.display()
    );
    path
}

/// One call, in a folder of its own: its exit code, its envelope, and what it said if that is no envelope.
fn tql(service: &Service, credential: &str, arguments: &[String]) -> (i32, Value, String) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .args(["--output", "json"])
        .current_dir(std::env::temp_dir())
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
        said,
    )
}

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_string).collect()
}

async fn business() -> (TestDb, Service, String) {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Bugis Shoes",
            "--time-zone",
            "Asia/Singapore",
        ])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(init.status.success());
    let owner = db.credential("owner").await;
    let service = Service::start(&db);
    (db, service, owner)
}

/// A value of an input's kind, as `tql` takes it.
fn value(spec: &InputSpec) -> String {
    match spec.kind {
        InputKind::Text => "some words, and more".into(),
        InputKind::Code => "X-1".into(),
        InputKind::Decimal => "1.5".into(),
        InputKind::Integer => "1".into(),
        InputKind::Time => "2026-12-01T10:00:00+08:00".into(),
        InputKind::Date => "2026-12-01".into(),
        InputKind::Choice => spec.choices.first().cloned().unwrap_or_default(),
        InputKind::Flag => "true".into(),
        InputKind::Codes => "X-1,X-2".into(),
        InputKind::Texts => "one, with a comma|two".into(),
        InputKind::Pairs => "a:b;c:d, and e".into(),
        InputKind::Records => spec
            .fields
            .iter()
            .map(|field| format!("{}={}", field.name, value(field).replace(',', "")))
            .collect::<Vec<_>>()
            .join(","),
    }
}

/// How `validate` names each kind an input was not of.
const KINDS: [&str; 10] = [
    " is not text",
    " is not a code (",
    " is not a decimal number written as a string",
    " is not a whole number",
    " is not a time with its offset",
    " is not a day, such as",
    " is not one of ",
    " is not true or false",
    " is not a list of at least one ",
    " is not named texts, such as",
];

/// Every read of the registry, with each input it has and no other but those it requires: none is refused for its kind.
#[tokio::test]
async fn every_read_takes_every_input_it_names() {
    let (_db, service, owner) = business().await;
    let (mut asked, mut wrong) = (0, Vec::new());
    for read in &support::registry().reads {
        let required: Vec<&InputSpec> = read.inputs.iter().filter(|input| input.required).collect();
        for input in &read.inputs {
            let mut args = words(&read.name.replace('.', " "));
            for spec in required
                .iter()
                .copied()
                .filter(|spec| spec.name != input.name)
                .chain([input])
            {
                let flag = spec.name.replace('_', "-");
                let flag = match spec.kind {
                    InputKind::Records => flag.strip_suffix('s').unwrap_or(&flag).to_string(),
                    _ => flag,
                };
                args.extend([format!("--{flag}"), value(spec)]);
            }
            let (code, reply, said) = tql(&service, &owner, &args);
            asked += 1;
            // the gate's words for an input that is not of its kind (`validate`): "<input>: <what was sent> is not <kind>".
            // A value that is of its kind and that nothing here has is another matter: "X-1 is not a field of an event"
            let message = reply["error"]["message"].as_str().unwrap_or_default();
            let of_its_kind = !message.starts_with(&format!("{}: ", input.name))
                || !KINDS.iter().any(|kind| message.contains(kind));
            if !of_its_kind || (code != 0 && reply["error"].is_null()) {
                wrong.push(format!("{}: {said}", args.join(" ")));
            }
        }
    }
    assert!(asked > 40, "{asked} asked");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The one the first run found: a row of a rate table by its keys.
#[tokio::test]
async fn a_rate_row_is_found_by_its_keys() {
    let (_db, service, owner) = business().await;
    for line in [
        "ratetable define --code leave --name Leave --keys level:text --values days:number --key k1",
        "raterow set --table leave --keys level:G2 --values days:14 --valid-from 2026-01-01 --key k2",
    ] {
        let (code, _, said) = tql(&service, &owner, &words(line));
        assert_eq!(code, 0, "{line}: {said}");
    }
    let (code, reply, said) = tql(
        &service,
        &owner,
        &words("raterow find --table leave --keys level:G2 --on 2026-06-01"),
    );
    assert_eq!(code, 0, "{said}");
    assert!(reply["result"].to_string().contains("14"), "{reply}");
}

/// Every command's own example, with values put where it names a kind, sent as a dry run: whatever else is wrong with made
/// up values, nothing is missing.
#[tokio::test]
async fn every_example_is_whole() {
    let (db, service, mut owner) = business().await;
    let mut lacking = Vec::new();
    for (n, command) in support::registry().commands.iter().enumerate() {
        // not everything is the owner's to run, and a key that tries thirty such things rests: a new one before that
        if n > 0 && n.is_multiple_of(20) {
            owner = db.credential("owner").await;
        }
        let (code, described, said) = tql(
            &service,
            &owner,
            &words(&format!("describe {}", command.name.replace('.', " "))),
        );
        assert_eq!(code, 0, "{}: {said}", command.name);
        let example = described["result"]["example"].as_str().unwrap().to_string();
        let mut args: Vec<String> = words(&example)
            .iter()
            .skip(1)
            .map(|word| {
                [
                    // a code of every sort: a rate table's takes lower case only
                    ("<code>", "x1"),
                    ("<text>", "words"),
                    ("<decimal>", "1.5"),
                    ("<integer>", "1"),
                    ("<time>", "2026-12-01T10:00:00+08:00"),
                    ("<date>", "2026-12-01"),
                    ("<codes>", "X-1"),
                    ("<texts>", "one"),
                    ("<pairs>", "a:b"),
                ]
                .iter()
                .fold(word.clone(), |word, (kind, value)| {
                    word.replace(kind, value)
                })
            })
            .collect();
        args.push("--dry-run".into());
        let (code, reply, said) = tql(&service, &owner, &args);
        let message = reply["error"]["message"]
            .as_str()
            .unwrap_or(&said)
            .to_string();
        let missing = ["required", " needs ", " need ", "give "]
            .iter()
            .any(|word| message.contains(word));
        if code == 4 && missing {
            lacking.push(format!("{example}: {message}"));
        }
    }
    assert!(
        lacking.is_empty(),
        "{} examples:\n{}",
        lacking.len(),
        lacking.join("\n")
    );
}

/// A command that needs a reason says so where its inputs are listed, and in its example.
#[tokio::test]
async fn a_command_that_needs_a_reason_says_so() {
    let (_db, service, owner) = business().await;
    let (_, described, _) = tql(&service, &owner, &words("describe party redact"));
    assert_eq!(described["result"]["reason"], "required", "{described}");
    assert_eq!(
        described["result"]["example"],
        "tql party redact --code <code> --reason <text>"
    );
    let (_, other, _) = tql(&service, &owner, &words("describe party add"));
    assert_eq!(other["result"]["reason"], "optional");
    let (_, read, _) = tql(&service, &owner, &words("describe record get"));
    assert!(
        read["result"].get("reason").is_none(),
        "a read takes no reason: {read}"
    );
    let table = Command::new(program("tql"))
        .args(["describe", "party", "redact", "--output", "table"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &owner)
        .output()
        .unwrap();
    let table = String::from_utf8_lossy(&table.stdout).to_string();
    let row = table
        .lines()
        .find(|line| line.contains("--reason"))
        .unwrap_or_default();
    assert!(row.contains("required"), "{table}");
}

/// Every command, by someone without a role: the dry run is refused as the commit is, in the same words. A plan tells what
/// it would do, and that is for who may do it.
#[tokio::test]
async fn a_dry_run_is_refused_as_its_commit_is() {
    let (db, service, owner) = business().await;
    let (code, _, said) = tql(
        &service,
        &owner,
        &words("actor add --code kim --kind person --key a1"),
    );
    assert_eq!(code, 0, "{said}");
    let mut told = Vec::new();
    for command in &support::registry().commands {
        let name = &command.name;
        // a key of its own for each: one that tried them all would be made to rest
        let kim = db.credential("kim").await;
        let send = |dry_run: bool| -> (u16, Value) {
            use std::io::{Read, Write};
            let address = service.url.trim_start_matches("http://");
            let mut stream = std::net::TcpStream::connect(address).unwrap();
            let (more, key) = if dry_run {
                ("?dry_run=true", "")
            } else {
                ("", "Idempotency-Key: k1\r\n")
            };
            let body = "{\"inputs\": {}}";
            let request = format!(
                "POST /v1/commands/{name}{more} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nAuthorization: Bearer {kim}\r\n\
                 {key}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(request.as_bytes()).unwrap();
            let mut text = String::new();
            stream.read_to_string(&mut text).unwrap();
            let status = text
                .split(' ')
                .nth(1)
                .and_then(|code| code.parse().ok())
                .unwrap_or(0);
            let body = text.split_once("\r\n\r\n").map_or("", |(_, body)| body);
            (
                status,
                serde_json::from_str::<Value>(body).unwrap_or(Value::Null)["error"].clone(),
            )
        };
        let (commit, preview) = (send(false), send(true));
        if commit != preview || commit.0 != 403 {
            told.push(format!("{name}: {commit:?} but {preview:?}"));
        }
    }
    assert!(told.is_empty(), "{}", told.join("\n"));
}

/// What is wrong with a file is told to who may apply it: anyone else is refused first, in a dry run too.
#[tokio::test]
async fn what_is_sent_is_read_for_who_may_send_it() {
    let (db, service, owner) = business().await;
    for line in [
        "actor add --code ana --kind person --key a1",
        "role grant --actor ana --role staff --units ROOT --key a2",
    ] {
        let (code, _, said) = tql(&service, &owner, &words(line));
        assert_eq!(code, 0, "{said}");
    }
    let ana = db.credential("ana").await;
    let file = std::env::temp_dir().join(format!("no-profile-{}.toml", std::process::id()));
    std::fs::write(&file, "this is [no profile").unwrap();
    let line = format!("profile apply {}", file.display());
    for (who, more, exit) in [
        (&ana, "--dry-run", 5),
        (&ana, "--key p1", 5),
        (&owner, "--dry-run", 4),
    ] {
        let (code, _, said) = tql(&service, who, &words(&format!("{line} {more}")));
        assert_eq!(code, exit, "{more}: {said}");
    }
    std::fs::remove_file(&file).ok();
    // and a page of an import that cannot be
    for (who, exit) in [(&ana, 5), (&owner, 4)] {
        let (code, _, said) = tql(
            &service,
            who,
            &words("import apply --batch IMP-1 --limit 5000 --key i1"),
        );
        assert_eq!(code, exit, "{said}");
    }
}
