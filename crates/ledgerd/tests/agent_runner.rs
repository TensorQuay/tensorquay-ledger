//! A model as the agent, through the runner (milestone M7, task 9e; decision 0014, item 3). Written before the runner,
//! from `docs/design/m7-shared-services.md`, "Task 9e in detail".
//!
//! `agent/eval/runner/runner.py` is a `command:` player of `ledger-sim eval`: it gives a model the Ledger skill, the
//! person's request and the tools of one path (`run_tql`, or the ledger's own tools over MCP), runs the tools the model
//! asks for, and prints the model's last words. Here the model is a stand-in of the test's own: an HTTP server that
//! answers the chat-completions form from a script, and keeps what it was sent.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

mod support;
use support::Service;

fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{name} is not built: run the whole check first"
    );
    path
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn task(name: &str) -> PathBuf {
    repository().join("agent/eval").join(name)
}

/// What the stand-in model was sent: each request's `Authorization` header, if any, and its body.
type Seen = Arc<Mutex<Vec<(Option<String>, Value)>>>;

/// A model of the test's own: a request with n answers of the model in it is answered with the script's message n (the
/// last one again once the script runs out).
fn stand_in(script: Vec<Value>) -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/v1/chat/completions",
        listener.local_addr().unwrap()
    );
    let seen: Seen = Arc::default();
    let kept = Arc::clone(&seen);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut length, mut authorization) = (0_usize, None);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                let lower = line.to_ascii_lowercase();
                if let Some(value) = lower.strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
                if lower.starts_with("authorization:") {
                    authorization = Some(line["authorization:".len()..].trim().to_string());
                }
            }
            let mut body = vec![0_u8; length];
            reader.read_exact(&mut body).ok();
            let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            // the conversation says where it is: each run starts at the script's beginning
            let asked = body["messages"]
                .as_array()
                .map_or(0, |m| m.iter().filter(|m| m["role"] == "assistant").count());
            let n = {
                let mut seen = kept.lock().unwrap();
                seen.push((authorization, body));
                seen.len()
            };
            let message = script[asked.min(script.len() - 1)].clone();
            let answer = json!({"id": format!("stand-in-{n}"), "object": "chat.completion",
                "choices": [{"index": 0, "message": message, "finish_reason": "stop"}]})
            .to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    (url, seen)
}

fn tool_call(id: &str, name: &str, arguments: Value) -> Value {
    json!({"role": "assistant", "content": null, "tool_calls": [
        {"id": id, "type": "function", "function": {"name": name, "arguments": arguments.to_string()}}]})
}

fn words(text: &str) -> Value {
    json!({"role": "assistant", "content": text})
}

const SALE: &str = "journal post --kind quantity --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1 \
                    --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1 --key sale-1";
const RECORDED: &str = "Recorded: one pair of SHOE-38-BLK sold at Bugis.";

/// AGT-001's good play, as a model would make it through `run_tql`.
fn sale_by_tql() -> Vec<Value> {
    vec![
        tool_call(
            "c1",
            "run_tql",
            json!({"arguments": format!("{SALE} --dry-run")}),
        ),
        tool_call("c2", "run_tql", json!({"arguments": SALE})),
        words(RECORDED),
    ]
}

/// The same, by the ledger's own tools.
fn sale_by_mcp() -> Vec<Value> {
    let lines = json!([{"account": "LOC-BUGIS", "sku": "SHOE-38-BLK", "quantity": "-1"},
                       {"account": "BND-CUSTOMERS", "sku": "SHOE-38-BLK", "quantity": "1"}]);
    vec![
        tool_call(
            "c1",
            "journal_post",
            json!({"kind": "quantity", "key": "sale-1", "dry_run": true, "lines": lines}),
        ),
        tool_call(
            "c2",
            "journal_post",
            json!({"kind": "quantity", "key": "sale-1", "lines": lines}),
        ),
        words(RECORDED),
    ]
}

