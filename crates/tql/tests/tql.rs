//! Tests of `tql` (milestone M1, task 7: cases CLI-001, 002, 004, 015 and 022, and GAT-004 through the command line).
//! Written before the code.
//!
//! `tql` may depend on `ledger-api` alone (DEPENDENCIES.md), and so may its tests: they cannot start the real service.
//! They run the real `tql` against a small service of their own that serves a registry, records every request it is
//! sent and answers what the test tells it. That shows what `tql` sends and what it does with each answer. The real
//! service behind it is driven in task 8.
//!
//! `tql`, as these tests use it:
//!   tql <words> [--input value]... [--<record> field=value,...]... [--json '<inputs>'] [--key K] [--dry-run]
//!       [--reason TEXT]
//!   The words name a command or a read of the registry (`journal post` is `journal.post`). `LEDGER_URL` is the
//!   service (default http://127.0.0.1:7460). It prints the one envelope on standard output and leaves with the
//!   envelope's exit code. It never reads standard input.

use ledger_api::{
    CommandInfo, ErrorBody, ErrorCode, InputKind, InputSpec, Registry, Reply, ReplyKind,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A request as the fake service saw it.
#[derive(Debug, Clone)]
struct Seen {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: String,
}

type Answer = Arc<dyn Fn(&Seen) -> (u16, String) + Send + Sync>;

/// A service of the tests' own: it serves the registry below, records the rest and answers with `answer`.
struct Fake {
    address: SocketAddr,
    seen: Arc<Mutex<Vec<Seen>>>,
    /// How many times the registry was asked for (M4, task 9: once for a whole file).
    asked: Arc<AtomicUsize>,
}

impl Fake {
    fn start(answer: impl Fn(&Seen) -> (u16, String) + Send + Sync + 'static) -> Self {
        Self::serving(Arc::new(Mutex::new(registry())), answer)
    }

    /// The same, serving a registry the test may change between runs (M4, task 8: CLI-017).
    fn serving(
        served: Arc<Mutex<Registry>>,
        answer: impl Fn(&Seen) -> (u16, String) + Send + Sync + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&seen);
        let asked = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&asked);
        let answer: Answer = Arc::new(answer);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                let mut parts = line.split_whitespace();
                let (method, target) = (
                    parts.next().unwrap_or("").to_string(),
                    parts.next().unwrap_or("").to_string(),
                );
                let mut headers = HashMap::new();
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    let header = header.trim_end();
                    if header.is_empty() {
                        break;
                    }
                    if let Some((name, value)) = header.split_once(':') {
                        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
                    }
                }
                let length: usize = headers
                    .get("content-length")
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(0);
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let request = Seen {
                    method,
                    target,
                    headers,
                    body: String::from_utf8_lossy(&body).into_owned(),
                };
                let (status, text) = if request.method == "GET" && request.target == "/v1/commands"
                {
                    counted.fetch_add(1, Ordering::SeqCst);
                    (
                        200,
                        Reply::result(
                            "registry-1",
                            serde_json::to_value(&*served.lock().unwrap()).unwrap(),
                        )
                        .to_json(),
                    )
                } else {
                    record.lock().unwrap().push(request.clone());
                    answer(&request)
                };
                // no answer at all: the line is cut after the request came in
                if status == 0 {
                    continue;
                }
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    text.len()
                );
                stream.write_all(reply.as_bytes()).ok();
            }
        });
        Self {
            address,
            seen,
            asked,
        }
    }

    fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    fn requests(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

/// The registry of M1, as the service serves it (the parts these tests need).
fn registry() -> Registry {
    let code = |name: &str, required: bool| InputSpec::new(name, InputKind::Code, required, name);
    Registry {
        version: "test.1".into(),
        commands: vec![
            CommandInfo {
                name: "account.add".into(),
                summary: "Add an account".into(),
                inputs: vec![
                    code("code", true),
                    InputSpec::new("name", InputKind::Text, true, "name"),
                    InputSpec::new("kind", InputKind::Choice, true, "kind")
                        .choices(&["money", "quantity", "boundary"]),
                    code("currency", false),
                    InputSpec::new("allow_negative", InputKind::Flag, false, "allow"),
                ],
            },
            CommandInfo {
                name: "journal.post".into(),
                summary: "Post an entry".into(),
                inputs: vec![
                    InputSpec::new("kind", InputKind::Choice, true, "kind")
                        .choices(&["quantity", "money"]),
                    InputSpec::new("effective_at", InputKind::Time, false, "when"),
                    InputSpec::new("lines", InputKind::Records, true, "lines").fields(vec![
                        code("account", true),
                        code("sku", false),
                        InputSpec::new("quantity", InputKind::Decimal, false, "quantity"),
                        InputSpec::new("amount_minor", InputKind::Integer, false, "amount"),
                        code("currency", false),
                    ]),
                ],
            },
        ],
        reads: vec![
            CommandInfo {
                name: "balance.list".into(),
                summary: "Balances".into(),
                inputs: vec![code("account", false)],
            },
            CommandInfo {
                name: "state.hash".into(),
                summary: "Hash".into(),
                inputs: vec![],
            },
            CommandInfo {
                name: "status.get".into(),
                summary: "Status".into(),
                inputs: vec![],
            },
        ],
    }
}

/// Answer every command with a result that carries the key it was sent with.
fn done(seen: &Seen) -> (u16, String) {
    let mut reply = Reply::result("c-1", json!({"entry_id": "e-1"}));
    if let Some(key) = seen.headers.get("idempotency-key") {
        reply = reply.with_key(key);
    }
    (200, reply.to_json())
}

/// Run `tql` with its standard input open and never written to: it must not wait for it.
fn tql(url: &str, arguments: &[&str]) -> (Output, Duration) {
    tql_with(
        url,
        arguments,
        &[(
            "LEDGER_CREDENTIAL",
            "tqk1_0123456789abcdef0123456789abcdef_test",
        )],
    )
}

/// The same, with settings of the test's own.
fn tql_with(url: &str, arguments: &[&str], settings: &[(&str, &str)]) -> (Output, Duration) {
    let started = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", url)
        .envs(settings.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take();
    let deadline = Instant::now() + Duration::from_secs(10);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            child.kill().ok();
            panic!("tql is still running after 10 s: it waits for something");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(stdin);
    (child.wait_with_output().unwrap(), started.elapsed())
}

/// Standard output is exactly one envelope.
fn envelope(output: &Output) -> Reply {
    let text = String::from_utf8_lossy(&output.stdout);
    let one: Value = serde_json::from_str(text.trim())
        .unwrap_or_else(|_| panic!("standard output is not one JSON document: {text:?}"));
    Reply::from_json(&one.to_string()).unwrap_or_else(|problem| panic!("{problem}: {text}"))
}

#[test]
fn cli_001_a_command_is_built_from_the_registry_and_its_reply_is_one_envelope() {
    let fake = Fake::start(done);
    let (out, _) = tql(
        &fake.url(),
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--effective-at",
            "2026-12-01T10:15:00+08:00",
            "--line",
            "account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-2",
            "--line",
            "account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=2",
            "--key",
            "shop-tiny-7-00001",
            "--reason",
            "walk-in sale",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(envelope(&out).is_ok());
    let sent = fake.requests();
    assert_eq!(sent.len(), 1, "one command, one request");
    assert_eq!(
        (sent[0].method.as_str(), sent[0].target.as_str()),
        ("POST", "/v1/commands/journal.post")
    );
    assert_eq!(
        sent[0].headers.get("idempotency-key").map(String::as_str),
        Some("shop-tiny-7-00001")
    );
    let body: Value = serde_json::from_str(&sent[0].body).unwrap();
    assert_eq!(
        body["inputs"],
        json!({"kind": "quantity", "effective_at": "2026-12-01T10:15:00+08:00", "lines": [
            {"account": "LOC-BUGIS", "sku": "SHOE-38-BLK", "quantity": "-2"},
            {"account": "BND-CUSTOMERS", "sku": "SHOE-38-BLK", "quantity": "2"}
        ]})
    );
    assert_eq!(body["reason"], "walk-in sale");
}

#[test]
fn a_reason_input_and_a_change_reason_are_sent_separately() {
    let mut served = registry();
    served.commands.push(CommandInfo {
        name: "contact.plan".into(),
        summary: "Plan a contact".into(),
        inputs: vec![InputSpec::new(
            "reason",
            InputKind::Code,
            true,
            "Contact reason",
        )],
    });
    let fake = Fake::serving(Arc::new(Mutex::new(served)), done);
    let (out, _) = tql(
        &fake.url(),
        &[
            "contact",
            "plan",
            "--reason",
            "order_ready",
            "--change-reason",
            "requested follow-up",
        ],
    );
    assert!(
        envelope(&out).is_ok(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let requests = fake.requests();
    assert_eq!(requests.len(), 1);
    let body: Value = serde_json::from_str(&requests[0].body).unwrap();
    assert_eq!(body["inputs"], json!({"reason":"order_ready"}));
    assert_eq!(body["reason"], "requested follow-up");
}

#[test]
fn each_input_is_sent_as_its_kind() {
    let fake = Fake::start(done);
    let (out, _) = tql(
        &fake.url(),
        &[
            "journal",
            "post",
            "--kind",
            "money",
            "--line",
            "account=CASH,amount_minor=-1500,currency=SGD",
            "--line",
            "account=SALES,amount_minor=1500,currency=SGD",
            "--key",
            "m1",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let body: Value = serde_json::from_str(&fake.requests()[0].body).unwrap();
    assert_eq!(
        body["inputs"]["lines"][0]["amount_minor"],
        json!(-1500),
        "a whole number is a number"
    );
    assert_eq!(body["inputs"]["lines"][0]["currency"], "SGD");

    let (out, _) = tql(
        &fake.url(),
        &[
            "account",
            "add",
            "--code",
            "X",
            "--name",
            "Stock room",
            "--kind",
            "quantity",
            "--allow-negative",
            "--key",
            "a1",
        ],
    );
    assert_eq!(out.status.code(), Some(0));
    let body: Value = serde_json::from_str(&fake.requests()[1].body).unwrap();
    assert_eq!(
        body["inputs"],
        json!({"code": "X", "name": "Stock room", "kind": "quantity", "allow_negative": true})
    );
}

#[test]
fn json_gives_all_the_inputs_at_once() {
    let fake = Fake::start(done);
    let inputs = json!({"kind": "quantity", "lines": [{"account": "A", "sku": "S", "quantity": "1"},
                                                      {"account": "B", "sku": "S", "quantity": "-1"}]});
    let (out, _) = tql(
        &fake.url(),
        &[
            "journal",
            "post",
            "--json",
            &inputs.to_string(),
            "--key",
            "j1",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let body: Value = serde_json::from_str(&fake.requests()[0].body).unwrap();
    assert_eq!(body["inputs"], inputs);
}

#[test]
fn cli_002_a_refusal_leaves_with_exit_2_and_names_the_rule() {
    let fake = Fake::start(|_| {
        let error = ErrorBody::new(ErrorCode::Refused, "only 5 on hand")
            .with_rule("account.no-negative", "kernel")
            .with_fact("available", "5.0000");
        (422, Reply::error("c-2", error).to_json())
    });
    let (out, _) = tql(
        &fake.url(),
        &[
            "account", "add", "--code", "X", "--name", "X", "--kind", "quantity", "--key", "r1",
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    let reply = envelope(&out);
    assert_eq!(
        reply.error_body().unwrap().rule.as_ref().unwrap().id,
        "account.no-negative"
    );
    assert_eq!(reply.error_body().unwrap().facts["available"], "5.0000");
}

#[test]
fn the_exit_code_follows_the_envelope_for_every_error() {
    for code in ErrorCode::ALL {
        let fake = Fake::start(move |_| {
            (
                500,
                Reply::error("c", ErrorBody::new(code, "as told")).to_json(),
            )
        });
        let (out, _) = tql(
            &fake.url(),
            &[
                "account", "add", "--code", "X", "--name", "X", "--kind", "quantity", "--key", "e",
            ],
        );
        assert_eq!(
            out.status.code(),
            Some(i32::from(code.exit_code())),
            "{code:?}"
        );
        assert_eq!(envelope(&out).error_body().unwrap().code, code);
    }
}

#[test]
fn cli_004_a_missing_input_is_named_and_nothing_waits() {
    let fake = Fake::start(done);
    let (out, took) = tql(
        &fake.url(),
        &["journal", "post", "--kind", "quantity", "--key", "m"],
    );
    assert_eq!(out.status.code(), Some(4));
    let reply = envelope(&out);
    assert_eq!(reply.error_body().unwrap().code, ErrorCode::Invalid);
    assert!(
        reply.error_body().unwrap().message.contains("--line"),
        "names the flag: {reply:?}"
    );
    assert!(took < Duration::from_secs(5), "it did not wait: {took:?}");
    assert!(fake.requests().is_empty(), "nothing was sent");
}

#[test]
fn input_that_is_not_right_is_named_before_anything_is_sent() {
    let fake = Fake::start(done);
    let cases: &[(&[&str], &str)] = &[
        (
            &[
                "journal",
                "post",
                "--kind",
                "quantity",
                "--colour",
                "red",
                "--line",
                "account=A",
            ],
            "--colour",
        ),
        (
            &["journal", "post", "--line", "account=A", "--kind"],
            "--kind",
        ),
        (
            &["journal", "post", "--kind", "quantity", "--line", "account"],
            "--line",
        ),
        (
            &[
                "journal",
                "post",
                "--kind",
                "quantity",
                "--line",
                "account=A,shade=blue",
            ],
            "shade",
        ),
        (
            &[
                "journal",
                "post",
                "--kind",
                "money",
                "--line",
                "account=A,amount_minor=ten",
            ],
            "amount_minor",
        ),
        (&["journal", "post", "--json", "{not json"], "--json"),
    ];
    for (arguments, named) in cases {
        let mut all = arguments.to_vec();
        all.extend(["--key", "x"]);
        let (out, _) = tql(&fake.url(), &all);
        assert_eq!(out.status.code(), Some(4), "{arguments:?}");
        let message = envelope(&out).error_body().unwrap().message.clone();
        assert!(message.contains(named), "{arguments:?}: {message}");
    }
    assert!(fake.requests().is_empty(), "nothing was sent");
}

#[test]
fn gat_004_a_command_that_does_not_exist_leaves_with_exit_4() {
    let fake = Fake::start(done);
    let (out, _) = tql(&fake.url(), &["nonsense", "do"]);
    assert_eq!(out.status.code(), Some(4));
    assert!(
        envelope(&out)
            .error_body()
            .unwrap()
            .message
            .contains("nonsense do")
    );
    assert!(fake.requests().is_empty());
    let (out, _) = tql(&fake.url(), &[]);
    assert_eq!(out.status.code(), Some(4), "no words at all");
    assert!(
        envelope(&out)
            .error_body()
            .unwrap()
            .message
            .contains("usage")
    );
}

#[test]
fn cli_015_a_replay_is_shown_as_the_service_sends_it_and_leaves_with_0() {
    let fake = Fake::start(|seen| {
        let key = seen
            .headers
            .get("idempotency-key")
            .cloned()
            .unwrap_or_default();
        (
            200,
            Reply::result("c", json!({"entry_id": "e-1"}))
                .with_key(&key)
                .replayed()
                .to_json(),
        )
    });
    let (out, _) = tql(
        &fake.url(),
        &[
            "account", "add", "--code", "X", "--name", "X", "--kind", "quantity", "--key", "same",
        ],
    );
    assert_eq!(out.status.code(), Some(0));
    assert!(envelope(&out).is_replayed());
}

#[test]
fn without_a_key_tql_makes_one_and_shows_it_and_a_dry_run_sends_none() {
    let fake = Fake::start(done);
    let (out, _) = tql(
        &fake.url(),
        &[
            "account", "add", "--code", "X", "--name", "X", "--kind", "quantity",
        ],
    );
    assert_eq!(out.status.code(), Some(0));
    let made = fake.requests()[0]
        .headers
        .get("idempotency-key")
        .cloned()
        .expect("a key was made");
    assert!(made.len() >= 16, "a key that will not repeat: {made}");
    assert_eq!(
        envelope(&out).idempotency_key(),
        Some(made.as_str()),
        "and shown in the reply"
    );
    let (again, _) = tql(
        &fake.url(),
        &[
            "account", "add", "--code", "X", "--name", "X", "--kind", "quantity",
        ],
    );
    assert_eq!(again.status.code(), Some(0));
    assert_ne!(
        fake.requests()[1].headers.get("idempotency-key"),
        Some(&made),
        "each run makes its own"
    );

    let preview = Fake::start(|_| (200, Reply::preview("c", json!({})).to_json()));
    let (out, _) = tql(
        &preview.url(),
        &[
            "account",
            "add",
            "--code",
            "X",
            "--name",
            "X",
            "--kind",
            "quantity",
            "--dry-run",
        ],
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(envelope(&out).kind(), ReplyKind::Preview);
    let sent = &preview.requests()[0];
    assert_eq!(sent.target, "/v1/commands/account.add?dry_run=true");
    assert!(
        !sent.headers.contains_key("idempotency-key"),
        "a preview needs no key"
    );
}

#[test]
fn a_read_is_a_get_with_its_inputs_in_the_query() {
    let fake = Fake::start(|_| (200, Reply::result("c", json!({"balances": []})).to_json()));
    let (out, _) = tql(&fake.url(), &["balance", "list", "--account", "LOC-BUGIS"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (out, _) = tql(&fake.url(), &["state", "hash"]);
    assert_eq!(out.status.code(), Some(0));
    let sent = fake.requests();
    assert_eq!(
        (sent[0].method.as_str(), sent[0].target.as_str()),
        ("GET", "/v1/reads/balance.list?account=LOC-BUGIS")
    );
    assert_eq!(
        (sent[1].method.as_str(), sent[1].target.as_str()),
        ("GET", "/v1/reads/state.hash")
    );
}

#[test]
fn cli_022_the_service_away_is_exit_1_with_an_error_that_may_be_retried() {
    let closed = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let (out, took) = tql(&format!("http://{closed}"), &["state", "hash"]);
    assert_eq!(out.status.code(), Some(1));
    let reply = envelope(&out);
    let error = reply.error_body().unwrap();
    assert_eq!(error.code, ErrorCode::Error);
    assert!(error.retry, "the service may come back");
    assert!(
        error.message.contains(&closed.to_string()),
        "names where it looked: {}",
        error.message
    );
    assert!(took < Duration::from_secs(5), "{took:?}");
}

/// The line is lost after a command went out: it may be done or not. The answer names the key, also one `tql` made itself, and
/// says to send it again with it; the same line without a key would be a second sale (M8, found by working a shop).
#[test]
fn a_command_without_an_answer_names_its_key() {
    // the line cut, a gateway's own page, and the ledger's own word that the command may be sent again
    let again = Reply::error(
        "c",
        ErrorBody::new(ErrorCode::Error, "the connection to the database was lost").retry(),
    );
    for lost in [
        (0, String::new()),
        (502, "<html>bad gateway</html>".into()),
        (503, again.to_json()),
    ] {
        let fake = Fake::start(move |_| lost.clone());
        let words = [
            "account", "add", "--code", "X", "--name", "X", "--kind", "quantity",
        ];
        let (out, _) = tql(&fake.url(), &words);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        let made = fake.requests()[0].headers["idempotency-key"].clone();
        let error = envelope(&out).error_body().unwrap().clone();
        assert!(
            error.message.ends_with(&format!(
                ". Whether it was done isn't known: send it again with --key {made}, and it is done once"
            )),
            "{}",
            error.message
        );
        assert_eq!(envelope(&out).idempotency_key(), Some(made.as_str()));
        // the line it says is the same command once more
        let (out, _) = tql(&fake.url(), &[&words[..], &["--key", &made]].concat());
        assert_eq!(fake.requests()[1].headers["idempotency-key"], made);
        assert_eq!(envelope(&out).idempotency_key(), Some(made.as_str()));
        // a dry run and a read did nothing, and have no key to say
        for nothing in [
            [&words[..], &["--dry-run"]].concat(),
            vec!["balance", "list"],
        ] {
            let (out, _) = tql(&fake.url(), &nothing);
            let error = envelope(&out).error_body().unwrap().clone();
            assert!(!error.message.contains("--key"), "{}", error.message);
            assert_eq!(envelope(&out).idempotency_key(), None);
        }
    }
}

/// The line it says can be typed as it stands: a key with a blank stands in quotes. And a refusal that is final names none.
#[test]
fn the_key_it_names_can_be_typed_and_a_final_answer_names_none() {
    let words = [
        "account", "add", "--code", "X", "--name", "X", "--kind", "quantity", "--key",
    ];
    let fake = Fake::start(|_| (0, String::new()));
    let (out, _) = tql(&fake.url(), &[&words[..], &["mei's second"]].concat());
    let error = envelope(&out).error_body().unwrap().clone();
    assert!(
        error.message.contains(r"--key 'mei'\''s second', and"),
        "{}",
        error.message
    );
    let no = Reply::error("c", ErrorBody::new(ErrorCode::Refused, "not enough stock"));
    let fake = Fake::start(move |_| (409, no.to_json()));
    let (out, _) = tql(&fake.url(), &[&words[..], &["k1"]].concat());
    let error = envelope(&out).error_body().unwrap().clone();
    assert_eq!(error.message, "not enough stock");
}

#[test]
fn an_answer_that_is_not_an_envelope_is_exit_1_and_says_so() {
    let fake = Fake::start(|_| (502, "<html>bad gateway</html>".into()));
    let (out, _) = tql(&fake.url(), &["state", "hash"]);
    assert_eq!(out.status.code(), Some(1));
    let reply = envelope(&out);
    assert_eq!(reply.error_body().unwrap().code, ErrorCode::Error);
    assert!(
        reply.error_body().unwrap().message.contains("502"),
        "{reply:?}"
    );
}

#[test]
fn what_does_not_belong_together_is_refused_before_anything_is_sent() {
    let fake = Fake::start(done);
    // a read writes nothing: a key, a dry run or a reason would mean nothing there
    for extra in [
        &["--key", "k"][..],
        &["--dry-run"][..],
        &["--reason", "why"][..],
    ] {
        let mut arguments = vec!["state", "hash"];
        arguments.extend(extra);
        let (out, _) = tql(&fake.url(), &arguments);
        assert_eq!(out.status.code(), Some(4), "{arguments:?}");
        assert!(
            envelope(&out)
                .error_body()
                .unwrap()
                .message
                .contains("is a read"),
            "{arguments:?}"
        );
    }
    // --json gives all the inputs: with an input flag too, which one would win?
    let (out, _) = tql(
        &fake.url(),
        &[
            "journal",
            "post",
            "--json",
            "{\"kind\": \"quantity\", \"lines\": []}",
            "--kind",
            "money",
            "--key",
            "j",
        ],
    );
    assert_eq!(out.status.code(), Some(4));
    assert!(
        envelope(&out)
            .error_body()
            .unwrap()
            .message
            .contains("--json")
    );
    assert!(fake.requests().is_empty(), "nothing was sent");
}

#[test]
fn the_credential_goes_with_every_request_and_is_never_printed() {
    // M3, task 3: from LEDGER_CREDENTIAL, else the file in LEDGER_CREDENTIAL_FILE; a file others can read is refused
    use std::os::unix::fs::PermissionsExt;
    let fake = Fake::start(done);
    let url = format!("http://{}", fake.address);
    // a false credential, built from pieces so that no whole one is ever written in the repository (rule 13)
    let token = format!(
        "tqk1_{}_{}",
        "0123456789abcdef".repeat(2),
        "feedface".repeat(8)
    );
    let token = token.as_str();
    let (output, _) = tql_with(
        &url,
        &[
            "account",
            "add",
            "--code",
            "CASH",
            "--name",
            "Cash",
            "--kind",
            "money",
            "--currency",
            "SGD",
        ],
        &[("LEDGER_CREDENTIAL", token)],
    );
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let seen = fake.seen.lock().unwrap().clone();
    // the fake serves the registry itself and records the rest: the command, here
    assert!(!seen.is_empty(), "the command was sent: {seen:?}");
    // compared, never printed: a failing test must not write the credential into its log
    let expected = format!("Bearer {token}");
    for request in &seen {
        assert!(
            request.headers.get("authorization") == Some(&expected),
            "the credential was not sent with {} {}",
            request.method,
            request.target
        );
    }
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!printed.contains("feedface"), "never printed: {printed}");

    let folder = std::env::temp_dir().join(format!("tql-credential-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("credential");
    std::fs::write(&file, format!("{token}\n")).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let path = file.to_str().unwrap();
    let (output, _) = tql_with(
        &url,
        &["balance", "list"],
        &[("LEDGER_CREDENTIAL_FILE", path)],
    );
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let last = fake.seen.lock().unwrap().last().cloned().unwrap();
    assert!(
        last.headers.get("authorization") == Some(&expected),
        "the credential from the file was not sent with {} {}",
        last.method,
        last.target
    );
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let before = fake.seen.lock().unwrap().len();
    let (output, _) = tql_with(
        &url,
        &["balance", "list"],
        &[("LEDGER_CREDENTIAL_FILE", path)],
    );
    assert_eq!(
        output.status.code(),
        Some(4),
        "a credential others can read is refused: {output:?}"
    );
    assert_eq!(
        fake.seen.lock().unwrap().len(),
        before,
        "and nothing is sent"
    );
    std::fs::remove_dir_all(&folder).ok();
}

// ---- M4, task 8: tql for people and for agents (written before the code) ----

fn balances(_: &Seen) -> (u16, String) {
    (
        200,
        Reply::result(
            "b-1",
            json!({"balances": [
                {"account": "CASH", "amount": "10.00", "currency": "SGD"},
                {"account": "SALES", "amount": "-10.00", "currency": "SGD"}
            ]}),
        )
        .to_json(),
    )
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn cli_003_piped_the_envelope_and_asked_a_table() {
    let fake = Fake::start(balances);
    let (piped, _) = tql(&fake.url(), &["balance", "list"]);
    assert_eq!(piped.status.code(), Some(0));
    assert!(envelope(&piped).is_ok(), "piped: the envelope");
    let (json, _) = tql(&fake.url(), &["balance", "list", "--output", "json"]);
    assert!(envelope(&json).is_ok());
    let (table, _) = tql(&fake.url(), &["balance", "list", "--output", "table"]);
    assert_eq!(table.status.code(), Some(0));
    let shown = text(&table);
    assert!(
        serde_json::from_str::<Value>(shown.trim()).is_err(),
        "not JSON: {shown}"
    );
    let lines: Vec<&str> = shown.lines().collect();
    for column in ["account", "amount", "currency"] {
        assert!(
            lines[0].contains(column),
            "the header names {column}: {shown}"
        );
    }
    assert!(
        lines
            .iter()
            .any(|l| l.contains("CASH") && l.contains("10.00")),
        "{shown}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("SALES") && l.contains("-10.00")),
        "{shown}"
    );
}

#[test]
fn cli_003_on_a_terminal_a_table() {
    // `script` gives tql a terminal of its own, as a person's shell does
    let fake = Fake::start(balances);
    let line = format!("{} balance list", env!("CARGO_BIN_EXE_tql"));
    let out = Command::new("script")
        .args(["-qec", &line, "/dev/null"])
        .env_clear()
        .env("LEDGER_URL", fake.url())
        .env(
            "LEDGER_CREDENTIAL",
            "tqk1_0123456789abcdef0123456789abcdef_test",
        )
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let shown = text(&out);
    assert!(
        !shown.trim_start().starts_with('{'),
        "a table, not the envelope: {shown}"
    );
    assert!(
        shown.contains("account") && shown.contains("CASH"),
        "{shown}"
    );
}

#[test]
fn a_command_as_a_table_is_one_line_and_its_exit_code_stays() {
    let fake = Fake::start(done);
    let (out, _) = tql(
        &fake.url(),
        &[
            "account", "add", "--code", "X", "--name", "X", "--kind", "quantity", "--output",
            "table",
        ],
    );
    assert_eq!(out.status.code(), Some(0));
    assert!(
        text(&out).trim().starts_with("done: account.add"),
        "{}",
        text(&out)
    );
    let refusing = Fake::start(|_| {
        (
            422,
            Reply::error(
                "c",
                ErrorBody::new(ErrorCode::Refused, "the account may not go below zero")
                    .with_rule("account.no-negative", "kernel"),
            )
            .to_json(),
        )
    });
    let (out, _) = tql(
        &refusing.url(),
        &[
            "account", "add", "--code", "X", "--name", "X", "--kind", "quantity", "--output",
            "table",
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    let shown = text(&out);
    assert!(shown.starts_with("refused: account.no-negative"), "{shown}");
    assert!(shown.contains("may not go below zero"), "{shown}");
}

/// A refusal, or a warning, that names commands to run instead: a person at a terminal sees them too, a line each, as they are typed.
#[test]
fn the_commands_to_run_instead_stand_in_the_table() {
    let lines = [
        "tql permission set --role staff --resource group:stock-losses --remove true",
        "tql permission set --role staff --resource 'group:*' --remove true",
    ];
    let shown_of = |fake: Fake, code: i32| {
        // any command will do: the table prints what an answer names, and this service knows `account add`
        let asked = "account add --code X --name X --kind quantity --output table";
        let words: Vec<&str> = asked.split(' ').collect();
        let (out, _) = tql(&fake.url(), &words);
        assert_eq!(out.status.code(), Some(code));
        text(&out)
    };
    let refused = shown_of(
        Fake::start(move |_| {
            let body = ErrorBody::new(ErrorCode::Refused, "staff would still have stock.adjust")
                .with_rule("permission.by-group", "access")
                .with_fact("instead", lines.map(String::from).to_vec());
            (422, Reply::error("c", body).to_json())
        }),
        2,
    );
    let warned = shown_of(
        Fake::start(move |asked| {
            let (status, body) = done(asked);
            let mut reply: serde_json::Value = serde_json::from_str(&body).unwrap();
            reply["warnings"] = json!([{"warning": "permission.still-by-group", "message": "still by its group", "instead": lines}]);
            (status, reply.to_string())
        }),
        0,
    );
    assert!(warned.contains("warning: still by its group\n"), "{warned}");
    for shown in [refused, warned] {
        for line in lines {
            assert!(shown.contains(&format!("\n  {line}\n")), "{shown}");
        }
    }
}

#[test]
fn an_output_that_is_neither_is_named() {
    let fake = Fake::start(balances);
    let (out, _) = tql(&fake.url(), &["balance", "list", "--output", "xml"]);
    assert_eq!(out.status.code(), Some(4));
    let message = envelope(&out).error_body().unwrap().message.clone();
    assert!(
        message.contains("--output") && message.contains("table") && message.contains("json"),
        "names what it may be: {message}"
    );
    assert!(fake.requests().is_empty(), "nothing sent");
}

#[test]
fn cli_016_commands_lists_every_command_and_read_with_its_one_line() {
    let fake = Fake::start(done);
    let (out, _) = tql(&fake.url(), &["commands", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let listed = envelope(&out).result_value().unwrap()["commands"].clone();
    let listed = listed.as_array().unwrap();
    let names: Vec<&str> = listed.iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        vec![
            "account.add",
            "journal.post",
            "balance.list",
            "state.hash",
            "status.get"
        ]
    );
    let post = listed.iter().find(|c| c["name"] == "journal.post").unwrap();
    assert_eq!(post["words"], "journal post");
    assert_eq!(post["kind"], "command");
    assert_eq!(post["summary"], "Post an entry");
    assert_eq!(
        listed.iter().find(|c| c["name"] == "state.hash").unwrap()["kind"],
        "read"
    );
    assert!(fake.requests().is_empty(), "the registry alone");
    let (table, _) = tql(&fake.url(), &["commands", "--output", "table"]);
    assert!(text(&table).contains("journal post") && text(&table).contains("Post an entry"));
}

#[test]
fn cli_011_describe_asks_the_service_by_either_name() {
    let fake = Fake::start(|seen| {
        (
            200,
            Reply::result(
                "d-1",
                json!({"name": "journal.post", "target": seen.target}),
            )
            .to_json(),
        )
    });
    for words in [
        vec!["describe", "journal.post", "--json"],
        vec!["describe", "journal", "post", "--json"],
    ] {
        let (out, _) = tql(&fake.url(), &words);
        assert_eq!(out.status.code(), Some(0), "{words:?}");
        assert_eq!(
            envelope(&out).result_value().unwrap()["name"],
            "journal.post"
        );
    }
    let sent = fake.requests();
    assert_eq!(sent.len(), 2);
    assert!(
        sent.iter()
            .all(|r| r.method == "GET" && r.target == "/v1/commands/journal.post")
    );
    let (unknown, _) = tql(&fake.url(), &["describe", "journal", "burn"]);
    assert_eq!(unknown.status.code(), Some(4));
    assert_eq!(
        fake.requests().len(),
        2,
        "nothing sent for a name the registry does not have"
    );
}

#[test]
fn cli_021_status_is_the_read_status_get() {
    let fake = Fake::start(|_| {
        (
            200,
            Reply::result("s-1", json!({"schema_version": 21})).to_json(),
        )
    });
    let (out, _) = tql(&fake.url(), &["status", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(envelope(&out).result_value().unwrap()["schema_version"], 21);
    let sent = fake.requests();
    assert_eq!(
        (sent[0].method.as_str(), sent[0].target.as_str()),
        ("GET", "/v1/reads/status.get")
    );
}

#[test]
fn cli_017_a_changed_registry_is_taken_on_the_next_run() {
    let served = Arc::new(Mutex::new(registry()));
    let fake = Fake::serving(Arc::clone(&served), done);
    let words = [
        "account", "add", "--code", "X", "--name", "X", "--kind", "quantity", "--note", "hi",
    ];
    let (before, _) = tql(&fake.url(), &words);
    assert_eq!(before.status.code(), Some(4), "no --note yet");
    served.lock().unwrap().commands[0]
        .inputs
        .push(InputSpec::new("note", InputKind::Text, false, "A note"));
    let (after, _) = tql(&fake.url(), &words);
    assert_eq!(after.status.code(), Some(0), "{}", text(&after));
    let sent: Value = serde_json::from_str(&fake.requests()[0].body).unwrap();
    assert_eq!(sent["inputs"]["note"], "hi");
}

// M4, task 9: `tql apply -f <file> [--stop-on-error]` (CLI-012, CLI-018). Written before the code, from
// `docs/design/m4-gate-tql.md`, section 9 ("Task 9 in detail").
//
//   One command or read per line, in the words a person types after `tql`, quoted as in a shell and never expanded; a
//   line that is empty or starts with `#` is skipped. A command line without `--key` or `--dry-run` is sent with the key
//   `f<digest>-<line>` (the first 16 hex of the SHA-256 of the file's bytes; lines count from 1, comments included).
//   One envelope, kind result: {file, digest, lines: [{line, words, key, exit, reply}], counts, stopped_at}. The exit
//   code is the worst outcome, in the order 1, 6, 5, 4, 2, 3, 0.

/// A file of the test's own, in a folder of its own.
fn file(name: &str, text: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("tql-apply-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{name}.tql"));
    std::fs::write(&path, text).unwrap();
    path
}

/// The first 16 hex of the SHA-256 of a file, as `sha256sum` gives it.
fn digest(path: &std::path::Path) -> String {
    let out = Command::new("sha256sum").arg(path).output().unwrap();
    String::from_utf8_lossy(&out.stdout)[..16].to_string()
}

fn report(out: &Output) -> Value {
    let reply = envelope(out);
    assert_eq!(reply.kind(), ReplyKind::Result, "{}", text(out));
    reply.result_value().unwrap().clone()
}

fn apply(fake: &Fake, path: &std::path::Path, more: &[&str]) -> Output {
    let mut arguments = vec!["apply", "-f", path.to_str().unwrap()];
    arguments.extend_from_slice(more);
    tql(&fake.url(), &arguments).0
}

fn counts(pairs: &[(&str, i64)]) -> Value {
    let mut all = json!({"done": 0, "replayed": 0, "refused": 0, "needs_approval": 0, "invalid": 0, "forbidden": 0,
                         "conflict": 0, "error": 0});
    for (outcome, n) in pairs {
        all[*outcome] = json!(n);
    }
    all
}

/// Answer each command by the first letter of its code: R refused, H held, I invalid, F forbidden, C conflict, E an
/// error of the service; anything else is done, and replayed when its key was seen before.
fn outcomes() -> impl Fn(&Seen) -> (u16, String) + Send + Sync + 'static {
    let keys = Mutex::new(std::collections::HashSet::new());
    move |seen: &Seen| {
        let body: Value = serde_json::from_str(&seen.body).unwrap_or(Value::Null);
        let code = body["inputs"]["code"].as_str().unwrap_or("").to_string();
        let error = |error: ErrorBody, status: u16| (status, Reply::error("c-9", error).to_json());
        match code.chars().next() {
            Some('R') => error(
                ErrorBody::new(ErrorCode::Refused, "that account is closed")
                    .with_rule("accounts.closed", "business"),
                422,
            ),
            Some('H') => error(
                ErrorBody::new(ErrorCode::NeedsApproval, "over the limit")
                    .with_fact("request", "APR-000001")
                    .with_fact("approvers", json!(["owner"])),
                202,
            ),
            Some('I') => error(ErrorBody::new(ErrorCode::Invalid, "not a good code"), 400),
            Some('F') => error(ErrorBody::new(ErrorCode::Forbidden, "not yours"), 403),
            Some('C') => error(ErrorBody::new(ErrorCode::Conflict, "changed since"), 409),
            Some('E') => error(ErrorBody::new(ErrorCode::Error, "it broke"), 500),
            _ => {
                let mut reply = Reply::result("c-1", json!({"account": code}));
                if let Some(key) = seen.headers.get("idempotency-key") {
                    reply = reply.with_key(key);
                    if !keys.lock().unwrap().insert(key.clone()) {
                        reply = reply.replayed();
                    }
                }
                (200, reply.to_json())
            }
        }
    }
}

fn add(code: &str) -> String {
    format!("account add --code {code} --name 'Account {code}' --kind quantity\n")
}

#[test]
fn cli_012_a_file_of_twenty_commands_is_twenty_outcomes_in_one_report() {
    let fake = Fake::start(outcomes());
    let mut text = String::from("# twenty accounts\n\n");
    for n in 1..=20 {
        text.push_str(&add(&format!("A{n:02}")));
    }
    let path = file("twenty", &text);
    let out = apply(&fake, &path, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", self::text(&out));
    let shown = report(&out);
    let digest = digest(&path);
    assert_eq!(shown["file"], path.to_str().unwrap());
    assert_eq!(shown["digest"], digest.as_str());
    let lines = shown["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 20);
    let sent = fake.requests();
    assert_eq!(sent.len(), 20);
    for (n, line) in lines.iter().enumerate() {
        let number = n as i64 + 3; // the comment and the blank line count
        assert_eq!(line["line"], number);
        let key = format!("f{digest}-{number}");
        assert_eq!(line["key"], key.as_str());
        assert_eq!(sent[n].headers["idempotency-key"], key);
        assert_eq!(line["exit"], 0);
        assert_eq!(line["reply"]["type"], "result");
        assert_eq!(
            line["words"],
            json!([
                "account",
                "add",
                "--code",
                format!("A{:02}", n + 1),
                "--name",
                format!("Account A{:02}", n + 1),
                "--kind",
                "quantity"
            ])
        );
    }
    assert_eq!(shown["counts"], counts(&[("done", 20)]));
    assert_eq!(shown["stopped_at"], Value::Null);
    assert_eq!(
        fake.asked.load(Ordering::SeqCst),
        1,
        "the registry is asked once for the whole file"
    );
}

#[test]
fn the_same_file_applied_again_sends_the_same_keys_and_a_changed_file_new_ones() {
    let fake = Fake::start(outcomes());
    let text = format!("{}{}{}", add("B1"), add("B2"), add("B3"));
    let path = file("twice", &text);
    let first = apply(&fake, &path, &[]);
    assert_eq!(first.status.code(), Some(0), "{}", self::text(&first));
    assert_eq!(report(&first)["counts"], counts(&[("done", 3)]));
    let again = apply(&fake, &path, &[]);
    assert_eq!(again.status.code(), Some(0), "a replay is a success");
    assert_eq!(report(&again)["counts"], counts(&[("replayed", 3)]));
    let keys = |out: &Output| -> Vec<Value> {
        report(out)["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["key"].clone())
            .collect()
    };
    assert_eq!(keys(&first), keys(&again));
    std::fs::write(&path, format!("# changed\n{text}")).unwrap();
    let changed = apply(&fake, &path, &[]);
    assert_eq!(report(&changed)["counts"], counts(&[("done", 3)]));
    assert!(
        keys(&changed).iter().all(|k| !keys(&first).contains(k)),
        "a changed file is a new digest, so new keys"
    );
}

#[test]
fn a_line_is_quoted_as_in_a_shell_and_nothing_is_expanded() {
    let fake = Fake::start(outcomes());
    let text = [
        r#"account add --code Q1 --name 'Shoes & "socks" $HOME' --kind quantity"#,
        r#"account add --code Q2 --name "it's \"ok\" \\ # not a comment" --kind quantity"#,
        r#"account add --code Q3 --name back\ slash\'d --kind quantity"#,
        "   # an indented comment",
        "   ",
        r#"account add --code Q4 --name ~/* --kind quantity"#,
        r#"account add --code Q5 --name "C:\dir" --kind quantity"#,
        "",
    ]
    .join("\n");
    let path = file("quoting", &text);
    let out = apply(&fake, &path, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", self::text(&out));
    let names: Vec<String> = fake
        .requests()
        .iter()
        .map(|seen| {
            let body: Value = serde_json::from_str(&seen.body).unwrap();
            body["inputs"]["name"].as_str().unwrap().to_string()
        })
        .collect();
    assert_eq!(
        names,
        vec![
            r#"Shoes & "socks" $HOME"#,
            r#"it's "ok" \ # not a comment"#,
            "back slash'd",
            "~/*",
            r#"C:\dir"#,
        ]
    );
    let numbers: Vec<i64> = report(&out)["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["line"].as_i64().unwrap())
        .collect();
    assert_eq!(numbers, vec![1, 2, 3, 6, 7]);
}

#[test]
fn a_line_that_is_wrong_before_sending_is_invalid_and_the_file_goes_on() {
    let fake = Fake::start(outcomes());
    let text = [
        "status",
        "commands",
        "describe journal post",
        "apply -f other.tql",
        "account add --code U1 --name 'never closed --kind quantity",
        "account add --code M1",
        "journal burn --kind quantity",
        add("G1").trim_end(),
    ]
    .join("\n");
    let path = file("wrong", &text);
    let out = apply(&fake, &path, &[]);
    assert_eq!(out.status.code(), Some(4), "{}", self::text(&out));
    let shown = report(&out);
    let lines = shown["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 8);
    for line in &lines[..7] {
        assert_eq!(line["exit"], 4, "{line}");
        assert_eq!(line["reply"]["error"]["code"], "invalid", "{line}");
        assert_eq!(line["key"], Value::Null, "nothing was sent: {line}");
    }
    for (line, word) in lines[..4]
        .iter()
        .zip(["status", "commands", "describe", "apply"])
    {
        let message = line["reply"]["error"]["message"].as_str().unwrap();
        assert!(
            message.contains(word) && message.contains("file"),
            "{message}"
        );
    }
    let unclosed = lines[4]["reply"]["error"]["message"].as_str().unwrap();
    assert!(unclosed.contains("quote"), "{unclosed}");
    let missing = lines[5]["reply"]["error"]["message"].as_str().unwrap();
    assert!(missing.contains("--name"), "{missing}");
    assert_eq!(lines[7]["exit"], 0);
    assert_eq!(fake.requests().len(), 1, "only the good line was sent");
    assert_eq!(shown["counts"], counts(&[("invalid", 7), ("done", 1)]));
}

#[test]
fn cli_018_five_commands_the_third_refused_then_stop_on_error() {
    let fake = Fake::start(outcomes());
    let text = format!(
        "# five, the third refused\n{}{}{}{}{}",
        add("S1"),
        add("S2"),
        add("R3"),
        add("S4"),
        add("S5")
    );
    let path = file("five", &text);
    let out = apply(&fake, &path, &[]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "the worst: {}",
        self::text(&out)
    );
    let shown = report(&out);
    assert_eq!(shown["lines"].as_array().unwrap().len(), 5);
    assert_eq!(shown["lines"][2]["exit"], 2);
    assert_eq!(
        shown["lines"][2]["reply"]["error"]["rule"]["id"],
        "accounts.closed"
    );
    assert_eq!(shown["counts"], counts(&[("done", 4), ("refused", 1)]));
    assert_eq!(shown["stopped_at"], Value::Null);
    assert_eq!(fake.requests().len(), 5);

    let stopped = apply(&fake, &path, &["--stop-on-error"]);
    assert_eq!(stopped.status.code(), Some(2), "{}", self::text(&stopped));
    let shown = report(&stopped);
    assert_eq!(
        shown["lines"].as_array().unwrap().len(),
        3,
        "only the lines run"
    );
    assert_eq!(shown["stopped_at"], 4, "the file's own line number");
    assert_eq!(shown["counts"], counts(&[("replayed", 2), ("refused", 1)]));
    assert_eq!(fake.requests().len(), 8, "nothing after the stop was sent");
}

#[test]
fn the_exit_code_is_the_worst_outcome_in_its_order() {
    let fake = Fake::start(outcomes());
    // worst first: 1, 6, 5, 4, 2, 3, 0
    for (codes, worst) in [
        (["H1", "R1"], 2),
        (["I1", "R2"], 4),
        (["I2", "H2"], 4),
        (["I3", "F1"], 5),
        (["F2", "C1"], 6),
        (["C2", "E1"], 1),
        (["H3", "K1"], 3),
        (["K2", "K3"], 0),
    ] {
        let path = file(
            &format!("worst-{}", codes.join("-")),
            &(add(codes[0]) + &add(codes[1])),
        );
        let out = apply(&fake, &path, &[]);
        assert_eq!(
            out.status.code(),
            Some(worst),
            "{codes:?}: {}",
            self::text(&out)
        );
        let exits: Vec<i64> = report(&out)["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["exit"].as_i64().unwrap())
            .collect();
        assert_eq!(exits.len(), 2, "{codes:?}");
    }
}

#[test]
fn a_line_keeps_its_own_key_a_preview_and_a_read_send_none() {
    let fake = Fake::start(outcomes());
    let text = [
        "account add --code K1 --name One --kind quantity --key mine-1",
        "account add --code K2 --name Two --kind quantity --dry-run",
        "balance list --account K1",
        "account add --code K3 --name Three --kind quantity",
        "",
    ]
    .join("\n");
    let path = file("keys", &text);
    let out = apply(&fake, &path, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", self::text(&out));
    let shown = report(&out);
    let keys: Vec<Value> = shown["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["key"].clone())
        .collect();
    let digest = digest(&path);
    assert_eq!(
        keys,
        vec![
            json!("mine-1"),
            Value::Null,
            Value::Null,
            json!(format!("f{digest}-4"))
        ]
    );
    let sent = fake.requests();
    assert_eq!(sent[0].headers["idempotency-key"], "mine-1");
    assert!(sent[1].target.contains("dry_run=true"));
    assert!(!sent[1].headers.contains_key("idempotency-key"));
    assert!(sent[2].method == "GET" && sent[2].target.starts_with("/v1/reads/balance.list"));
}

/// What a command warns of is as much for who runs a file of them: under its line, in its words, with what to run. A line that warns of
/// nothing has nothing under it.
#[test]
fn the_report_as_a_table_says_a_line_s_warnings_under_it() {
    let fake = Fake::start(|seen: &Seen| {
        let body: Value = serde_json::from_str(&seen.body).unwrap_or(Value::Null);
        let mut reply = Reply::result("c-1", json!({"account": body["inputs"]["code"]}));
        if body["inputs"]["code"] == "W1" {
            reply = reply
                .with_warning(json!("a plain one"))
                .with_warning(json!({"warning": "x", "message": "its paper waits", "instead": ["tql party update --code P-1"]}));
        }
        (200, reply.to_json())
    });
    let path = file("warned", &format!("{}{}", add("W1"), add("T1")));
    let out = apply(&fake, &path, &["--output", "table"]);
    assert_eq!(out.status.code(), Some(0));
    let shown = self::text(&out);
    let rows: Vec<&str> = shown.lines().collect();
    assert_eq!(rows.len(), 7, "{shown}");
    assert!(rows[1].starts_with("1 "), "{shown}");
    assert_eq!(
        rows[2..5],
        [
            "      warning: a plain one",
            "      warning: its paper waits",
            "        tql party update --code P-1"
        ],
        "{shown}"
    );
    assert!(rows[5].starts_with("2 "), "{shown}");
}

#[test]
fn the_report_as_a_table_is_a_row_a_line_then_the_counts() {
    let fake = Fake::start(outcomes());
    let long = "x".repeat(100);
    let text = format!(
        "{}{}account add --code L1 --name {long} --kind quantity\n",
        add("T1"),
        add("R1")
    );
    let path = file("table", &text);
    let out = apply(&fake, &path, &["--output", "table"]);
    assert_eq!(out.status.code(), Some(2));
    let shown = self::text(&out);
    let rows: Vec<&str> = shown.lines().collect();
    assert!(
        rows[0].starts_with("line") && rows[0].contains("outcome"),
        "{shown}"
    );
    assert!(
        rows[1].starts_with("1 ") && rows[1].contains("done"),
        "{shown}"
    );
    assert!(
        rows[2].starts_with("2 ")
            && rows[2].contains("refused")
            && rows[2].contains("accounts.closed"),
        "{shown}"
    );
    assert!(
        rows[3].starts_with("3 ") && rows[3].contains("account add --code L1"),
        "{shown}"
    );
    assert!(
        !shown.contains(&"x".repeat(60)),
        "the words are cut to 60 characters: {shown}"
    );
    assert!(
        shown
            .lines()
            .last()
            .unwrap()
            .starts_with("counts: done 2, refused 1"),
        "{shown}"
    );
}

#[test]
fn a_file_that_cannot_be_read_or_is_not_named_is_invalid_and_nothing_is_sent() {
    let fake = Fake::start(outcomes());
    let out = tql(&fake.url(), &["apply", "-f", "/no/such/folder/day.tql"]).0;
    assert_eq!(out.status.code(), Some(4), "{}", text(&out));
    let reply = envelope(&out);
    assert!(
        reply
            .error_body()
            .unwrap()
            .message
            .contains("/no/such/folder/day.tql"),
        "{}",
        text(&out)
    );
    let out = tql(&fake.url(), &["apply"]).0;
    assert_eq!(out.status.code(), Some(4), "{}", text(&out));
    assert!(envelope(&out).error_body().unwrap().message.contains("-f"));
    assert!(fake.requests().is_empty());
}

#[test]
fn a_read_whose_first_word_is_one_of_tql_s_own_is_still_run() {
    // `status` alone is tql's own word; `status get` is the read itself, and a file may hold it
    let fake = Fake::start(outcomes());
    let path = file("status-get", "status get\nstatus\n");
    let out = apply(&fake, &path, &[]);
    let shown = report(&out);
    assert_eq!(shown["lines"][0]["exit"], 0, "{}", text(&out));
    assert_eq!(shown["lines"][1]["exit"], 4, "{}", text(&out));
    let sent = fake.requests();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].method == "GET" && sent[0].target.starts_with("/v1/reads/status.get"));
}

// Found by the rehearsal of M4's hand-check sheet (M4, task 10): the tables of task 8 against the real service's
// answers. A command whose result holds a list showed the list; a record holding a list of words showed blank lines;
// `describe` showed only its error codes. Written before the fix.

/// A command's answer as the real service gives it: its result holds the balances it moved.
fn moved(seen: &Seen) -> (u16, String) {
    let result =
        json!({"entry_id": "e-1", "balances": [{"account": "LOC-BUGIS", "quantity": "4.0000"}]});
    if seen.target.contains("dry_run=true") {
        (200, Reply::preview("c-1", result).to_json())
    } else {
        let key = seen
            .headers
            .get("idempotency-key")
            .cloned()
            .unwrap_or_default();
        (200, Reply::result("c-1", result).with_key(&key).to_json())
    }
}

#[test]
fn a_command_whose_result_holds_a_list_is_one_line_and_a_preview_says_nothing_was_written() {
    let fake = Fake::start(moved);
    let sale = [
        "journal",
        "post",
        "--kind",
        "quantity",
        "--line",
        "account=LOC-BUGIS,sku=S,quantity=-1",
        "--line",
        "account=BND,sku=S,quantity=1",
        "--output",
        "table",
    ];
    let (out, _) = tql(&fake.url(), &sale);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out), "done: journal.post\n");
    let mut preview = sale.to_vec();
    preview.push("--dry-run");
    let (out, _) = tql(&fake.url(), &preview);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out), "preview: journal.post (nothing written)\n");
}

#[test]
fn a_held_command_names_its_approvers_as_words() {
    let fake = Fake::start(|_| {
        (
            202,
            Reply::error(
                "c",
                ErrorBody::new(
                    ErrorCode::NeedsApproval,
                    "sale.big: over a quantity of 2 needs approval",
                )
                .with_fact("request", "APR-000001")
                .with_fact("approvers", json!(["owner", "mgr"])),
            )
            .to_json(),
        )
    });
    let (out, _) = tql(
        &fake.url(),
        &[
            "account", "add", "--code", "X", "--name", "X", "--kind", "quantity", "--output",
            "table",
        ],
    );
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(
        text(&out),
        "held: APR-000001, approvers owner, mgr: sale.big: over a quantity of 2 needs approval\n"
    );
}

#[test]
fn a_record_is_its_fields_with_lists_of_words_joined_and_nothing_as_none() {
    let fake = Fake::start(|_| {
        (
            200,
            Reply::result(
                "c",
                json!({"schema_version": 22, "approvers": ["owner", "mgr"], "last_backup": null}),
            )
            .to_json(),
        )
    });
    let (out, _) = tql(&fake.url(), &["status", "--output", "table"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        text(&out),
        "approvers: owner, mgr\nlast_backup: none\nschema_version: 22\n"
    );
}

#[test]
fn describe_as_a_table_gives_everything_not_only_the_errors() {
    let fake = Fake::start(|_| {
        (
            200,
            Reply::result(
                "c",
                json!({
                    "name": "journal.post", "summary": "Post an entry", "kind": "command",
                    "inputs": [
                        {"name": "kind", "kind": "choice", "required": true, "summary": "What it moves",
                         "choices": ["quantity", "money"]},
                        {"name": "effective_at", "kind": "time", "required": false, "summary": "When"},
                        {"name": "lines", "kind": "records", "required": true, "summary": "The lines"}
                    ],
                    "permission": {"resource": "command:journal.post", "group": "group:journal", "all": "group:*"},
                    "rules": [{"code": "sale.big", "layer": "business", "effect": "approval",
                               "words": "sale.big: a journal command over a quantity of 2 by a manager needs approval"}],
                    "example": "tql journal post --kind quantity --line account=X",
                    "errors": [{"code": "ok", "exit": 0}, {"code": "error", "exit": 1}, {"code": "refused", "exit": 2}],
                    "registry_version": "test.1"
                }),
            )
            .to_json(),
        )
    });
    let (out, _) = tql(
        &fake.url(),
        &["describe", "journal", "post", "--output", "table"],
    );
    assert_eq!(out.status.code(), Some(0));
    let shown = text(&out);
    let lines: Vec<&str> = shown.lines().collect();
    assert_eq!(lines[0], "journal.post (command): Post an entry", "{shown}");
    assert!(
        shown.contains("permission: command:journal.post, group:journal or group:*"),
        "{shown}"
    );
    let kind = lines
        .iter()
        .find(|l| l.trim_start().starts_with("--kind"))
        .expect(&shown);
    assert!(
        kind.contains("choice") && kind.contains("required") && kind.contains("quantity, money"),
        "{kind}"
    );
    let when = lines
        .iter()
        .find(|l| l.trim_start().starts_with("--effective-at"))
        .expect(&shown);
    assert!(!when.contains("required"), "{when}");
    assert!(
        lines.iter().any(|l| l.trim_start().starts_with("--line ")),
        "records by their flag: {shown}"
    );
    assert!(
        shown.contains(
            "sale.big: a journal command over a quantity of 2 by a manager needs approval"
        ),
        "{shown}"
    );
    assert!(
        shown.contains("example: tql journal post --kind quantity"),
        "{shown}"
    );
    assert!(
        shown.contains("errors: ok 0, error 1, refused 2"),
        "{shown}"
    );
    assert!(shown.contains("registry: test.1"), "{shown}");
}

// ---- M7, task 6a: `tql import upload` (cases IMP-001 and IMP-012). Written before the code.
//
// `tql import upload`, as these tests use it:
//   tql import upload <file> --kind parties|items|opening_balances [--key K]
//   It reads the file here (CSV in any common dialect), and sends its rows by `import.upload`, in parts within the
//   request limit: the first part says the kind, the file's own name, the SHA-512 of its bytes, the header row and how
//   many rows there are; each further part names the batch the first part made. The keys are K:1, K:2, ...
//   One envelope, kind result: {batch, state, kind, file, digest, columns, rows, parts}.

fn import_fixture(name: &str) -> String {
    format!(
        "{}/tests/fixtures/import/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// The registry, with `import.upload` as the service of M7 serves it.
fn registry_with_import() -> Arc<Mutex<Registry>> {
    let mut registry = registry();
    registry.commands.push(CommandInfo {
        name: "import.upload".into(),
        summary: "Upload a part of a file's rows".into(),
        inputs: vec![
            InputSpec::new("batch", InputKind::Text, false, "batch"),
            InputSpec::new("kind", InputKind::Choice, false, "kind").choices(&[
                "parties",
                "items",
                "opening_balances",
            ]),
            InputSpec::new("file_name", InputKind::Text, false, "name"),
            InputSpec::new("file_digest", InputKind::Text, false, "digest"),
            InputSpec::new("headers", InputKind::Texts, false, "headers"),
            InputSpec::new("total_rows", InputKind::Integer, false, "rows"),
            InputSpec::new("rows", InputKind::Records, true, "rows").fields(vec![
                InputSpec::new("n", InputKind::Integer, true, "n"),
                InputSpec::new("cells", InputKind::Texts, true, "cells"),
            ]),
        ],
    });
    Arc::new(Mutex::new(registry))
}

/// A service that takes the parts of one upload as the real one does: the batch IMP-000007, uploading until the last
/// row is in. `refuse_part`, when given, is the part it answers with a refusal.
fn uploads(refuse_part: Option<usize>) -> impl Fn(&Seen) -> (u16, String) + Send + Sync + 'static {
    let state = Mutex::new((0_usize, 0_i64, 0_i64));
    move |seen: &Seen| {
        let body: Value = serde_json::from_str(&seen.body).unwrap_or(Value::Null);
        let mut state = state.lock().unwrap();
        state.0 += 1;
        if refuse_part == Some(state.0) {
            let error = ErrorBody::new(
                ErrorCode::Invalid,
                "row 3 is already in the batch IMP-000007",
            );
            return (400, Reply::error("c-1", error).to_json());
        }
        if let Some(total) = body["inputs"]["total_rows"].as_i64() {
            state.1 = total;
        }
        state.2 += body["inputs"]["rows"]
            .as_array()
            .map_or(0, |rows| rows.len() as i64);
        let name = if state.2 == state.1 {
            "uploaded"
        } else {
            "uploading"
        };
        let mut reply = Reply::result(
            "c-1",
            json!({"batch": "IMP-000007", "state": name, "rows_held": state.2, "total_rows": state.1}),
        );
        if let Some(key) = seen.headers.get("idempotency-key") {
            reply = reply.with_key(key);
        }
        (200, reply.to_json())
    }
}

fn sha512(path: &str) -> String {
    use sha2::Digest;
    sha2::Sha512::digest(std::fs::read(path).unwrap())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn inputs_of(seen: &Seen) -> Value {
    serde_json::from_str::<Value>(&seen.body).unwrap()["inputs"].clone()
}

/// IMP-001 through `tql`: the messy file and the clean one are sent as the same forty rows; the first part says the
/// file's own name and the SHA-512 of its bytes; the file itself is never sent.
#[test]
fn imp_001_import_upload_sends_a_file_s_rows_and_never_the_file() {
    let fake = Fake::serving(registry_with_import(), uploads(None));
    let messy = import_fixture("parties-messy.csv");
    let (out, _) = tql(
        &fake.url(),
        &[
            "import", "upload", &messy, "--kind", "parties", "--key", "up",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(
        report(&out),
        json!({"batch": "IMP-000007", "state": "uploaded", "kind": "parties", "file": "parties-messy.csv",
               "digest": sha512(&messy), "columns": 6, "rows": 40, "parts": 1})
    );
    let sent = fake.requests();
    assert_eq!(sent.len(), 1, "forty rows are one part");
    assert_eq!(
        (sent[0].method.as_str(), sent[0].target.as_str()),
        ("POST", "/v1/commands/import.upload")
    );
    assert_eq!(
        sent[0].headers.get("idempotency-key").map(String::as_str),
        Some("up:1")
    );
    let inputs = inputs_of(&sent[0]);
    assert_eq!(
        json!([
            inputs["kind"],
            inputs["file_name"],
            inputs["file_digest"],
            inputs["total_rows"],
            inputs["batch"]
        ]),
        json!(["parties", "parties-messy.csv", sha512(&messy), 40, null])
    );
    assert_eq!(
        inputs["headers"],
        json!([
            "Customer no.",
            "Full name",
            "Type",
            "Phone",
            "E-mail",
            "Grade"
        ])
    );
    assert_eq!(
        inputs["rows"][0],
        json!({"n": 1, "cells": ["C-0001", "Aisha Rahman", "person", "+65 8000 0001", "c0001@example.com", "A"]})
    );
    assert_eq!(inputs["rows"][39]["n"], 40);
    // neither the folders of the file nor its byte-order mark leave the machine
    assert!(!sent[0].body.contains("fixtures") && !sent[0].body.contains('\u{feff}'));

    // the clean file: the same rows, field for field
    let clean = import_fixture("parties-clean.csv");
    let (out, _) = tql(
        &fake.url(),
        &[
            "import", "upload", &clean, "--kind", "parties", "--key", "up2",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let second = inputs_of(&fake.requests()[1]);
    assert_eq!(second["rows"], inputs["rows"]);
    assert_eq!(second["file_digest"], sha512(&clean));
    assert_ne!(second["file_digest"], inputs["file_digest"]);

    // without a key tql makes one, the same stem for every part of the upload; two uploads never share it
    let (out, _) = tql(
        &fake.url(),
        &["import", "upload", &clean, "--kind", "parties"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let (out, _) = tql(
        &fake.url(),
        &["import", "upload", &clean, "--kind", "parties"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let sent = fake.requests();
    let keys: Vec<&str> = sent[2..]
        .iter()
        .map(|seen| seen.headers["idempotency-key"].as_str())
        .collect();
    assert!(
        keys.iter().all(|key| key.ends_with(":1") && key.len() > 10),
        "{keys:?}"
    );
    assert_ne!(keys[0], keys[1]);
    // as a table: what a person reads
    let (out, _) = tql(
        &fake.url(),
        &[
            "import", "upload", &clean, "--kind", "parties", "--output", "table",
        ],
    );
    let shown = text(&out);
    assert!(
        shown.contains("batch: IMP-000007") && shown.contains("rows: 40"),
        "{shown}"
    );
}

/// IMP-012 through `tql`: twenty thousand rows go in parts, each within the request limit; every row once, in order;
/// the parts after the first name the batch and carry rows only.
#[test]
fn imp_012_a_large_file_goes_in_parts_within_the_request_limit() {
    let mut csv = String::from("code,name,kind,phone,email,grade\n");
    for n in 1..=20_000 {
        csv.push_str(&format!(
            "C-{n:05},Party number {n},company,+65 8000 {:04},c{n:05}@example.com,A\n",
            n % 10_000
        ));
    }
    let path = file("large", &csv).with_extension("csv");
    std::fs::write(&path, &csv).unwrap();
    let fake = Fake::serving(registry_with_import(), uploads(None));
    let (out, _) = tql(
        &fake.url(),
        &[
            "import",
            "upload",
            path.to_str().unwrap(),
            "--kind",
            "parties",
            "--key",
            "big",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let sent = fake.requests();
    assert!(sent.len() >= 3, "{} parts", sent.len());
    let done = report(&out);
    assert_eq!(
        json!([done["batch"], done["state"], done["rows"], done["parts"]]),
        json!(["IMP-000007", "uploaded", 20_000, sent.len()])
    );
    let mut numbers = Vec::new();
    for (index, seen) in sent.iter().enumerate() {
        assert!(
            seen.body.len() <= 1024 * 1024,
            "part {} is {} bytes",
            index + 1,
            seen.body.len()
        );
        assert_eq!(
            seen.headers["idempotency-key"],
            format!("big:{}", index + 1)
        );
        let inputs = inputs_of(seen);
        let names: Vec<&str> = inputs
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        if index == 0 {
            assert_eq!(
                names,
                [
                    "file_digest",
                    "file_name",
                    "headers",
                    "kind",
                    "rows",
                    "total_rows"
                ]
            );
            assert_eq!(inputs["total_rows"], 20_000);
        } else {
            assert_eq!(names, ["batch", "rows"]);
            assert_eq!(inputs["batch"], "IMP-000007");
        }
        numbers.extend(
            inputs["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["n"].as_i64().unwrap()),
        );
    }
    assert_eq!(
        numbers,
        (1..=20_000).collect::<Vec<i64>>(),
        "every row once, in the file's order"
    );
    assert_eq!(
        inputs_of(&sent[sent.len() - 1])["rows"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["cells"][0],
        "C-20000"
    );
}

#[test]
fn import_upload_sends_nothing_of_a_file_it_cannot_read_and_stops_at_a_refused_part() {
    let fake = Fake::serving(registry_with_import(), uploads(None));
    let clean = import_fixture("parties-clean.csv");
    let stopped = |arguments: &[&str], words: &[&str]| {
        let (out, _) = tql(&fake.url(), arguments);
        assert_eq!(out.status.code(), Some(4), "{arguments:?}: {}", text(&out));
        let message = envelope(&out).error_body().unwrap().message.clone();
        assert!(
            words.iter().all(|word| message.contains(word)),
            "{arguments:?}: {message}"
        );
    };
    // no file; a file that is not there; no kind; a word it does not take; two files
    stopped(&["import", "upload", "--kind", "parties"], &["file"]);
    stopped(
        &[
            "import",
            "upload",
            "/no/such/folder/parties.csv",
            "--kind",
            "parties",
        ],
        &["/no/such/folder/parties.csv"],
    );
    stopped(&["import", "upload", &clean], &["--kind"]);
    stopped(
        &["import", "upload", &clean, "--kind", "parties", "--dry-run"],
        &["--dry-run"],
    );
    stopped(
        &["import", "upload", &clean, &clean, "--kind", "parties"],
        &["one file"],
    );
    // a file that is not UTF-8, and one with a row longer than its header: the reason, with the file's name
    let latin = file("latin", "x").with_extension("csv");
    std::fs::write(&latin, b"code,name\nC-1,Ren\xe9\n").unwrap();
    stopped(
        &[
            "import",
            "upload",
            latin.to_str().unwrap(),
            "--kind",
            "parties",
        ],
        &["UTF-8", "latin.csv"],
    );
    let long = file("long", "x").with_extension("csv");
    std::fs::write(&long, "code,name\nC-1,Tan\nC-2,Lim,extra\n").unwrap();
    stopped(
        &[
            "import",
            "upload",
            long.to_str().unwrap(),
            "--kind",
            "parties",
        ],
        &["line 3", "long.csv"],
    );
    assert!(fake.requests().is_empty(), "nothing was sent");

    // a service that does not know import.upload: said before anything is sent
    let old = Fake::start(done);
    let (out, _) = tql(
        &old.url(),
        &["import", "upload", &clean, "--kind", "parties"],
    );
    assert_eq!(out.status.code(), Some(4), "{}", text(&out));
    assert!(
        envelope(&out)
            .error_body()
            .unwrap()
            .message
            .contains("import.upload"),
        "{}",
        text(&out)
    );
    assert!(old.requests().is_empty());

    // a part the service refuses: its answer is shown as it is, and no further part is sent
    let mut csv = String::from("code,name\n");
    for n in 1..=20_000 {
        csv.push_str(&format!(
            "C-{n:05},A party with a long enough name to fill parts number {n}\n"
        ));
    }
    let big = file("refused", "x").with_extension("csv");
    std::fs::write(&big, &csv).unwrap();
    let refusing = Fake::serving(registry_with_import(), uploads(Some(2)));
    let (out, _) = tql(
        &refusing.url(),
        &[
            "import",
            "upload",
            big.to_str().unwrap(),
            "--kind",
            "parties",
            "--key",
            "r",
        ],
    );
    assert_eq!(out.status.code(), Some(4), "{}", text(&out));
    let message = envelope(&out).error_body().unwrap().message.clone();
    assert!(
        message.contains("row 3 is already in the batch IMP-000007"),
        "{message}"
    );
    assert!(
        message.contains("part 2") && message.contains("IMP-000007"),
        "{message}"
    );
    assert_eq!(
        refusing.requests().len(),
        2,
        "the parts after the refused one are not sent"
    );

    // given the command's own inputs and no file, `import upload` is the command itself, as any command: texts are
    // written with a bar between them (a text that holds a comma or a bar goes by --json)
    let (out, _) = tql(
        &fake.url(),
        &[
            "import",
            "upload",
            "--batch",
            "IMP-000007",
            "--row",
            "n=3,cells=C-3|Lim Tan||A",
            "--key",
            "by-hand",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let sent = fake.requests();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].headers.get("idempotency-key").map(String::as_str),
        Some("by-hand")
    );
    assert_eq!(
        inputs_of(&sent[0]),
        json!({"batch": "IMP-000007", "rows": [{"n": 3, "cells": ["C-3", "Lim Tan", "", "A"]}]})
    );

    // in a file of commands an upload is not a line: it reads a file of its own
    let lines = file(
        "with-upload",
        &format!("{}\nimport upload {clean} --kind parties\n", add("A1")),
    );
    let out = apply(&fake, &lines, &[]);
    assert_eq!(out.status.code(), Some(4), "{}", text(&out));
    let reported = report(&out);
    assert_eq!(reported["counts"], counts(&[("done", 1), ("invalid", 1)]));
    assert!(
        reported["lines"][1]["reply"]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("on its own"),
        "{reported}"
    );
    assert_eq!(
        fake.requests().len(),
        2,
        "of the file, only the account was sent"
    );
}

// ---- M7, task 6b: `tql describe import <batch>` (case IMP-002 through `tql`). Written before the code.

/// `describe import <batch>` is the read `import.describe` of that batch; `describe import upload` is still the
/// description of the command.
#[test]
fn imp_002_describe_import_asks_for_a_batch_s_proposal() {
    let served = registry_with_import();
    served.lock().unwrap().reads.push(CommandInfo {
        name: "import.describe".into(),
        summary: "A batch's columns and the mapping proposed".into(),
        inputs: vec![InputSpec::new("batch", InputKind::Text, true, "batch")],
    });
    let fake = Fake::serving(served, |seen: &Seen| {
        let answer = if seen.target.starts_with("/v1/reads/import.describe") {
            json!({"batch": "IMP-000007", "columns": [{"column": 1, "header": "Customer no.", "proposed": "code"}]})
        } else {
            json!({"name": "import.upload"})
        };
        (200, Reply::result("c-1", answer).to_json())
    });
    let (out, _) = tql(&fake.url(), &["describe", "import", "IMP-000007"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(report(&out)["columns"][0]["proposed"], "code");
    let sent = fake.requests();
    assert_eq!(
        (sent[0].method.as_str(), sent[0].target.as_str()),
        ("GET", "/v1/reads/import.describe?batch=IMP-000007")
    );
    // the description of a command of the same first word is asked for as before
    let (out, _) = tql(&fake.url(), &["describe", "import", "upload"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(fake.requests()[1].target, "/v1/commands/import.upload");
    // as a table: a row a column
    let (out, _) = tql(
        &fake.url(),
        &["describe", "import", "IMP-000007", "--output", "table"],
    );
    let shown = text(&out);
    assert!(
        shown.contains("Customer no.") && shown.contains("code"),
        "{shown}"
    );
    // a service that has no such read says so in tql's own words
    let old = Fake::serving(registry_with_import(), done);
    let (out, _) = tql(&old.url(), &["describe", "import", "IMP-000007"]);
    assert_eq!(out.status.code(), Some(4), "{}", text(&out));
    let message = envelope(&out).error_body().unwrap().message.clone();
    assert!(
        message.contains("has no read import.describe") && message.contains("IMP-000007"),
        "{message}"
    );
    assert!(old.requests().is_empty());
}

// ---- M7, task 6c: `tql import preview --batch <batch>` (case IMP-005 through `tql`). Written before the code.

/// The registry with `import.preview`, as the service of task 6c serves it.
fn registry_with_preview() -> Arc<Mutex<Registry>> {
    let served = registry_with_import();
    served.lock().unwrap().commands.push(CommandInfo {
        name: "import.preview".into(),
        summary: "What each row of a batch would do".into(),
        inputs: vec![
            InputSpec::new("batch", InputKind::Text, true, "batch"),
            InputSpec::new("after", InputKind::Integer, false, "after"),
            InputSpec::new("limit", InputKind::Integer, false, "limit"),
            InputSpec::new("mapping_digest", InputKind::Text, false, "digest"),
        ],
    });
    served
}

/// A service's page of a preview of forty rows, fifteen at a time, whatever the limit asked: row 7 is invalid, rows 11
/// and 22 duplicates of rows 1 and 2, row 39 a duplicate of the record; the rest would be done. The last page marks
/// the batch. `digest` gives the mapping's digest of each page.
fn page_of_forty(seen: &Seen, digest: fn(i64) -> &'static str) -> (u16, String) {
    let asked: Value = serde_json::from_str(&seen.body).unwrap_or(Value::Null);
    let after = asked["inputs"]["after"].as_i64().unwrap_or(0);
    let through = (after + 15).min(40);
    let mut counts = serde_json::Map::new();
    let mut rows = Vec::new();
    for row in after + 1..=through {
        let one = match row {
            7 => {
                json!({"row": 7, "outcome": "invalid", "column": 3, "header": "kind", "field": "kind",
                        "reason": "\"company\" is not one of person, organisation"})
            }
            11 => json!({"row": 11, "outcome": "duplicate_of_row", "of": 1}),
            22 => json!({"row": 22, "outcome": "duplicate_of_row", "of": 2}),
            39 => json!({"row": 39, "outcome": "duplicate_of_record", "of": "C-9001"}),
            _ => json!({"row": row, "outcome": "would_be_done", "command": "party.add"}),
        };
        let outcome = one["outcome"].as_str().unwrap().to_string();
        let so_far = counts.get(&outcome).and_then(Value::as_i64).unwrap_or(0);
        counts.insert(outcome, json!(so_far + 1));
        rows.push(one);
    }
    let dry = seen.target.contains("dry_run=true");
    let state = if through == 40 && !dry {
        "previewed"
    } else {
        "mapped"
    };
    let answer = json!({"batch": "IMP-000007", "kind": "parties", "state": state, "mapping_digest": digest(after),
                        "total_rows": 40, "from": after + 1, "through": through, "more": through < 40,
                        "counts": counts, "rows": rows, "note": null});
    let reply = if dry {
        Reply::preview("c-1", answer)
    } else {
        Reply::result("c-1", answer).with_key(
            seen.headers
                .get("idempotency-key")
                .map_or("", String::as_str),
        )
    };
    (200, reply.to_json())
}

#[test]
fn customer_preview_keeps_each_column_warning_across_pages() {
    let fake = Fake::serving(registry_with_preview(), |seen| {
        let request: Value = serde_json::from_str(&seen.body).unwrap();
        let first = request["inputs"]["after"] == 0;
        let warnings = if first {
            json!(["email evidence missing", "sms evidence missing"])
        } else {
            json!(["sms evidence missing", "voice evidence missing"])
        };
        let answer = json!({
            "batch":"IMP-000007", "kind":"customers", "mapping_digest":"d1",
            "total_rows":2, "through": if first { 1 } else { 2 }, "more":first,
            "counts":{"invalid":1}, "rows":[{"outcome":"invalid"}], "warnings":warnings
        });
        (200, Reply::result("c-1", answer).to_json())
    });
    let args = ["import", "preview", "--batch", "IMP-000007"];
    let (out, _) = tql(&fake.url(), &args);
    let warnings = [
        "email evidence missing",
        "sms evidence missing",
        "voice evidence missing",
    ];
    assert_eq!(report(&out)["warnings"], json!(warnings));
    let (out, _) = tql(&fake.url(), &[&args[..], &["--output", "table"]].concat());
    for warning in warnings {
        assert_eq!(text(&out).matches(warning).count(), 1, "{}", text(&out));
    }
}

/// `tql import preview --batch <batch>` asks page after page, adds up the counts, and answers once with the rows that
/// would not be done. With `--after` or `--limit` it is the command itself, one page.
#[test]
fn imp_005_tql_import_preview_pages_and_adds_up() {
    let fake = Fake::serving(registry_with_preview(), |seen: &Seen| {
        page_of_forty(seen, |_| "d1")
    });
    let (out, _) = tql(
        &fake.url(),
        &["import", "preview", "--batch", "IMP-000007", "--key", "pv"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let answer = report(&out);
    assert_eq!(
        json!([
            answer["batch"],
            answer["kind"],
            answer["state"],
            answer["mapping_digest"],
            answer["total_rows"],
            answer["pages"],
            answer["note"]
        ]),
        json!(["IMP-000007", "parties", "previewed", "d1", 40, 3, null])
    );
    assert_eq!(
        answer["counts"],
        json!({"would_be_done": 36, "invalid": 1, "duplicate_of_row": 2, "duplicate_of_record": 1})
    );
    assert_eq!(
        answer["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["row"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        vec![7, 11, 22, 39],
        "the rows that would not be done"
    );
    assert_eq!(answer["rows"][0]["column"], 3);
    // three pages: each after the last, each with a key of its own
    let sent = fake.requests();
    assert_eq!(sent.len(), 3);
    for (index, seen) in sent.iter().enumerate() {
        assert_eq!(
            (seen.method.as_str(), seen.target.as_str()),
            ("POST", "/v1/commands/import.preview")
        );
        let body: Value = serde_json::from_str(&seen.body).unwrap();
        assert_eq!(
            body["inputs"],
            json!({"batch": "IMP-000007", "after": index * 15, "limit": 1000})
        );
        assert_eq!(seen.headers["idempotency-key"], format!("pv:{}", index + 1));
    }
    // as a dry run, every page is: nothing is marked
    let (out, _) = tql(
        &fake.url(),
        &["import", "preview", "--batch", "IMP-000007", "--dry-run"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let reply = envelope(&out);
    assert_eq!(reply.kind(), ReplyKind::Preview, "{}", text(&out));
    assert_eq!(reply.result_value().unwrap()["state"], "mapped");
    assert!(
        fake.requests()[3..]
            .iter()
            .all(|seen| seen.target.contains("dry_run=true")),
        "{:?}",
        fake.requests()
    );
    // with --after or --limit it is the command itself: one page, as the service answers it
    let before = fake.requests().len();
    let (out, _) = tql(
        &fake.url(),
        &[
            "import",
            "preview",
            "--batch",
            "IMP-000007",
            "--after",
            "15",
            "--limit",
            "15",
            "--key",
            "p2",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let page = report(&out);
    assert_eq!(
        json!([page["from"], page["through"], page["more"]]),
        json!([16, 30, true])
    );
    assert_eq!(fake.requests().len(), before + 1);

    // a mapping that changes between two pages stops it
    let changing = Fake::serving(registry_with_preview(), |seen: &Seen| {
        page_of_forty(seen, |after| if after < 15 { "d1" } else { "d2" })
    });
    let (out, _) = tql(
        &changing.url(),
        &["import", "preview", "--batch", "IMP-000007"],
    );
    assert_eq!(out.status.code(), Some(6), "{}", text(&out));
    let message = envelope(&out).error_body().unwrap().message.clone();
    assert!(
        message.contains("mapping")
            && message.contains("changed")
            && message.contains("IMP-000007"),
        "{message}"
    );
    assert_eq!(
        changing.requests().len(),
        2,
        "it stops at the page that differs"
    );

    // a service that has no such command says so in tql's own words, and is sent nothing
    let old = Fake::serving(registry_with_import(), done);
    let (out, _) = tql(&old.url(), &["import", "preview", "--batch", "IMP-000007"]);
    assert_eq!(out.status.code(), Some(4), "{}", text(&out));
    let message = envelope(&out).error_body().unwrap().message.clone();
    assert!(
        message.contains("has no command import.preview"),
        "{message}"
    );
    assert!(old.requests().is_empty());
}

// ---- M7, task 6d: `tql import apply --batch <batch>` (cases IMP-006 and IMP-007 through `tql`). Written before the
// code.

/// The registry with `import.preview` and `import.apply`, as the service of task 6d serves it.
fn registry_with_apply() -> Arc<Mutex<Registry>> {
    let served = registry_with_preview();
    let page = vec![
        InputSpec::new("batch", InputKind::Text, true, "batch"),
        InputSpec::new("after", InputKind::Integer, false, "after"),
        InputSpec::new("limit", InputKind::Integer, false, "limit"),
        InputSpec::new("mapping_digest", InputKind::Text, false, "digest"),
    ];
    served.lock().unwrap().commands.push(CommandInfo {
        name: "import.apply".into(),
        summary: "Apply a previewed batch, a page at a time".into(),
        inputs: page,
    });
    served
}

/// A service's page of an apply of forty rows, fifteen at a time: row 7 failed, row 11 skipped, row 12 done before,
/// the rest applied; the last page leaves the batch partly applied.
fn applied_page_of_forty(seen: &Seen) -> (u16, String) {
    let asked: Value = serde_json::from_str(&seen.body).unwrap_or(Value::Null);
    let after = asked["inputs"]["after"].as_i64().unwrap_or(0);
    let through = (after + 15).min(40);
    let mut counts = serde_json::Map::new();
    let mut rows = Vec::new();
    for row in after + 1..=through {
        let one = match row {
            7 => {
                json!({"row": 7, "outcome": "failed", "command": "party.add", "code": "invalid", "column": 3,
                        "header": "kind", "field": "kind", "reason": "\"company\" is not one of person, organisation"})
            }
            11 => json!({"row": 11, "outcome": "skipped", "of": 1}),
            12 => json!({"row": 12, "outcome": "done"}),
            _ => json!({"row": row, "outcome": "applied", "command": "party.add"}),
        };
        let outcome = one["outcome"].as_str().unwrap().to_string();
        let so_far = counts.get(&outcome).and_then(Value::as_i64).unwrap_or(0);
        counts.insert(outcome, json!(so_far + 1));
        rows.push(one);
    }
    if seen.target.contains("dry_run=true") {
        let refused = ErrorBody::new(
            ErrorCode::Invalid,
            "import.apply has no dry run: the preview is the dry run (import.preview)",
        );
        return (400, Reply::error("import.apply-1", refused).to_json());
    }
    let state = if through == 40 {
        "partly_applied"
    } else {
        "previewed"
    };
    let answer = json!({"batch": "IMP-000007", "kind": "parties", "state": state, "mapping_digest": "d1",
                        "total_rows": 40, "from": after + 1, "through": through, "more": through < 40,
                        "counts": counts, "rows": rows, "note": null});
    let key = seen
        .headers
        .get("idempotency-key")
        .map_or("", String::as_str);
    (200, Reply::result("c-1", answer).with_key(key).to_json())
}

/// `tql import apply --batch <batch>` asks page after page, adds up the counts, and answers once with the rows not
/// applied; a dry run is refused by `tql` itself, as the preview is the dry run.
#[test]
fn imp_006_tql_import_apply_pages_and_adds_up() {
    let fake = Fake::serving(registry_with_apply(), applied_page_of_forty);
    let (out, _) = tql(
        &fake.url(),
        &["import", "apply", "--batch", "IMP-000007", "--key", "ap"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let answer = report(&out);
    assert_eq!(
        json!([answer["state"], answer["pages"], answer["counts"]]),
        json!(["partly_applied", 3, {"applied": 37, "failed": 1, "skipped": 1, "done": 1}])
    );
    assert_eq!(
        answer["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["row"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        vec![7, 11],
        "the rows not applied: every outcome but applied and done"
    );
    let sent = fake.requests();
    assert_eq!(sent.len(), 3);
    for (index, seen) in sent.iter().enumerate() {
        assert_eq!(seen.target, "/v1/commands/import.apply");
        assert_eq!(seen.headers["idempotency-key"], format!("ap:{}", index + 1));
    }
    // a dry run is not paged: it is the command itself, once, and the service's refusal is the answer (CLI-010)
    let (out, _) = tql(
        &fake.url(),
        &["import", "apply", "--batch", "IMP-000007", "--dry-run"],
    );
    assert_eq!(out.status.code(), Some(4), "{}", text(&out));
    let refused = envelope(&out);
    assert!(
        refused
            .error_body()
            .unwrap()
            .message
            .contains("the preview is the dry run"),
        "{}",
        text(&out)
    );
    assert!(refused.correlation_id().starts_with("import.apply-"));
    assert!(
        !refused.error_body().unwrap().message.starts_with("page "),
        "the service's own words, not a page of tql's: {}",
        text(&out)
    );
    let sent = fake.requests();
    assert_eq!(sent.len(), 4);
    assert!(sent[3].target.contains("dry_run=true"), "{:?}", sent[3]);
}

// ---- M7, task 9a: tql for the agent (written before the code) ----

/// This machine's own address on its network: not a loopback address, so to `tql`'s rule it is another machine.
fn outward_address() -> std::net::IpAddr {
    let probe = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
    probe.connect("192.0.2.1:9").unwrap();
    probe.local_addr().unwrap().ip()
}

#[test]
fn http_to_another_machine_is_refused_before_connecting() {
    let outward = outward_address();
    let listener = std::net::TcpListener::bind((outward, 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (out, _) = tql(&format!("http://{outward}:{port}"), &["status"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(4), "refused as invalid: {said}");
    assert!(
        said.contains("https://"),
        "the words name the https form: {said}"
    );
    assert!(
        listener.accept().is_err(),
        "no connection was made to {outward}:{port}"
    );
}

/// A certificate and its key, made by the test run.
struct Made {
    certificate: rcgen::Certificate,
    key: rcgen::KeyPair,
}

/// A certificate authority of the run's own, written as the file `SSL_CERT_FILE` names.
fn authority(folder: &std::path::Path, name: &str) -> (Made, String) {
    let key = rcgen::KeyPair::generate().unwrap();
    let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    params.distinguished_name.push(
        rcgen::DnType::CommonName,
        format!("tql test authority {name}"),
    );
    let certificate = params.self_signed(&key).unwrap();
    let file = folder.join(format!("{name}.pem"));
    std::fs::write(&file, certificate.pem()).unwrap();
    (Made { certificate, key }, file.display().to_string())
}

/// A server's certificate for these names, signed by `by`.
fn certificate_for(names: &[&str], by: &Made) -> Made {
    let key = rcgen::KeyPair::generate().unwrap();
    let params = rcgen::CertificateParams::new(
        names
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let certificate = params.signed_by(&key, &by.certificate, &by.key).unwrap();
    Made { certificate, key }
}

/// How a TLS front of the tests speaks: which versions, and which key exchanges.
fn front_config(
    made: &Made,
    versions: &[&'static rustls::SupportedProtocolVersion],
    groups: &[&'static dyn rustls::crypto::SupportedKxGroup],
) -> Arc<rustls::ServerConfig> {
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    if !groups.is_empty() {
        provider.kx_groups = groups.to_vec();
    }
    let key = rustls::pki_types::PrivatePkcs8KeyDer::from(made.key.serialize_der());
    Arc::new(
        rustls::ServerConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(versions)
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![made.certificate.der().clone()], key.into())
            .unwrap(),
    )
}

/// TLS in front of a fake service: each connection's request is read inside TLS, sent to the fake, and its answer
/// sent back. It counts the handshakes that finished.
struct TlsFront {
    port: u16,
    finished: Arc<AtomicUsize>,
}

impl TlsFront {
    fn start(config: Arc<rustls::ServerConfig>, behind: SocketAddr) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let finished = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&finished);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let config = Arc::clone(&config);
                let counted = Arc::clone(&counted);
                std::thread::spawn(move || {
                    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
                    let connection = rustls::ServerConnection::new(config).unwrap();
                    let mut tls = rustls::StreamOwned::new(connection, stream);
                    let mut request = Vec::new();
                    let mut byte = [0u8; 1];
                    while !request.ends_with(b"\r\n\r\n") {
                        match tls.read(&mut byte) {
                            Ok(1) => request.push(byte[0]),
                            _ => return,
                        }
                    }
                    counted.fetch_add(1, Ordering::SeqCst);
                    let head = String::from_utf8_lossy(&request).to_ascii_lowercase();
                    let length: usize = head
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .and_then(|n| n.trim().parse().ok())
                        .unwrap_or(0);
                    let mut body = vec![0; length];
                    if tls.read_exact(&mut body).is_err() {
                        return;
                    }
                    request.extend(body);
                    let mut fake = std::net::TcpStream::connect(behind).unwrap();
                    fake.write_all(&request).unwrap();
                    let mut answer = Vec::new();
                    fake.read_to_end(&mut answer).ok();
                    tls.write_all(&answer).ok();
                    tls.conn.send_close_notify();
                    tls.flush().ok();
                });
            }
        });
        Self { port, finished }
    }
}

/// A proxy of the tests': it answers `CONNECT`, writes down what was asked, and joins the tunnel to `to`.
struct Proxy {
    port: u16,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Proxy {
    fn start(to: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&asked);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                record.lock().unwrap().push(line.trim_end().to_string());
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).is_err() || header.trim_end().is_empty() {
                        break;
                    }
                }
                let mut client = stream;
                let Ok(server) = std::net::TcpStream::connect(("127.0.0.1", to)) else {
                    continue;
                };
                client
                    .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                    .ok();
                let (mut client_in, mut server_out) =
                    (client.try_clone().unwrap(), server.try_clone().unwrap());
                std::thread::spawn(move || {
                    std::io::copy(&mut client_in, &mut server_out).ok();
                });
                let mut server_in = server;
                std::thread::spawn(move || {
                    std::io::copy(&mut server_in, &mut client).ok();
                });
            }
        });
        Self { port, asked }
    }
}

/// The envelope's error, as `tql` printed it.
fn error_of(output: &Output) -> Value {
    serde_json::from_slice::<Value>(&output.stdout).unwrap_or(Value::Null)["error"].clone()
}

fn scratch(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("tql-9a-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

const CREDENTIAL: &str = "tqk1_0123456789abcdef0123456789abcdef_test";
const TLS13: &[&rustls::SupportedProtocolVersion] = &[&rustls::version::TLS13];

#[test]
fn over_https_a_service_this_machine_trusts_answers() {
    let folder = scratch("trusted");
    let (ca, ca_file) = authority(&folder, "ca");
    let fake = Fake::start(balances);
    let front = TlsFront::start(
        front_config(&certificate_for(&["localhost"], &ca), TLS13, &[]),
        fake.address,
    );
    let url = format!("https://localhost:{}", front.port);
    let (out, _) = tql_with(
        &url,
        &["balance", "list"],
        &[
            ("LEDGER_CREDENTIAL", CREDENTIAL),
            ("SSL_CERT_FILE", &ca_file),
        ],
    );
    assert_eq!(out.status.code(), Some(0), "it answers: {}", text(&out));
    assert_eq!(fake.requests().len(), 1, "the read reached the service");
    std::fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_certificate_this_machine_does_not_trust_stops_before_anything_is_sent() {
    let folder = scratch("untrusted");
    let (ca, _) = authority(&folder, "ca");
    let (_, other_file) = authority(&folder, "other");
    let fake = Fake::start(balances);
    let front = TlsFront::start(
        front_config(&certificate_for(&["localhost"], &ca), TLS13, &[]),
        fake.address,
    );
    let url = format!("https://localhost:{}", front.port);
    let (out, _) = tql_with(
        &url,
        &["balance", "list"],
        &[
            ("LEDGER_CREDENTIAL", CREDENTIAL),
            ("SSL_CERT_FILE", &other_file),
        ],
    );
    let error = error_of(&out);
    let said = error["message"].as_str().unwrap_or_default().to_string();
    assert_ne!(out.status.code(), Some(0), "it stops: {}", text(&out));
    assert!(said.contains(&url), "the words name the address: {said}");
    assert!(said.contains("trusted"), "the words say why: {said}");
    assert!(
        said.contains("SSL_CERT_FILE"),
        "the words name the machine's store: {said}"
    );
    assert_eq!(
        error["retry"],
        json!(false),
        "it is not worth sending again"
    );
    assert_eq!(
        front.finished.load(Ordering::SeqCst),
        0,
        "no request was sent inside TLS"
    );
    assert_eq!(
        fake.asked.load(Ordering::SeqCst),
        0,
        "nothing reached the service"
    );
    std::fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_certificate_for_another_name_stops_before_anything_is_sent() {
    let folder = scratch("other-name");
    let (ca, ca_file) = authority(&folder, "ca");
    let fake = Fake::start(balances);
    let front = TlsFront::start(
        front_config(&certificate_for(&["ledger.example.com"], &ca), TLS13, &[]),
        fake.address,
    );
    let url = format!("https://localhost:{}", front.port);
    let (out, _) = tql_with(
        &url,
        &["balance", "list"],
        &[
            ("LEDGER_CREDENTIAL", CREDENTIAL),
            ("SSL_CERT_FILE", &ca_file),
        ],
    );
    let error = error_of(&out);
    let said = error["message"].as_str().unwrap_or_default().to_string();
    assert_ne!(out.status.code(), Some(0), "it stops: {}", text(&out));
    assert!(said.contains(&url), "the words name the address: {said}");
    assert!(said.contains("trusted"), "the words say why: {said}");
    assert_eq!(
        error["retry"],
        json!(false),
        "it is not worth sending again"
    );
    assert_eq!(
        front.finished.load(Ordering::SeqCst),
        0,
        "no request was sent inside TLS"
    );
    std::fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_service_that_speaks_tls_1_2_only_is_refused_at_the_handshake() {
    let folder = scratch("tls12");
    let (ca, ca_file) = authority(&folder, "ca");
    let fake = Fake::start(balances);
    let front = TlsFront::start(
        front_config(
            &certificate_for(&["localhost"], &ca),
            &[&rustls::version::TLS12],
            &[],
        ),
        fake.address,
    );
    let url = format!("https://localhost:{}", front.port);
    let (out, _) = tql_with(
        &url,
        &["balance", "list"],
        &[
            ("LEDGER_CREDENTIAL", CREDENTIAL),
            ("SSL_CERT_FILE", &ca_file),
        ],
    );
    assert_ne!(out.status.code(), Some(0), "it stops: {}", text(&out));
    assert_eq!(
        front.finished.load(Ordering::SeqCst),
        0,
        "no request was sent inside TLS"
    );
    assert_eq!(
        fake.asked.load(Ordering::SeqCst),
        0,
        "nothing reached the service"
    );
    std::fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_service_with_the_hybrid_key_exchange_only_answers() {
    let folder = scratch("hybrid");
    let (ca, ca_file) = authority(&folder, "ca");
    let fake = Fake::start(balances);
    let front = TlsFront::start(
        front_config(
            &certificate_for(&["localhost"], &ca),
            TLS13,
            &[rustls::crypto::aws_lc_rs::kx_group::X25519MLKEM768],
        ),
        fake.address,
    );
    let url = format!("https://localhost:{}", front.port);
    let (out, _) = tql_with(
        &url,
        &["balance", "list"],
        &[
            ("LEDGER_CREDENTIAL", CREDENTIAL),
            ("SSL_CERT_FILE", &ca_file),
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "tql offers X25519MLKEM768: {}",
        text(&out)
    );
    std::fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_gateway_with_x25519_only_answers() {
    let folder = scratch("x25519");
    let (ca, ca_file) = authority(&folder, "ca");
    let fake = Fake::start(balances);
    let front = TlsFront::start(
        front_config(
            &certificate_for(&["localhost"], &ca),
            TLS13,
            &[rustls::crypto::aws_lc_rs::kx_group::X25519],
        ),
        fake.address,
    );
    let url = format!("https://localhost:{}", front.port);
    let (out, _) = tql_with(
        &url,
        &["balance", "list"],
        &[
            ("LEDGER_CREDENTIAL", CREDENTIAL),
            ("SSL_CERT_FILE", &ca_file),
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "tql offers X25519 second: {}",
        text(&out)
    );
    std::fs::remove_dir_all(&folder).ok();
}

#[test]
fn through_a_proxy_the_tunnel_is_asked_for_the_ledgers_name() {
    let folder = scratch("proxy");
    let (ca, ca_file) = authority(&folder, "ca");
    let fake = Fake::start(balances);
    let front = TlsFront::start(
        front_config(&certificate_for(&["ledger.test"], &ca), TLS13, &[]),
        fake.address,
    );
    let proxy = Proxy::start(front.port);
    let url = format!("https://ledger.test:{}", front.port);
    let proxy_url = format!("http://127.0.0.1:{}", proxy.port);
    let (out, _) = tql_with(
        &url,
        &["balance", "list"],
        &[
            ("LEDGER_CREDENTIAL", CREDENTIAL),
            ("SSL_CERT_FILE", &ca_file),
            ("HTTPS_PROXY", &proxy_url),
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "it answers through the proxy: {}",
        text(&out)
    );
    let asked = proxy.asked.lock().unwrap().clone();
    assert!(
        asked
            .iter()
            .all(|line| line.starts_with(&format!("CONNECT ledger.test:{} ", front.port))),
        "every request went through a tunnel to the ledger's name: {asked:?}"
    );
    assert!(!asked.is_empty(), "the proxy was used");
    std::fs::remove_dir_all(&folder).ok();
}

#[test]
fn an_authoritys_own_certificate_used_as_the_services_is_named_as_such() {
    // found on trying `tql` against a certificate made by `openssl req -x509`, which marks it as an authority's
    let folder = scratch("authority-as-server");
    let (ca, ca_file) = authority(&folder, "ca");
    let fake = Fake::start(balances);
    let front = TlsFront::start(front_config(&ca, TLS13, &[]), fake.address);
    let url = format!("https://localhost:{}", front.port);
    let (out, _) = tql_with(
        &url,
        &["balance", "list"],
        &[
            ("LEDGER_CREDENTIAL", CREDENTIAL),
            ("SSL_CERT_FILE", &ca_file),
        ],
    );
    let said = error_of(&out)["message"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(
        said.contains("not trusted"),
        "it stops as not trusted: {said}"
    );
    assert!(
        said.contains("an authority's own"),
        "the words say what is wrong with it: {said}"
    );
    assert!(!said.contains("OtherError"), "no internal names: {said}");
    std::fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_machine_that_trusts_no_authority_is_told_so() {
    // found by M7, task 10a: an empty store gave the words of a failed handshake, not of trust
    let folder = scratch("no-authority");
    let (ca, _) = authority(&folder, "ca");
    let empty = folder.join("empty.pem");
    std::fs::write(&empty, "").unwrap();
    let fake = Fake::start(balances);
    let front = TlsFront::start(
        front_config(&certificate_for(&["localhost"], &ca), TLS13, &[]),
        fake.address,
    );
    let url = format!("https://localhost:{}", front.port);
    let (out, _) = tql_with(
        &url,
        &["balance", "list"],
        &[
            ("LEDGER_CREDENTIAL", CREDENTIAL),
            ("SSL_CERT_FILE", &empty.display().to_string()),
        ],
    );
    let error = error_of(&out);
    let said = error["message"].as_str().unwrap_or_default().to_string();
    assert!(said.contains("not trusted"), "the words say why: {said}");
    assert!(
        said.contains("SSL_CERT_FILE"),
        "the words name the machine's store: {said}"
    );
    assert_eq!(
        error["retry"],
        json!(false),
        "it is not worth sending again"
    );
    assert_eq!(
        front.finished.load(Ordering::SeqCst),
        0,
        "no request was sent inside TLS"
    );
    std::fs::remove_dir_all(&folder).ok();
}
