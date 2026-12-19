//! GAT-014, a crash in the middle (milestone M4, task 7), through the real service. Built only with the feature
//! `fault-points`: `cargo test -p ledgerd --features fault-points --test crash`. Written before the code, from
//! `docs/design/m4-gate-tql.md`, section 6.4 ("Task 7 in detail").
//!
//! As this test uses it:
//!   `ledgerd serve` built with the feature reads `LEDGER_FAULT_POINT`. With `before-event`, a command's work is done
//!   inside its transaction and then the process aborts before the event is written: the database undoes the
//!   transaction. Started again without the point, the same key commits once.
#![cfg(feature = "fault-points")]

mod support;

use ledger_api::Reply;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::Duration;

struct Service {
    child: Child,
    address: SocketAddr,
    credential: String,
    /// The only pipe to the service's input: it stops when this test process ends, however it ends (M5, task 1).
    _input: ChildStdin,
}

impl Service {
    async fn start(db: &TestDb, fault: Option<&str>) -> Self {
        // the command of every test service (the jobs of every tick only: M6, the correction of 7 December 2026)
        let mut command = support::service_command(db);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(point) = fault {
            command.env("LEDGER_FAULT_POINT", point);
        }
        let mut child = command.spawn().expect("ledgerd starts");
        let input = child.stdin.take().unwrap();
        let mut first = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut first)
            .unwrap();
        let address = first
            .trim()
            .strip_prefix("listening on ")
            .unwrap_or_else(|| panic!("the first line names the address: {first:?}"))
            .parse()
            .unwrap();
        let credential = db.credential("owner").await;
        Self {
            child,
            address,
            credential,
            _input: input,
        }
    }

    /// POST a command under a key: the status and the body as text (status 0 when the connection ends unanswered).
    fn post(&self, name: &str, key: &str, inputs: Value) -> (u16, String) {
        let body = json!({ "inputs": inputs }).to_string();
        let mut stream = TcpStream::connect_timeout(&self.address, Duration::from_secs(5)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let request = format!(
            "POST /v1/commands/{name} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nContent-Type: application/json\r\n\
             Idempotency-Key: {key}\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\n\r\n{body}",
            self.address,
            self.credential,
            body.len()
        );
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        let answer = String::from_utf8_lossy(&answer).into_owned();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
        let status = head
            .split(' ')
            .nth(1)
            .and_then(|c| c.parse().ok())
            .unwrap_or(0);
        (status, body.to_string())
    }

    /// Wait for the process to end by itself; its exit code (None when a signal ended it).
    fn ended(&mut self) -> Option<Option<i32>> {
        for _ in 0..100 {
            if let Some(status) = self.child.try_wait().unwrap() {
                return Some(status.code());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    }

    fn stop(mut self) {
        Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status()
            .unwrap();
        if self.ended().is_none() {
            self.child.kill().ok();
        }
    }
}

fn cash(minor: i64) -> Value {
    json!({"kind": "money", "lines": [
        {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
    ]})
}

async fn written(db: &TestDb, key: &str) -> (i64, i64) {
    let events: i64 =
        sqlx::query_scalar("select count(*) from kernel.event where idempotency_key = $1")
            .bind(key)
            .fetch_one(&db.owner)
            .await
            .unwrap();
    let cash: i64 = sqlx::query_scalar(
        "select coalesce(sum(b.amount_posted_minor), 0)::bigint from kernel.balance b \
           join kernel.account a on a.business_id = b.business_id and a.id = b.account_id where a.code = 'CASH'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    (events, cash)
}

#[tokio::test]
async fn gat_014_the_service_dies_in_the_middle_nothing_is_half_written_and_the_key_commits_once() {
    let db = support::fresh().await;
    sqlx::query("insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore')")
        .execute(&db.owner)
        .await
        .unwrap();
    sqlx::query(
        "insert into foundation.actor (business_id, code, kind) select id, 'owner', 'person' from foundation.business",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    // the accounts, by a service without the point
    let plain = Service::start(&db, None).await;
    for code in ["CASH", "SALES"] {
        let (status, body) = plain.post(
            "account.add",
            code,
            json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}),
        );
        assert_eq!(status, 200, "{body}");
    }
    plain.stop();

    // the service dies after the journal's work, before its event
    let mut dying = Service::start(&db, Some("before-event")).await;
    let (status, body) = dying.post("journal.post", "j1", cash(1_000));
    assert_eq!(status, 0, "no answer comes: {body}");
    let ended = dying.ended().expect("the service is gone");
    assert_ne!(ended, Some(0), "it did not stop cleanly");
    assert_eq!(written(&db, "j1").await, (0, 0), "nothing half-written");

    // started again, the same key commits once
    let again = Service::start(&db, None).await;
    let (status, body) = again.post("journal.post", "j1", cash(1_000));
    assert_eq!(status, 200, "{body}");
    assert_eq!(written(&db, "j1").await, (1, 1_000));
    let (status, body) = again.post("journal.post", "j1", cash(1_000));
    assert_eq!(status, 200, "{body}");
    assert!(
        Reply::from_json(&body).unwrap().is_replayed(),
        "the second is the stored answer"
    );
    assert_eq!(written(&db, "j1").await, (1, 1_000), "once");
    again.stop();
}