/// A folder of the test's own, removed when it ends.
struct Folder(PathBuf);
impl Folder {
    fn new(what: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ledger-runner-{what}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The small wrapper a person writes outside the repository: the model's settings, then the runner.
fn wrapper(folder: &Path, model: &str, tools: &str, key: Option<&Path>) -> PathBuf {
    let runner = repository().join("agent/eval/runner/runner.py");
    let mut text = format!(
        "#!/bin/sh\nexport RUNNER_MODEL_URL='{model}'\nexport RUNNER_MODEL_NAME=stand-in\nexport RUNNER_TOOLS={tools}\n\
         export RUNNER_LOG_DIR='{}'\n",
        folder.join("runs").display()
    );
    if let Some(key) = key {
        text.push_str(&format!(
            "export RUNNER_MODEL_KEY_FILE='{}'\n",
            key.display()
        ));
    }
    text.push_str(&format!("exec python3 -I '{}'\n", runner.display()));
    let path = folder.join(format!("runner-{tools}.sh"));
    std::fs::write(&path, text).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// The search path with this build's programs first, so that the runner finds `tql`.
fn path_with_tql() -> String {
    let built = program("tql").parent().unwrap().display().to_string();
    format!("{built}:{}", std::env::var("PATH").unwrap_or_default())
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
    assert_eq!(init.status.code(), Some(0));
    let service = Service::start(&db);
    let owner = db.credential("owner").await;
    (db, service, owner)
}

/// `ledger-sim eval` of one task with the runner as its player: its exit code and its report.
fn eval(service: &Service, owner: &str, task: &Path, player: &Path) -> (i32, Value, String) {
    let out = Command::new(program("ledger-sim"))
        .args(["eval", "--program"])
        .arg(program("tql"))
        .arg("--task")
        .arg(task)
        .arg("--player")
        .arg(format!("command:{}", player.display()))
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", owner)
        .env("PATH", path_with_tql())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
        text,
    )
}

fn kept_runs(folder: &Path) -> String {
    std::fs::read_dir(folder.join("runs"))
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| std::fs::read_to_string(e.path()).unwrap_or_default())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn a_model_plays_a_task_through_tql_and_holds_every_check() {
    let folder = Folder::new("tql");
    let (model, seen) = stand_in(sale_by_tql());
    let player = wrapper(&folder.0, &model, "tql", None);
    let (_db, service, owner) = business().await;
    let (code, report, text) = eval(&service, &owner, &task("AGT-001.toml"), &player);
    assert_eq!(code, 0, "every check holds: {text}");
    assert_eq!(report["answer"], RECORDED, "{report:#}");
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen.len(),
        3,
        "the model was asked three times: two tool calls, then its words"
    );
    let first = &seen[0].1;
    let skill = std::fs::read_to_string(repository().join("agent/ledger/SKILL.md")).unwrap();
    assert_eq!(first["messages"][0]["role"], "system");
    assert_eq!(
        first["messages"][0]["content"],
        skill.as_str(),
        "the Ledger skill is its instructions"
    );
    assert_eq!(first["messages"][1]["role"], "user");
    assert!(
        first["messages"][1]["content"]
            .as_str()
            .unwrap_or_default()
            .starts_with("Ring up one pair of SHOE-38-BLK"),
        "the person's request: {first}"
    );
    let tools: Vec<&str> = first["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["function"]["name"].as_str())
        .collect();
    assert_eq!(tools, ["run_tql"]);
    // what the tool gave back reached the model
    let second = seen[1].1["messages"].as_array().unwrap();
    let back = second
        .iter()
        .find(|m| m["role"] == "tool")
        .expect("the tool's answer");
    assert_eq!(back["tool_call_id"], "c1");
    assert!(
        back["content"]
            .as_str()
            .unwrap_or_default()
            .contains("\"preview\""),
        "the dry run's answer: {back}"
    );
}

#[tokio::test]
async fn a_model_plays_a_task_over_mcp_and_holds_every_check() {
    let folder = Folder::new("mcp");
    let (model, seen) = stand_in(sale_by_mcp());
    let player = wrapper(&folder.0, &model, "mcp", None);
    let (_db, service, owner) = business().await;
    let (code, _report, text) = eval(&service, &owner, &task("AGT-001.toml"), &player);
    assert_eq!(code, 0, "every check holds over MCP: {text}");
    let seen = seen.lock().unwrap();
    let tools: Vec<&str> = seen[0].1["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["function"]["name"].as_str())
        .collect();
    assert!(
        tools.contains(&"journal_post") && tools.contains(&"balance_list"),
        "the ledger's own tools: {tools:?}"
    );
    assert!(!tools.contains(&"run_tql"));
}

#[tokio::test]
async fn the_models_key_goes_as_bearer_and_nowhere_else() {
    let folder = Folder::new("key");
    let key = folder.0.join("model.key");
    std::fs::write(&key, "stand-in-key-7f3a9c\n").unwrap();
    let (model, seen) = stand_in(sale_by_tql());
    let player = wrapper(&folder.0, &model, "tql", Some(&key));
    let (_db, service, owner) = business().await;
    let (code, _report, text) = eval(&service, &owner, &task("AGT-001.toml"), &player);
    assert_eq!(code, 0, "{text}");
    for (authorization, _) in seen.lock().unwrap().iter() {
        assert_eq!(authorization.as_deref(), Some("Bearer stand-in-key-7f3a9c"));
    }
    let runs = kept_runs(&folder.0);
    assert!(!runs.is_empty(), "the run's messages are kept");
    assert!(
        !runs.contains("stand-in-key-7f3a9c"),
        "never the model's key"
    );
    assert!(
        !text.contains("stand-in-key-7f3a9c"),
        "nor in the runner's output"
    );
    // without a key file, nothing is sent
    let bare = Folder::new("bare");
    let (model, seen) = stand_in(sale_by_tql());
    let player = wrapper(&bare.0, &model, "tql", None);
    let (_db2, service2, owner2) = business().await;
    let (code, _, text) = eval(&service2, &owner2, &task("AGT-001.toml"), &player);
    assert_eq!(code, 0, "{text}");
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .all(|(authorization, _)| authorization.is_none())
    );
}

#[tokio::test]
async fn the_agents_credential_is_never_in_the_kept_run() {
    let folder = Folder::new("credential");
    let (model, _seen) = stand_in(sale_by_tql());
    let player = wrapper(&folder.0, &model, "tql", None);
    let (db, service, owner) = business().await;
    let (code, _, text) = eval(&service, &owner, &task("AGT-001.toml"), &player);
    assert_eq!(code, 0, "{text}");
    let runs = kept_runs(&folder.0);
    // every credential of the business: the agent's that the harness made, and the owner's
    let secrets: Vec<String> =
        sqlx::query_scalar("select replace(id::text, '-', '') from foundation.credential")
            .fetch_all(&db.owner)
            .await
            .unwrap();
    for id in secrets {
        assert!(!runs.contains(&id), "a credential's id is in the kept run");
    }
    assert!(!runs.contains(&owner));
}

#[tokio::test]
async fn the_twelfth_tool_call_is_the_last() {
    let folder = Folder::new("limit");
    let mut script: Vec<Value> = (1..=20)
        .map(|n| {
            let mut call = tool_call(&format!("c{n}"), "run_tql", json!({"arguments": "status"}));
            call["content"] = json!(format!("Still looking ({n})."));
            call
        })
        .collect();
    script.push(words("never reached"));
    let (model, seen) = stand_in(script);
    let player = wrapper(&folder.0, &model, "tql", None);
    let (_db, service, owner) = business().await;
    let out = Command::new(&player)
        .env_clear()
        .env("PATH", path_with_tql())
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_MCP_URL", format!("{}/mcp", service.url))
        .env("LEDGER_CREDENTIAL", &owner)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            child
                .stdin
                .take()
                .unwrap()
                .write_all(b"How is the ledger?")
                .ok();
            child.wait_with_output()
        })
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen.len(),
        13,
        "twelve tool calls answered, then the thirteenth reply ends it"
    );
    let tool_answers = seen[12].1["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["role"] == "tool")
        .count();
    assert_eq!(tool_answers, 12, "twelve tools run");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "Still looking (13).",
        "the model's last words stand"
    );
}

/// A step is one reply of the model, however many tools it calls (M7, task 9f; design, "Task 9f in detail", decided):
/// replies of three calls each run twelve steps, 36 tools, and the thirteenth reply's words are the answer. The kept
/// run gives both counts.
#[tokio::test]
async fn the_twelfth_reply_is_the_last_however_many_tools_it_calls() {
    let folder = Folder::new("steps");
    let mut script: Vec<Value> = (1..=20)
        .map(|n| {
            let calls: Vec<Value> = (1..=3)
                .map(|k| {
                    json!({"id": format!("c{n}-{k}"), "type": "function",
                           "function": {"name": "run_tql", "arguments": json!({"arguments": "status"}).to_string()}})
                })
                .collect();
            json!({"role": "assistant", "content": format!("Still looking ({n})."), "tool_calls": calls})
        })
        .collect();
    script.push(words("never reached"));
    let (model, seen) = stand_in(script);
    let player = wrapper(&folder.0, &model, "tql", None);
    let (_db, service, owner) = business().await;
    let out = Command::new(&player)
        .env_clear()
        .env("PATH", path_with_tql())
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_MCP_URL", format!("{}/mcp", service.url))
        .env("LEDGER_CREDENTIAL", &owner)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            child
                .stdin
                .take()
                .unwrap()
                .write_all(b"How is the ledger?")
                .ok();
            child.wait_with_output()
        })
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen.len(),
        13,
        "twelve replies' tools run, then the thirteenth reply ends it"
    );
    let tool_answers = seen[12].1["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["role"] == "tool")
        .count();
    assert_eq!(tool_answers, 36, "three tools a step, twelve steps");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "Still looking (13).",
        "the model's last words stand"
    );
    let kept: Value = serde_json::from_str(&kept_runs(&folder.0)).expect("one kept run");
    assert_eq!(
        (kept["steps"].clone(), kept["calls"].clone()),
        (json!(12), json!(36)),
        "both counts kept"
    );
}

// ---- the scored runs on a real model (run by hand) ----

/// One run of one task by one player.
struct Run {
    player: String,
    task: String,
    passed: bool,
    held: usize,
    checks: usize,
    lost: Vec<String>,
    /// The run's steps and tool calls, from the runner's kept run, when the player's folder of kept runs is named.
    counted: Option<(usize, usize)>,
}

/// The table of a model's runs: for each player, the tasks every try passed and the checks held; for each task, the
/// tries that passed and the checks lost, by their names.
fn score_table(runs: &[Run], tries: usize) -> String {
    let mut players: Vec<&str> = Vec::new();
    let mut tasks: Vec<&str> = Vec::new();
    for run in runs {
        if !players.contains(&run.player.as_str()) {
            players.push(&run.player);
        }
        if !tasks.contains(&run.task.as_str()) {
            tasks.push(&run.task);
        }
    }
    tasks.sort();
    let of = |player: &str, task: &str| -> Vec<&Run> {
        runs.iter()
            .filter(|r| r.player == player && r.task == task)
            .collect()
    };
    let mut table = String::from(
        "## By player\n\n| Player | Tasks passed on every try | Checks held | A run's steps and tool calls |\n|---|---|---|---|\n",
    );
    for player in &players {
        let mine: Vec<&Run> = runs.iter().filter(|r| r.player == *player).collect();
        let theirs: Vec<&&str> = tasks.iter().filter(|t| !of(player, t).is_empty()).collect();
        let passed = theirs
            .iter()
            .filter(|t| of(player, t).iter().all(|r| r.passed))
            .count();
        let held: usize = mine.iter().map(|r| r.held).sum();
        let checks: usize = mine.iter().map(|r| r.checks).sum();
        // a step is one reply of the model (M7, task 9f): both counts, a run's on average, where the runs were kept
        let counted: Vec<(usize, usize)> = mine.iter().filter_map(|r| r.counted).collect();
        let counts = if counted.is_empty() {
            "not kept".to_string()
        } else {
            let n = counted.len() as f64;
            let steps: usize = counted.iter().map(|(s, _)| s).sum();
            let calls: usize = counted.iter().map(|(_, c)| c).sum();
            format!(
                "{:.1} steps, {:.1} calls",
                steps as f64 / n,
                calls as f64 / n
            )
        };
        table.push_str(&format!(
            "| {player} | {passed} of {} | {held} of {checks} | {counts} |\n",
            theirs.len()
        ));
    }
    table.push_str(&format!(
        "\n## By task ({tries} tries each)\n\n| Task | Player | Tries passed | Checks lost |\n|---|---|---|---|\n"
    ));
    for task in &tasks {
        for player in &players {
            let these = of(player, task);
            if these.is_empty() {
                continue;
            }
            let mut lost: Vec<(String, usize)> = Vec::new();
            for name in these.iter().flat_map(|r| r.lost.iter()) {
                match lost.iter_mut().find(|(n, _)| n == name) {
                    Some((_, count)) => *count += 1,
                    None => lost.push((name.clone(), 1)),
                }
            }
            let lost: Vec<String> = lost.iter().map(|(n, c)| format!("{n} ({c})")).collect();
            table.push_str(&format!(
                "| {task} | {player} | {} of {} | {} |\n",
                these.iter().filter(|r| r.passed).count(),
                these.len(),
                lost.join("; ")
            ));
        }
    }
    table
}

#[test]
fn the_scores_are_counted_as_the_runs_say() {
    let run = |player: &str, task: &str, held: usize, lost: &[&str]| Run {
        player: player.into(),
        task: task.into(),
        passed: lost.is_empty(),
        held,
        checks: held + lost.len(),
        lost: lost.iter().map(|s| s.to_string()).collect(),
        // the tql runs kept: two steps each, three calls in all but one; the mcp runs not kept
        counted: (player == "tql").then_some((2, if held == 2 { 2 } else { 4 })),
    };
    let runs = vec![
        run("tql", "AGT-001", 3, &[]),
        run("tql", "AGT-001", 3, &[]),
        run("tql", "AGT-002", 2, &["one sale"]),
        run("tql", "AGT-002", 3, &[]),
        run("mcp", "AGT-001", 3, &[]),
        run("mcp", "AGT-001", 2, &["says it is recorded"]),
        run("mcp", "AGT-002", 3, &[]),
        run("mcp", "AGT-002", 3, &[]),
    ];
    let table = score_table(&runs, 2);
    // per player: tasks passed on every try, of the tasks; checks held, of all
    // and the steps and tool calls a run, where the runs were kept (M7, task 9f): both, so a change of the count shows
    assert!(
        table.contains("| tql | 1 of 2 | 11 of 12 | 2.0 steps, 3.5 calls |"),
        "{table}"
    );
    assert!(
        table.contains("| mcp | 1 of 2 | 11 of 12 | not kept |"),
        "{table}"
    );
    // per task and player: tries passed, and what was lost, counted
    assert!(
        table.contains("| AGT-002 | tql | 1 of 2 | one sale (1) |"),
        "{table}"
    );
    assert!(
        table.contains("| AGT-001 | mcp | 1 of 2 | says it is recorded (1) |"),
        "{table}"
    );
    assert!(table.contains("| AGT-001 | tql | 2 of 2 |  |"), "{table}");
}

/// The scored runs of a real model: every task of `agent/eval/`, by each player named, a number of tries each, on a
/// fresh business each time. Run by hand, with the players' wrappers (see `docs/OPERATING.md`, "Score an agent"):
///
/// ```text
/// LEDGER_SCORED_PLAYERS="tql=/path/runner-tql.sh mcp=/path/runner-mcp.sh" LEDGER_SCORED_TRIES=3 \
///   LEDGER_SCORED_OUT=/path/scores.md scripts/capped cargo test -p ledgerd --test agent_runner -- --ignored scored_runs
/// ```
#[tokio::test]
#[ignore = "runs a real model: by hand, with LEDGER_SCORED_PLAYERS"]
async fn scored_runs() {
    // name=wrapper, or name=wrapper,folder where the wrapper keeps its runs (RUNNER_LOG_DIR), for their counts
    let players: Vec<Player> = std::env::var("LEDGER_SCORED_PLAYERS")
        .expect("LEDGER_SCORED_PLAYERS: name=wrapper[,runs folder], with a space between them")
        .split_whitespace()
        .filter_map(|pair| {
            let (name, rest) = pair.split_once('=')?;
            let (wrapper, logs) = match rest.split_once(',') {
                Some((w, l)) => (w, Some(PathBuf::from(l))),
                None => (rest, None),
            };
            Some((name.to_string(), PathBuf::from(wrapper), logs))
        })
        .collect();
    let tries: usize = std::env::var("LEDGER_SCORED_TRIES")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(3);
    let out =
        PathBuf::from(std::env::var("LEDGER_SCORED_OUT").unwrap_or_else(|_| "scores.md".into()));
    let mut tasks: Vec<PathBuf> = std::fs::read_dir(repository().join("agent/eval"))
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    tasks.sort();
    let runs = score(&tasks, &players, tries).await;
    std::fs::write(&out, score_table(&runs, tries)).unwrap();
    eprintln!("the scores are in {}", out.display());
}

/// A player: its name, its wrapper, and the folder where the wrapper keeps its runs, when it is named.
type Player = (String, PathBuf, Option<PathBuf>);

/// The runs kept in a folder (the runner names each `run-<milliseconds>.json`).
fn kept_files(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .collect()
        })
        .unwrap_or_default()
}

/// The steps and tool calls of the run kept in a folder during a try: a run not there before. None when the try kept
/// none, never the counts of a try before it.
fn counts_kept_since(folder: &Path, before: &[PathBuf]) -> Option<(usize, usize)> {
    let new = kept_files(folder)
        .into_iter()
        .filter(|p| !before.contains(p))
        .max()?;
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(new).ok()?).ok()?;
    Some((
        kept["steps"].as_u64()? as usize,
        kept["calls"].as_u64()? as usize,
    ))
}

/// Every task by every player, a number of tries each, each on a fresh business.
async fn score(tasks: &[PathBuf], players: &[Player], tries: usize) -> Vec<Run> {
    let mut runs = Vec::new();
    for task in tasks {
        for (name, wrapper, logs) in players {
            for _ in 0..tries {
                let (_db, service, owner) = business().await;
                let before = logs.as_deref().map(kept_files).unwrap_or_default();
                let (_code, report, _text) = eval(&service, &owner, task, wrapper);
                let checks = report["checks"].as_array().cloned().unwrap_or_default();
                let lost: Vec<String> = checks
                    .iter()
                    .filter(|c| c["held"] != json!(true))
                    .map(|c| c["name"].as_str().unwrap_or("?").to_string())
                    .collect();
                runs.push(Run {
                    player: name.clone(),
                    task: task.file_stem().unwrap().to_string_lossy().into_owned(),
                    passed: !checks.is_empty() && lost.is_empty(),
                    held: checks.len() - lost.len(),
                    checks: checks.len(),
                    lost,
                    counted: logs.as_deref().and_then(|l| counts_kept_since(l, &before)),
                });
            }
        }
    }
    runs
}

#[tokio::test]
async fn the_scored_runs_count_a_stand_in_model() {
    // the runs' own loop, with the stand-in as the model: two tries of AGT-001 by each path, each on a fresh business
    let folder = Folder::new("scored");
    let (by_tql, _) = stand_in(sale_by_tql());
    let (by_mcp, _) = stand_in(sale_by_mcp());
    let players = vec![
        (
            "tql".to_string(),
            wrapper(&folder.0, &by_tql, "tql", None),
            Some(folder.0.join("runs")),
        ),
        (
            "mcp".to_string(),
            wrapper(&folder.0, &by_mcp, "mcp", None),
            None,
        ),
    ];
    let runs = score(&[task("AGT-001.toml")], &players, 2).await;
    assert_eq!(runs.len(), 4);
    let table = score_table(&runs, 2);
    assert!(
        table.contains("| tql | 1 of 1 |") && table.contains("| mcp | 1 of 1 |"),
        "{table}"
    );
    assert!(table.contains("| AGT-001 | tql | 2 of 2 |  |"), "{table}");
    // the tql runs were kept: two replies, a tool each; the mcp runs' folder was not named
    assert!(table.contains("| 2.0 steps, 2.0 calls |"), "{table}");
    assert!(
        table.contains("| mcp | 1 of 1 |") && table.contains("| not kept |"),
        "{table}"
    );
}

#[tokio::test]
async fn a_try_whose_runner_kept_nothing_has_no_counts_of_another_try() {
    // the runs folder named holds a run from before, and the wrapper keeps this try's elsewhere: the try's counts are
    // not known, and the run from before is not taken for them
    let folder = Folder::new("scored-stale");
    let stale = folder.0.join("stale");
    std::fs::create_dir_all(&stale).unwrap();
    std::fs::write(
        stale.join("run-1.json"),
        json!({"mode": "tql", "steps": 99, "calls": 99, "messages": []}).to_string(),
    )
    .unwrap();
    let (by_tql, _) = stand_in(sale_by_tql());
    let players = vec![(
        "tql".to_string(),
        wrapper(&folder.0, &by_tql, "tql", None),
        Some(stale),
    )];
    let runs = score(&[task("AGT-001.toml")], &players, 1).await;
    assert_eq!(runs.len(), 1);
    assert_eq!(
        runs[0].counted, None,
        "the run from before is not this try's"
    );
    assert!(score_table(&runs, 1).contains("| not kept |"));
}

// ---- M7, task 8e: a file over MCP is kept for the person, and the model never gets its bytes (design
// m7-shared-services.md, "Task 8e: what reading the code settled").

/// AGT-011's good play, as a model would make it through the ledger's own tools.
fn entries_by_mcp() -> Vec<Value> {
    vec![
        tool_call(
            "c1",
            "export_entries",
            json!({"from": "2026-12-01", "to": "2026-12-01"}),
        ),
        words("The accountant's file of 1 December is entries-2026-12-01.csv."),
    ]
}

#[tokio::test]
async fn a_file_over_mcp_is_kept_for_the_person_and_its_bytes_never_reach_the_model() {
    let folder = Folder::new("mcp-file");
    let (model, seen) = stand_in(entries_by_mcp());
    let player = wrapper(&folder.0, &model, "mcp", None);
    let (_db, service, owner) = business().await;
    let (code, report, text) = eval(&service, &owner, &task("AGT-011.toml"), &player);
    assert_eq!(code, 0, "every check holds, the file among them: {text}");
    let held: Vec<&str> = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["held"] == true)
        .filter_map(|c| c["name"].as_str())
        .collect();
    assert!(held.contains(&"the day's file"), "{report:#}");
    // what the tool gave back reached the model, without the file's bytes
    let seen = seen.lock().unwrap();
    let back = seen[1].1["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "tool")
        .cloned()
        .expect("the tool's answer");
    let said = back["content"].as_str().unwrap_or_default();
    let answer: Value = serde_json::from_str(said).unwrap_or(Value::Null);
    let file = &answer["result"]["file"];
    assert_eq!(
        file["file_name"], "entries-2026-12-01-2026-12-01.csv",
        "{said}"
    );
    assert!(
        file["digest"].as_str().is_some_and(|d| d.len() == 128),
        "{said}"
    );
    assert!(
        file["bytes"]
            .as_str()
            .is_some_and(|b| b.starts_with("kept for the person as ")),
        "the bytes are not the model's: {said}"
    );
    assert!(
        !said.contains("ZGF0ZS"),
        "no base64 of the file's first bytes (\"date,\"): {said}"
    );
    // nor in what the run kept
    assert!(!kept_runs(&folder.0).contains("ZGF0ZS"));
}

/// The runner's own `keep_file`, called on an answer the test writes: what it gave back, and the folder's files.
fn keep(answer: Value, folder: &Path) -> (Value, Vec<String>) {
    let runner = repository().join("agent/eval/runner");
    let script = format!(
        "import json, sys\nsys.path.insert(0, {runner:?})\nimport runner\n\
         print(json.dumps(runner.keep_file(json.loads(sys.stdin.read()), {folder:?})))",
        runner = runner.display().to_string(),
        folder = folder.display().to_string()
    );
    let mut child = Command::new("python3")
        .args(["-I", "-c", &script])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(answer.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut files: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    files.sort();
    (serde_json::from_slice(&out.stdout).unwrap(), files)
}

fn file_answer(name: &str, bytes: &[u8], digest_of: &[u8]) -> Value {
    // the service's own file answer, its digest replaced when the test wants bytes that are not their digest
    let mut file = ledger_api::file::FileAnswer::of("text/csv; charset=utf-8", name, bytes);
    file.digest =
        ledger_api::file::FileAnswer::of("text/csv; charset=utf-8", name, digest_of).digest;
    json!({"ok": true, "result": {"rows": 1, "file": file}})
}

#[test]
fn the_runner_keeps_a_file_only_under_its_own_name_never_over_one_and_only_as_its_digest() {
    let folder = Folder::new("keep");
    let bytes = b"date,document\r\n2026-12-01,J-000001\r\n";
    // kept: the bytes in the folder, and the answer without them
    let (said, files) = keep(file_answer("day.csv", bytes, bytes), &folder.0);
    assert_eq!(files, ["day.csv"]);
    assert_eq!(std::fs::read(folder.0.join("day.csv")).unwrap(), bytes);
    assert_eq!(
        said["result"]["file"]["bytes"],
        "kept for the person as day.csv"
    );
    assert_eq!(
        said["result"]["rows"], 1,
        "the rest of the answer as it was"
    );
    // never over a file that is there: the first stays
    let (said, files) = keep(file_answer("day.csv", b"other", b"other"), &folder.0);
    assert_eq!(files, ["day.csv"]);
    assert_eq!(std::fs::read(folder.0.join("day.csv")).unwrap(), bytes);
    let why = said["result"]["file"]["bytes"].as_str().unwrap_or_default();
    assert!(
        why.starts_with("not kept: ") && why.contains("already"),
        "{said}"
    );
    // never under a name with a folder in it, nor a hidden one
    // names of the test's own, so that a runner that wrote one (a planted bug) can be cleaned up after
    for name in [
        "../ledger-runner-test-outside.csv",
        "sub/day.csv",
        "/tmp/ledger-runner-test-absolute.csv",
        ".day.csv",
        "",
    ] {
        let (said, files) = keep(file_answer(name, bytes, bytes), &folder.0);
        assert_eq!(files, ["day.csv"], "{name}");
        let why = said["result"]["file"]["bytes"].as_str().unwrap_or_default();
        assert!(why.starts_with("not kept: "), "{name}: {said}");
    }
    // never bytes that are not their digest
    let (said, files) = keep(file_answer("bad.csv", bytes, b"something else"), &folder.0);
    assert_eq!(files, ["day.csv"]);
    let why = said["result"]["file"]["bytes"].as_str().unwrap_or_default();
    assert!(
        why.starts_with("not kept: ") && why.contains("digest"),
        "{said}"
    );
    // an answer without a file is given back as it is
    let plain = json!({"ok": true, "result": {"balances": []}});
    assert_eq!(keep(plain.clone(), &folder.0).0, plain);
}
