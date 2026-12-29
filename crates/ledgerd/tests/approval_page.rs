//! The approval page, through the real service (milestone M7, task 10b; decision 0014, item 2). Written before the
//! code, from `docs/design/m7-shared-services.md`, "Task 10b in detail", and the case file's section 8.
//!
//! Part 2, the page (APR-005 to APR-012): a person signs in with their name and a code, sees the request in plain
//! words if they are among those it names, and decides it through the gate, as `tql approval approve` does.
//!
//! Part 1, enrolment (APR-001 to APR-004): `signin.enrol` gives a one-time link; the page shows the secret once, as a
//! QR code and as text; a code from it confirms the enrolment; `signin.revoke` ends it. The codes are made here by
//! `ledger_control::signin::Totp`, from the secret the page shows, as the person's app would make them.

use ledger_control::signin::Totp;
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod support;
use support::{Service, service_command};

const KEY: &str = "4f1c2a9d7e3b5c6a8d9e0f1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e";

/// What a page says. A test that fails prints it, and its output is kept as evidence: a key on it is never printed.
#[derive(Clone, PartialEq, Eq)]
struct Said(String);

impl std::ops::Deref for Said {
    type Target = String;

    fn deref(&self) -> &String {
        &self.0
    }
}

impl std::fmt::Display for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut parts = self.0.split("tqk1_");
        f.write_str(parts.next().unwrap_or_default())?;
        for part in parts {
            let rest = part.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
            write!(f, "(a key){rest}")?;
        }
        Ok(())
    }
}

impl std::fmt::Debug for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self}")
    }
}

/// An answer of the service: its status, its headers (names in lower case) and its body.
struct Answer {
    status: u16,
    headers: HashMap<String, String>,
    text: Said,
}

#[test]
fn a_page_that_is_printed_keeps_its_key() {
    let page = Said("Your key: <code>tqk1_0a1b_2c3d</code>, once".into());
    assert_eq!(format!("{page}"), "Your key: <code>(a key)</code>, once");
    assert_eq!(format!("{page:?}"), format!("{page}"));
    assert!(page.contains("tqk1_0a1b"), "the test itself reads it");
}

fn http(service: &Service, method: &str, path: &str, form: Option<&str>) -> Answer {
    let address = service.url.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let body = form.unwrap_or_default();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n");
    if form.is_some() {
        head.push_str("Content-Type: application/x-www-form-urlencoded\r\n");
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body.as_bytes()).unwrap();
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    let answer = String::from_utf8_lossy(&answer).into_owned();
    let (head, text) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    Answer {
        status,
        headers,
        text: Said(text.to_string()),
    }
}

/// What every answer of the page holds, whatever it says (the case file, section 8): no script, nothing from
/// elsewhere, no frames, nothing cached, no referrer to another site.
fn assert_a_page(answer: &Answer, what: &str) {
    let header = |name: &str| answer.headers.get(name).cloned().unwrap_or_default();
    assert!(
        header("content-type").starts_with("text/html; charset=utf-8"),
        "{what}: {:?}",
        answer.headers
    );
    let policy = header("content-security-policy");
    for part in [
        "default-src 'none'",
        "frame-ancestors 'none'",
        "form-action 'self'",
        "base-uri 'none'",
    ] {
        assert!(
            policy.contains(part),
            "{what}: the policy lacks {part}: {policy}"
        );
    }
    assert!(
        !policy.contains("unsafe-inline") && !policy.contains("http"),
        "{what}: {policy}"
    );
    assert_eq!(header("cache-control"), "no-store", "{what}");
    assert_eq!(header("referrer-policy"), "same-origin", "{what}");
    assert_eq!(header("x-content-type-options"), "nosniff", "{what}");
    let lower = answer.text.to_ascii_lowercase();
    assert!(
        !lower.contains("<script") && !lower.contains("<iframe"),
        "{what}: {}",
        answer.text
    );
    assert!(
        !lower.contains("src=\"http") && !lower.contains("href=\"http"),
        "{what}: nothing from elsewhere"
    );
}

fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{name} is not built: run the whole check first"
    );
    path
}

fn tql(service: &Service, credential: &str, arguments: &[&str]) -> (i32, Value, String) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_str(&text).unwrap_or(Value::Null),
        text,
    )
}

fn key_file(folder: &Path, text: &str) -> PathBuf {
    let path = folder.join("page.key");
    std::fs::write(&path, text).unwrap();
    path
}

/// A business with the owner, the manager `mei`, her agent `mei-agent` and a disabled person `lee`; the service has a
/// key for the page unless `with_key` is false.
async fn business(with_key: bool) -> (TestDb, Service, String, tempfile_dir::Dir) {
    business_at(with_key, None).await
}

/// The same, with the ledger's https address set (`LEDGER_PUBLIC_URL`, task 10b, part 3), or not.
async fn business_at(
    with_key: bool,
    public: Option<&str>,
) -> (TestDb, Service, String, tempfile_dir::Dir) {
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
    let folder = tempfile_dir::Dir::new();
    let mut command = service_command(&db);
    if with_key {
        command.env(
            "LEDGER_PAGE_KEY_FILE",
            key_file(folder.path(), &format!("{KEY}\n")),
        );
    }
    if let Some(public) = public {
        command.env("LEDGER_PUBLIC_URL", public);
    }
    let service = Service::start_from(command, Stdio::null());
    let owner = db.credential("owner").await;
    for (step, arguments) in [
        &[
            "actor", "add", "--code", "mei", "--kind", "person", "--key", "a1",
        ][..],
        &[
            "actor",
            "add",
            "--code",
            "mei-agent",
            "--kind",
            "agent",
            "--for",
            "mei",
            "--key",
            "a2",
        ],
        &[
            "actor", "add", "--code", "lee", "--kind", "person", "--key", "a3",
        ],
        &["actor", "disable", "--actor", "lee", "--key", "a4"],
    ]
    .iter()
    .enumerate()
    {
        let (code, _, text) = tql(&service, &owner, arguments);
        assert_eq!(code, 0, "set-up step {step}: {text}");
    }
    (db, service, owner, folder)
}

/// A small folder of the test's own, removed when it ends.
mod tempfile_dir {
    pub struct Dir(std::path::PathBuf);
    impl Dir {
        pub fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "approval-page-{}-{}",
                std::process::id(),
                super::now_nanos()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        pub fn path(&self) -> &std::path::Path {
            &self.0
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// An enrolment link for `actor`, by the owner: its path on the page.
fn enrol(service: &Service, owner: &str, actor: &str, key: &str) -> String {
    let (code, reply, text) = tql(
        service,
        owner,
        &["signin", "enrol", "--actor", actor, "--key", key],
    );
    assert_eq!(code, 0, "signin enrol {actor}: {text}");
    // the whole link when the ledger knows its address (part 3), its path otherwise: the test asks by the path
    let whole = reply["result"]["link"].as_str().unwrap_or_default();
    let link = whole[whole.find("/approve/enrol/").unwrap_or(0)..].to_string();
    let token = link.strip_prefix("/approve/enrol/").unwrap_or_default();
    assert!(
        token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()),
        "the link is the page's path with a token of 256 bits: {text}"
    );
    link
}

/// The secret a page shows, read from the app's link on it, as bytes.
fn secret_on(page: &str) -> Vec<u8> {
    let start = page.find("secret=").expect("the app's link on the page") + "secret=".len();
    let text: String = page[start..]
        .chars()
        .take_while(|c| c.is_ascii_uppercase() || ('2'..='7').contains(c))
        .collect();
    from_base32(&text)
}

fn from_base32(text: &str) -> Vec<u8> {
    let (mut buffer, mut bits, mut bytes) = (0_u32, 0_u32, Vec::new());
    for c in text.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'2'..=b'7' => c - b'2' + 26,
            _ => panic!("not base32: {text}"),
        };
        buffer = (buffer << 5) | u32::from(value);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
        }
    }
    bytes
}

fn right_code(seed: &[u8]) -> String {
    Totp::DEFAULT.code(seed, Totp::DEFAULT.step(unix_now()))
}

fn wrong_code(seed: &[u8]) -> String {
    let right = right_code(seed);
    let digit = (right.as_bytes()[0] - b'0' + 1) % 10;
    format!("{digit}{}", &right[1..])
}

/// The last event of the record, with its command, actor and inputs.
fn last_event(service: &Service, owner: &str) -> Value {
    let (code, reply, text) = tql(
        service,
        owner,
        &[
            "event",
            "list",
            "--limit",
            "1000",
            "--fields",
            "seq,command,actor,inputs",
        ],
    );
    assert_eq!(code, 0, "event list: {text}");
    reply["result"]["events"]
        .as_array()
        .and_then(|rows| rows.last())
        .cloned()
        .unwrap_or_default()
}

async fn count(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&db.owner).await.unwrap()
}

fn enrolled(service: &Service, owner: &str) -> Vec<Value> {
    let (code, reply, text) = tql(service, owner, &["signin", "list"]);
    assert_eq!(code, 0, "signin list: {text}");
    reply["result"]["rows"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

#[tokio::test]
async fn an_enrolment_link_works_once_for_24_hours() {
    // APR-001
    let (db, service, owner, _folder) = business(true).await;
    let link = enrol(&service, &owner, "mei", "e1");
    let event = last_event(&service, &owner);
    assert_eq!(event["command"], "signin.enrol", "{event}");
    assert!(
        !event
            .to_string()
            .contains(link.trim_start_matches("/approve/enrol/")),
        "the event keeps no token: {event}"
    );
    // in seconds: an interval printed as hours of the day would read 23:59 for ten days less a minute too (found by
    // the break "a link lasts ten days")
    let expires: f64 = sqlx::query_scalar(
        "select extract(epoch from expires_at - clock_timestamp())::float8 from foundation.sign_in_link",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(
        (86_340.0..=86_400.0).contains(&expires),
        "valid for 24 hours: {expires} seconds left"
    );

    let first = http(&service, "GET", &link, None);
    assert_a_page(&first, "the link opened");
    assert_eq!(first.status, 200, "{}", first.text);
    let seed = secret_on(&first.text);
    assert_eq!(seed.len(), 20, "a secret of SHA-1's length");
    assert!(
        first
            .text
            .contains("otpauth://totp/Bugis%20Shoes:mei?secret="),
        "the app's link: {}",
        first.text
    );
    assert!(
        first.text.contains("<svg"),
        "the QR code, drawn in the page"
    );

    let again = http(&service, "GET", &link, None);
    assert_a_page(&again, "the link opened again");
    assert_eq!(again.status, 410, "{}", again.text);
    assert!(again.text.contains("already opened"), "{}", again.text);
    assert!(!again.text.contains("secret="), "no secret the second time");

    let late = enrol(&service, &owner, "mei", "e2");
    sqlx::query("update foundation.sign_in_link set expires_at = clock_timestamp() - interval '1 second' where opened_at is null")
        .execute(&db.owner)
        .await
        .unwrap();
    let expired = http(&service, "GET", &late, None);
    assert_a_page(&expired, "a link past its 24 hours");
    assert_eq!(expired.status, 410, "{}", expired.text);
    assert!(expired.text.contains("expired"), "{}", expired.text);
    assert!(!expired.text.contains("secret="));

    // a link opened but not confirmed within its 24 hours confirms nothing
    let opened_late = enrol(&service, &owner, "mei", "e3");
    let shown = secret_on(&http(&service, "GET", &opened_late, None).text);
    sqlx::query(
        "update foundation.sign_in_link set expires_at = clock_timestamp() - interval '1 second' \
          where confirmed_event_id is null",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let too_late = http(
        &service,
        "POST",
        &opened_late,
        Some(&format!("code={}", right_code(&shown))),
    );
    assert_a_page(&too_late, "a code after the link's 24 hours");
    assert_eq!(too_late.status, 410, "{}", too_late.text);
    assert!(too_late.text.contains("expired"), "{}", too_late.text);
    assert!(enrolled(&service, &owner).is_empty(), "nothing enrolled");

    let unknown = http(
        &service,
        "GET",
        &format!("/approve/enrol/{}", "0".repeat(64)),
        None,
    );
    assert_eq!(unknown.status, 404, "{}", unknown.text);
    assert!(!unknown.text.contains("secret="));
}

#[tokio::test]
async fn an_agent_a_job_and_a_disabled_person_cannot_be_enrolled() {
    // APR-002
    let (db, service, owner, _folder) = business(true).await;
    for (actor, words) in [
        ("mei-agent", "only a person"),
        ("job", "only a person"),
        ("lee", "not active"),
        ("nobody", "there is no actor"),
    ] {
        let (code, reply, text) = tql(
            &service,
            &owner,
            &[
                "signin",
                "enrol",
                "--actor",
                actor,
                "--key",
                &format!("x-{actor}"),
            ],
        );
        assert_eq!(code, 4, "{actor}: {text}");
        let message = reply["error"]["message"].as_str().unwrap_or_default();
        assert!(message.contains(words), "{actor}: {message}");
        assert!(reply["result"]["link"].is_null(), "{actor}: no link");
    }
    assert_eq!(
        count(&db, "select count(*) from foundation.sign_in_link").await,
        0
    );
    // and the agent cannot enrol anyone, itself included: enrolment is a matter of access
    let agent = db.credential("mei-agent").await;
    let (code, _, text) = tql(
        &service,
        &agent,
        &["signin", "enrol", "--actor", "mei", "--key", "x-agent"],
    );
    assert_eq!(code, 5, "{text}");
}

#[tokio::test]
async fn an_enrolment_counts_once_a_code_confirms_it() {
    // APR-003
    let (db, service, owner, _folder) = business(true).await;
    let link = enrol(&service, &owner, "mei", "e1");
    let page = http(&service, "GET", &link, None);
    let seed = secret_on(&page.text);
    let base32_secret: String = {
        let start = page.text.find("secret=").unwrap() + 7;
        page.text[start..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect()
    };

    let wrong = http(
        &service,
        "POST",
        &link,
        Some(&format!("code={}", wrong_code(&seed))),
    );
    assert_a_page(&wrong, "a wrong code");
    assert_eq!(wrong.status, 400, "{}", wrong.text);
    assert!(wrong.text.contains("not right"), "{}", wrong.text);
    assert!(
        enrolled(&service, &owner).is_empty(),
        "not enrolled on a wrong code"
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from control.access_log where what = 'sign-in-code-failed'"
        )
        .await,
        1,
        "a wrong code is in the access log"
    );

    let right = http(
        &service,
        "POST",
        &link,
        Some(&format!("code={}", right_code(&seed))),
    );
    assert_a_page(&right, "the right code");
    assert_eq!(right.status, 200, "{}", right.text);
    assert!(right.text.contains("enrolled"), "{}", right.text);

    let rows = enrolled(&service, &owner);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["actor"], "mei");
    assert_eq!(rows[0]["hash_alg"], "sha1");
    let (_, listed, listed_text) = tql(&service, &owner, &["signin", "list"]);
    assert!(
        !listed_text.contains(&base32_secret),
        "never the secret: {listed}"
    );
    assert!(
        !listed_text.contains("sealed") && !listed_text.contains("digest"),
        "{listed}"
    );
    for row in listed["result"]["rows"].as_array().into_iter().flatten() {
        let fields: Vec<&String> = row
            .as_object()
            .map(|o| o.keys().collect())
            .unwrap_or_default();
        for field in &fields {
            assert!(
                [
                    "actor",
                    "hash_alg",
                    "digits",
                    "period",
                    "enrolled_at",
                    "locked_until"
                ]
                .contains(&field.as_str()),
                "signin.list gives {field}: {row}"
            );
        }
    }

    let event = last_event(&service, &owner);
    assert_eq!(event["command"], "signin.confirm", "{event}");
    assert_eq!(
        event["actor"], "mei",
        "the person confirms, through the page"
    );
    let kept = event["inputs"].to_string();
    assert!(
        !kept.contains(link.trim_start_matches("/approve/enrol/")) && !kept.contains("code"),
        "{kept}"
    );
    let names: Vec<&String> = event["inputs"]
        .as_object()
        .map(|o| o.keys().collect())
        .unwrap_or_default();
    assert_eq!(names, ["link"], "the event keeps the link only: {event}");

    // the same link again: used
    let replay = http(
        &service,
        "POST",
        &link,
        Some(&format!("code={}", right_code(&seed))),
    );
    assert_eq!(replay.status, 410, "{}", replay.text);

    // confirmation is the page's only: no command of the API confirms
    let (code, _, text) = tql(&service, &owner, &["describe", "signin.confirm"]);
    assert_ne!(
        code, 0,
        "signin.confirm is not a command of the API: {text}"
    );

    // a second enrolment replaces the first only when it is confirmed
    let sealed = || async {
        sqlx::query_scalar::<_, Vec<u8>>("select secret_sealed from foundation.sign_in_code")
            .fetch_one(&db.owner)
            .await
            .unwrap()
    };
    let before = sealed().await;
    let second = enrol(&service, &owner, "mei", "e2");
    let opened = http(&service, "GET", &second, None);
    let new_seed = secret_on(&opened.text);
    assert_ne!(new_seed, seed);
    assert_eq!(
        sealed().await,
        before,
        "opened, not yet confirmed: the first still stands"
    );
    // the next step, so that the code is not the one already used
    let next = Totp::DEFAULT.code(&new_seed, Totp::DEFAULT.step(unix_now()));
    let confirmed = http(&service, "POST", &second, Some(&format!("code={next}")));
    assert_eq!(confirmed.status, 200, "{}", confirmed.text);
    assert_ne!(
        sealed().await,
        before,
        "confirmed: the second replaces the first"
    );
    assert_eq!(enrolled(&service, &owner).len(), 1);
}

#[tokio::test]
async fn a_revoked_enrolment_stops_at_once() {
    // APR-004
    let (db, service, owner, _folder) = business(true).await;
    let link = enrol(&service, &owner, "mei", "e1");
    let seed = secret_on(&http(&service, "GET", &link, None).text);
    let done = http(
        &service,
        "POST",
        &link,
        Some(&format!("code={}", right_code(&seed))),
    );
    assert_eq!(done.status, 200, "{}", done.text);
    let open_link = enrol(&service, &owner, "mei", "e2");

    let (code, _, text) = tql(
        &service,
        &owner,
        &["signin", "revoke", "--actor", "mei", "--key", "r1"],
    );
    assert_eq!(code, 0, "{text}");
    assert!(enrolled(&service, &owner).is_empty());
    assert_eq!(
        count(&db, "select count(*) from foundation.sign_in_code").await,
        0
    );
    let after = http(&service, "GET", &open_link, None);
    assert_eq!(
        after.status, 410,
        "an open link stops with the revocation: {}",
        after.text
    );
    assert!(!after.text.contains("secret="));

    let (code, reply, text) = tql(
        &service,
        &owner,
        &["signin", "revoke", "--actor", "mei", "--key", "r2"],
    );
    assert_eq!(code, 0, "revoking again changes nothing: {text}");
    assert_eq!(reply["result"]["revoked"], false, "{reply}");
}

#[tokio::test]
async fn without_a_key_no_one_is_enrolled() {
    let (_db, service, owner, _folder) = business(false).await;
    let (code, reply, text) = tql(
        &service,
        &owner,
        &["signin", "enrol", "--actor", "mei", "--key", "e1"],
    );
    assert_eq!(code, 4, "{text}");
    assert!(
        reply["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("LEDGER_PAGE_KEY_FILE"),
        "{text}"
    );
    let page = http(
        &service,
        "GET",
        &format!("/approve/enrol/{}", "0".repeat(64)),
        None,
    );
    assert_eq!(page.status, 503, "{}", page.text);
    assert_a_page(&page, "no key");
}

#[tokio::test]
async fn a_key_file_not_of_64_hexadecimal_digits_stops_the_service() {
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
    assert_eq!(
        init.status.code(),
        Some(0),
        "the business first, so that the key is all that is wrong"
    );
    let folder = tempfile_dir::Dir::new();
    for text in ["", "abc\n", &format!("{KEY}{KEY}\n")] {
        let out = service_command(&db)
            .env("LEDGER_PAGE_KEY_FILE", key_file(folder.path(), text))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_ne!(out.status.code(), Some(0), "{text:?}");
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(
            said.contains("LEDGER_PAGE_KEY_FILE") && said.contains("64 hexadecimal"),
            "{said}"
        );
        assert!(!said.contains(KEY), "the key is never written out");
    }
    let missing = service_command(&db)
        .env("LEDGER_PAGE_KEY_FILE", folder.path().join("no-such-file"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_ne!(missing.status.code(), Some(0));
}

#[tokio::test]
async fn the_database_keeps_its_own_guards() {
    // level 1, past the page: the service role reaches the tables only through their functions, a link is opened once
    // and not after its 24 hours, whoever asks
    let (db, service, owner, _folder) = business(true).await;
    for table in ["foundation.sign_in_code", "foundation.sign_in_link"] {
        let read = sqlx::query(sqlx::AssertSqlSafe(format!("select count(*) from {table}")))
            .fetch_one(&db.app)
            .await;
        let problem = read.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(problem.contains("permission denied"), "{table}: {problem}");
    }
    let link = enrol(&service, &owner, "mei", "e1");
    let token = link.trim_start_matches("/approve/enrol/").to_string();
    let business: String = sqlx::query_scalar("select id::text from foundation.business")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let open = |token: String| {
        let (app, business) = (db.app.clone(), business.clone());
        async move {
            let mut tx = app.begin().await.unwrap();
            sqlx::query("select set_config('ledger.business_id', $1, true)")
                .bind(&business)
                .execute(&mut *tx)
                .await
                .unwrap();
            let status: String = sqlx::query_scalar(
                "select status from foundation.open_enrolment($1, '\\x00'::bytea, 'aes-256-gcm', 'k', 'sha1')",
            )
            .bind(ledger_control::signin::token_digest(&token))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
            tx.commit().await.unwrap();
            status
        }
    };
    assert_eq!(open(token.clone()).await, "open");
    assert_eq!(open(token.clone()).await, "opened", "once, whoever asks");
    let late = enrol(&service, &owner, "mei", "e2");
    sqlx::query(
        "update foundation.sign_in_link set expires_at = clock_timestamp() - interval '1 second' \
          where opened_at is null",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        open(late.trim_start_matches("/approve/enrol/").to_string()).await,
        "expired"
    );
    assert_eq!(open("0".repeat(64)).await, "unknown");
}

// Part 2, the page (APR-005 to APR-012): sign in with a code, see the request, decide it through the gate.

/// An answer with extra request headers (a cookie, an Origin).
fn http_with(
    service: &Service,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    form: Option<&str>,
) -> Answer {
    let address = service.url.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let body = form.unwrap_or_default();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if form.is_some() {
        head.push_str("Content-Type: application/x-www-form-urlencoded\r\n");
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body.as_bytes()).unwrap();
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    let answer = String::from_utf8_lossy(&answer).into_owned();
    let (head, text) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|l| l.split(' ').nth(1))
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    Answer {
        status,
        headers,
        text: Said(text.to_string()),
    }
}

/// A shop whose manager's agent asked for three pairs: APR-000001 waits for a person (the owner may decide it).
/// The owner and `mei` are enrolled; `kim`, a person with no role, is enrolled too. Their seeds, by name.
async fn shop_with_request() -> (
    TestDb,
    Service,
    String,
    HashMap<String, Vec<u8>>,
    tempfile_dir::Dir,
) {
    let (db, service, owner, seeds, folder, held) = shop_with_request_at(None).await;
    assert!(
        held["error"]["facts"]["approval_url"].is_null(),
        "no address, no link: {held}"
    );
    (db, service, owner, seeds, folder)
}

/// The same shop, with the ledger's https address set or not; with the held answer of the first sale.
async fn shop_with_request_at(
    public: Option<&str>,
) -> (
    TestDb,
    Service,
    String,
    HashMap<String, Vec<u8>>,
    tempfile_dir::Dir,
    Value,
) {
    let (db, service, owner, folder) = business_at(true, public).await;
    let steps: &[&[&str]] = &[
        &[
            "account",
            "add",
            "--code",
            "LOC-BUGIS",
            "--name",
            "Bugis",
            "--kind",
            "quantity",
            "--key",
            "s1",
        ],
        &[
            "account",
            "add",
            "--code",
            "BND-SUPPLIERS",
            "--name",
            "Suppliers",
            "--kind",
            "boundary",
            "--key",
            "s3",
        ],
        &[
            "account",
            "add",
            "--code",
            "BND-CUSTOMERS",
            "--name",
            "Customers",
            "--kind",
            "boundary",
            "--key",
            "s4",
        ],
        &[
            "item",
            "add",
            "--code",
            "SHOE",
            "--name",
            "Shoe",
            "--variant",
            "sku=SHOE-38-BLK",
            "--key",
            "s5",
        ],
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--key",
            "s6",
            "--line",
            "account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=5",
            "--line",
            "account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-5",
        ],
        &[
            "rule",
            "set",
            "--code",
            "sale.big",
            "--applies-to",
            "group:journal",
            "--effect",
            "approval",
            "--fact",
            "quantity",
            "--over",
            "2",
            "--roles",
            "manager",
            "--key",
            "s7",
        ],
        &[
            "role", "grant", "--actor", "mei", "--role", "manager", "--units", "ROOT", "--key",
            "s10",
        ],
        &[
            "role",
            "grant",
            "--actor",
            "mei-agent",
            "--role",
            "back-office-agent",
            "--units",
            "ROOT",
            "--key",
            "s12",
        ],
        &[
            "actor", "add", "--code", "kim", "--kind", "person", "--key", "s13",
        ],
    ];
    for (n, step) in steps.iter().enumerate() {
        let (code, _, text) = tql(&service, &owner, step);
        assert_eq!(code, 0, "shop step {n}: {text}");
    }
    let agent = db.credential("mei-agent").await;
    let (code, reply, text) = tql(
        &service,
        &agent,
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--key",
            "sale-1",
            "--line",
            "account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-3",
            "--line",
            "account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=3",
        ],
    );
    assert_eq!(code, 3, "the sale is held: {text}");
    assert_eq!(reply["error"]["facts"]["request"], "APR-000001", "{reply}");
    let mut seeds = HashMap::new();
    for (n, actor) in ["owner", "mei", "kim"].iter().enumerate() {
        let link = enrol(&service, &owner, actor, &format!("en-{n}"));
        let seed = secret_on(&http(&service, "GET", &link, None).text);
        let done = http(
            &service,
            "POST",
            &link,
            Some(&format!("code={}", right_code(&seed))),
        );
        assert_eq!(done.status, 200, "{actor}: {}", done.text);
        seeds.insert(actor.to_string(), seed);
    }
    (db, service, owner, seeds, folder, reply)
}

/// The code of the next step: the enrolment used this step's, and a code works once.
fn next_code(seed: &[u8]) -> String {
    Totp::DEFAULT.code(seed, Totp::DEFAULT.step(unix_now()) + 1)
}

fn sign_in(service: &Service, request: &str, actor: &str, code: &str) -> Answer {
    http_with(
        service,
        "POST",
        &format!("/approve/{request}"),
        &[],
        Some(&format!("actor={actor}&code={code}")),
    )
}

/// The session's cookie, as the page set it, and the form's token from the page it leads to.
fn session(service: &Service, request: &str, actor: &str, code: &str) -> (String, String, Answer) {
    let signed = sign_in(service, request, actor, code);
    assert_eq!(signed.status, 303, "{actor} signs in: {}", signed.text);
    let set = signed
        .headers
        .get("set-cookie")
        .cloned()
        .unwrap_or_default();
    for part in [
        format!("Path=/approve/{request}"),
        "HttpOnly".into(),
        "Secure".into(),
        "SameSite=Strict".into(),
        "Max-Age=600".into(),
    ] {
        assert!(set.contains(&part), "the cookie has {part}: {set}");
    }
    let cookie = set.split(';').next().unwrap_or_default().to_string();
    assert!(cookie.starts_with("ledger_page="), "{set}");
    let page = http_with(
        service,
        "GET",
        &format!("/approve/{request}"),
        &[("Cookie", &cookie)],
        None,
    );
    assert_a_page(&page, "the request, signed in");
    let start = page
        .text
        .find("name=\"form\" value=\"")
        .map(|i| i + 19)
        .unwrap_or(0);
    let form: String = page.text[start..]
        .chars()
        .take_while(|c| c.is_ascii_hexdigit())
        .collect();
    (cookie, form, page)
}

fn decide(service: &Service, request: &str, cookie: &str, form: &str, decision: &str) -> Answer {
    http_with(
        service,
        "POST",
        &format!("/approve/{request}/decision"),
        &[("Cookie", cookie)],
        Some(&format!(
            "form={form}&decision={decision}&reason={}",
            if decision == "approve" {
                ""
            } else {
                "too+many"
            }
        )),
    )
}

const REFUSED: &str = "The name or the code is not right";

#[tokio::test]
async fn nothing_of_the_request_shows_before_sign_in() {
    // APR-005
    let (_db, service, _owner, seeds, _folder) = shop_with_request().await;
    let form = http(&service, "GET", "/approve/APR-000001", None);
    assert_a_page(&form, "the sign-in form");
    assert_eq!(form.status, 200, "{}", form.text);
    assert!(form.text.contains("APR-000001"));
    for hidden in [
        "journal",
        "SHOE",
        "mei-agent",
        "mei",
        "owner",
        "LOC-BUGIS",
        "sale.big",
    ] {
        assert!(
            !form.text.contains(hidden),
            "before sign-in the page shows {hidden}: {}",
            form.text
        );
    }
    let wrong = format!(
        "{:06}",
        (next_code(&seeds["owner"]).parse::<u32>().unwrap() + 1) % 1_000_000
    );
    for (actor, code) in [
        ("owner", wrong.as_str()),
        ("nobody", "123456"),
        ("lee", "123456"),
        ("mei-agent", "123456"),
    ] {
        let refused = sign_in(&service, "APR-000001", actor, code);
        assert_a_page(&refused, "a refused sign-in");
        assert_eq!(refused.status, 401, "{actor}: {}", refused.text);
        assert!(
            refused.text.contains(REFUSED),
            "{actor}: the same words: {}",
            refused.text
        );
        assert!(
            !refused.headers.contains_key("set-cookie"),
            "{actor}: no session"
        );
        for hidden in ["journal", "SHOE", "mei-agent", "LOC-BUGIS"] {
            assert!(!refused.text.contains(hidden), "{actor}: {hidden}");
        }
    }
    // an unknown request: the form says so after sign-in only, never before
    let unknown = http(&service, "GET", "/approve/APR-999999", None);
    assert_eq!(unknown.status, 200, "{}", unknown.text);
    let malformed = http(&service, "GET", "/approve/not-a-request", None);
    assert_eq!(malformed.status, 404);
}

#[tokio::test]
async fn a_code_works_once() {
    // APR-006 (the window of the clock is tested at level 0: signin::tests)
    let (_db, service, _owner, seeds, _folder) = shop_with_request().await;
    let code = next_code(&seeds["owner"]);
    let (_cookie, _form, page) = session(&service, "APR-000001", "owner", &code);
    assert!(page.text.contains("journal.post"), "{}", page.text);
    let again = sign_in(&service, "APR-000001", "owner", &code);
    assert_eq!(again.status, 401, "a code works once: {}", again.text);
    assert!(again.text.contains(REFUSED));
}

#[tokio::test]
async fn five_wrong_codes_lock_the_person_out_for_15_minutes() {
    // APR-007
    let (db, service, _owner, seeds, _folder) = shop_with_request().await;
    let right = next_code(&seeds["owner"]);
    let wrong = format!("{:06}", (right.parse::<u32>().unwrap() + 1) % 1_000_000);
    for n in 0..5 {
        let refused = sign_in(&service, "APR-000001", "owner", &wrong);
        assert_eq!(refused.status, 401, "wrong code {n}");
    }
    let locked = sign_in(&service, "APR-000001", "owner", &right);
    assert_eq!(
        locked.status, 401,
        "locked out, the right code is refused: {}",
        locked.text
    );
    assert!(locked.text.contains(REFUSED), "in the same words");
    assert_eq!(
        count(
            &db,
            "select count(*) from control.access_log where what = 'sign-in-code-failed'"
        )
        .await,
        6,
        "five wrong codes, and the right one refused while locked out: each refusal is in the access log"
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from control.access_log where what = 'sign-in-locked'"
        )
        .await,
        1
    );
    // 15 minutes later
    sqlx::query(
        "update foundation.sign_in_code set locked_until = clock_timestamp() - interval '1 second'",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let (_cookie, _form, page) = session(&service, "APR-000001", "owner", &right);
    assert!(page.text.contains("journal.post"));
}

#[tokio::test]
async fn a_session_serves_one_person_one_request_for_10_minutes() {
    // APR-008
    let (db, service, owner, seeds, _folder) = shop_with_request().await;
    // a second request
    let agent = db.credential("mei-agent").await;
    let (code, _, text) = tql(
        &service,
        &agent,
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--key",
            "sale-2",
            "--line",
            "account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-4",
            "--line",
            "account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=4",
        ],
    );
    assert_eq!(code, 3, "{text}");
    let (cookie, form, _) = session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    let other = http_with(
        &service,
        "GET",
        "/approve/APR-000002",
        &[("Cookie", &cookie)],
        None,
    );
    assert!(
        !other.text.contains("journal.post"),
        "another request's page shows nothing: {}",
        other.text
    );
    assert!(other.text.contains("Sign in"), "{}", other.text);
    let left: f64 = sqlx::query_scalar(
        "select extract(epoch from expires_at - clock_timestamp())::float8 from foundation.page_session",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(
        (590.0..=600.0).contains(&left),
        "a session lasts 10 minutes: {left} seconds left"
    );
    let elsewhere = decide(&service, "APR-000002", &cookie, &form, "approve");
    assert_eq!(elsewhere.status, 401, "{}", elsewhere.text);
    // another decision after one decision
    let first = decide(&service, "APR-000001", &cookie, &form, "reject");
    assert_eq!(first.status, 200, "{}", first.text);
    let second = decide(&service, "APR-000001", &cookie, &form, "approve");
    assert_eq!(second.status, 409, "{}", second.text);
    assert!(second.text.contains("sign in again"), "{}", second.text);
    // after 10 minutes: the same session shows nothing, and decides nothing (a person signs in once a step of 30
    // seconds, so the test ages this session rather than open another)
    let _ = &owner;
    sqlx::query(
        "update foundation.page_session set expires_at = clock_timestamp() - interval '1 second'",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let late = http_with(
        &service,
        "GET",
        "/approve/APR-000001",
        &[("Cookie", &cookie)],
        None,
    );
    assert!(
        !late.text.contains("journal.post") && late.text.contains("Sign in"),
        "{}",
        late.text
    );
    let late_decision = decide(&service, "APR-000001", &cookie, &form, "reject");
    assert_eq!(late_decision.status, 401, "{}", late_decision.text);
}

#[tokio::test]
async fn an_approval_from_the_page_is_the_gates_own() {
    // APR-009 and APR-011
    let (db, service, _owner, seeds, _folder) = shop_with_request().await;
    let (cookie, form, page) =
        session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    for shown in [
        "journal.post",
        "SHOE-38-BLK",
        "LOC-BUGIS",
        "mei-agent",
        "mei",
        "sale.big",
    ] {
        assert!(
            page.text.contains(shown),
            "the request in plain words shows {shown}: {}",
            page.text
        );
    }
    let events_before = count(&db, "select count(*) from kernel.event").await;
    let done = decide(&service, "APR-000001", &cookie, &form, "approve");
    assert_a_page(&done, "approved");
    assert_eq!(done.status, 200, "{}", done.text);
    assert!(done.text.contains("approved"), "{}", done.text);
    let row = sqlx::query(
        "select a.code, x.code from kernel.event e \
           join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
           left join foundation.actor x on x.business_id = e.business_id and x.id = e.approved_by \
          where e.command = 'journal.post' order by e.seq desc limit 1",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    use sqlx::Row;
    assert_eq!(
        (row.get::<String, _>(0), row.get::<Option<String>, _>(1)),
        ("mei-agent".to_string(), Some("owner".to_string()))
    );
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events_before + 1,
        "one event"
    );
    // APR-011: the same form again
    let again = decide(&service, "APR-000001", &cookie, &form, "approve");
    assert_eq!(again.status, 200, "{}", again.text);
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events_before + 1,
        "still one event"
    );
    // the same answer, in the same words: an approved request is stored as committed, and a second press once read
    // that as rejected
    assert!(
        again
            .text
            .contains("APR-000001 is approved, and its command is recorded."),
        "the second press says approved, as the first: {}",
        again.text
    );
    assert!(
        !again.text.contains("rejected"),
        "the second press never says rejected: {}",
        again.text
    );
    assert_a_page(&again, "approved again");
}

#[tokio::test]
async fn a_second_reject_press_says_rejected_again() {
    // APR-011, the other decision: the same rejection sent again
    let (db, service, owner, seeds, _folder) = shop_with_request().await;
    let (cookie, form, _page) =
        session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    let events_before = count(&db, "select count(*) from kernel.event").await;
    let posts = "select count(*) from kernel.event where command = 'journal.post'";
    let posts_before = count(&db, posts).await;
    let first = decide(&service, "APR-000001", &cookie, &form, "reject");
    assert_eq!(first.status, 200, "{}", first.text);
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events_before + 1,
        "a rejection records its own event (approval.reject), nothing of the held command"
    );
    let again = decide(&service, "APR-000001", &cookie, &form, "reject");
    assert_eq!(again.status, 200, "{}", again.text);
    for answer in [&first, &again] {
        assert!(
            answer
                .text
                .contains("APR-000001 is rejected: nothing of it is recorded."),
            "{}",
            answer.text
        );
        assert!(!answer.text.contains("approved"), "{}", answer.text);
    }
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events_before + 1,
        "the second press records nothing more"
    );
    assert_eq!(
        count(&db, posts).await,
        posts_before,
        "nothing of the held command is recorded"
    );
    let (_, reply, _) = tql(
        &service,
        &owner,
        &["approval", "get", "--request", "APR-000001"],
    );
    assert_eq!(reply["result"]["status"], "rejected", "{reply}");
}

#[tokio::test]
async fn a_second_press_after_a_refused_approval_gives_the_first_answer() {
    // APR-011, an approval the gate refused: the held sale is no longer valid when the owner approves it, so the
    // request closes as refused; the same form again gives the first answer, and records nothing
    let (db, service, owner, seeds, _folder) = shop_with_request().await;
    let (cookie, form, _page) =
        session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    sell_three_meanwhile(&service, &owner);
    let first = decide(&service, "APR-000001", &cookie, &form, "approve");
    assert!(
        first
            .text
            .contains("APR-000001 can&#39;t be done as things stand now, so it is closed")
            && first.text.contains("mei-agent asks for it again")
            && !first.text.contains("not decided"),
        "the gate refused the approval: {}",
        first.text
    );
    let (_, reply, _) = tql(
        &service,
        &owner,
        &["approval", "get", "--request", "APR-000001"],
    );
    assert_eq!(reply["result"]["status"], "refused", "{reply}");
    let events = count(&db, "select count(*) from kernel.event").await;
    let posts = "select count(*) from kernel.event where command = 'journal.post'";
    let posts_before = count(&db, posts).await;
    let again = decide(&service, "APR-000001", &cookie, &form, "approve");
    assert_eq!(
        (again.status, again.text.as_str()),
        (first.status, first.text.as_str()),
        "the second press gives the first answer"
    );
    assert!(
        !again.text.contains("rejected") && !again.text.contains("is approved"),
        "{}",
        again.text
    );
    assert_a_page(&again, "refused again");
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events,
        "the second press records nothing"
    );
    assert_eq!(count(&db, posts).await, posts_before, "nor the sale");
    let (_, reply, _) = tql(
        &service,
        &owner,
        &["approval", "get", "--request", "APR-000001"],
    );
    assert_eq!(reply["result"]["status"], "refused", "{reply}");
}

/// Meanwhile the shop sells three of its five pairs (each sale under the rule's limit), so two are left for the held
/// sale of three: approving it, the gate refuses it.
fn sell_three_meanwhile(service: &Service, owner: &str) {
    for (key, quantity) in [("meanwhile-1", 2), ("meanwhile-2", 1)] {
        let out = format!("account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-{quantity}");
        let to = format!("account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity={quantity}");
        let (code, _, text) = tql(
            service,
            owner,
            &[
                "journal", "post", "--kind", "quantity", "--key", key, "--line", &out, "--line",
                &to,
            ],
        );
        assert_eq!(code, 0, "{text}");
    }
}

#[tokio::test]
async fn an_approval_refused_and_sent_again_with_its_key_gives_the_first_refusal() {
    // a command sent again under its key answers what it answered the first time, on every route: here tql. A refused
    // approval was replayed as done (exit 0), which a script or an agent reads as success
    let (db, service, owner, _seeds, _folder) = shop_with_request().await;
    sell_three_meanwhile(&service, &owner);
    let approve = [
        "approval",
        "approve",
        "--request",
        "APR-000001",
        "--key",
        "approve-1",
    ];
    let (code, first, text) = tql(&service, &owner, &approve);
    assert_eq!(code, 2, "the gate refuses the approval: {text}");
    assert_eq!(
        first["error"]["rule"]["id"], "account.no-negative",
        "{first}"
    );
    let events = count(&db, "select count(*) from kernel.event").await;
    let (again_code, again, again_text) = tql(&service, &owner, &approve);
    assert_eq!(again_code, code, "the same exit: {again_text}");
    assert_eq!(again["ok"], false, "{again}");
    assert_eq!(
        again["error"], first["error"],
        "the same refusal, word for word"
    );
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events,
        "nothing written"
    );
    let (_, reply, _) = tql(
        &service,
        &owner,
        &["approval", "get", "--request", "APR-000001"],
    );
    assert_eq!(reply["result"]["status"], "refused", "{reply}");
}

#[tokio::test]
async fn a_committed_approval_sent_again_with_its_key_gives_its_first_answer() {
    // GAT-017 (H5), through tql: the approval committed, the same line again (after a lost answer, say) gives back the
    // first answer, as a replay, exit 0, and writes nothing. It was answered as a conflict (exit 6)
    let (db, service, owner, _seeds, _folder) = shop_with_request().await;
    let approve = [
        "approval",
        "approve",
        "--request",
        "APR-000001",
        "--key",
        "approve-1",
    ];
    let (code, first, text) = tql(&service, &owner, &approve);
    assert_eq!(code, 0, "the approval commits: {text}");
    let events = count(&db, "select count(*) from kernel.event").await;
    let (again_code, again, again_text) = tql(&service, &owner, &approve);
    assert_eq!(
        again_code, 0,
        "its first answer, not a conflict: {again_text}"
    );
    assert_eq!(again["replayed"], true, "{again}");
    assert_eq!(again["result"], first["result"], "the same result");
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events,
        "nothing written"
    );
    let (_, reply, _) = tql(
        &service,
        &owner,
        &["approval", "get", "--request", "APR-000001"],
    );
    assert_eq!(reply["result"]["status"], "committed", "{reply}");
}

/// GAT-030 (H4), the route people use: `tql approval <decision> --dry-run` shows what the decision would do and decides
/// nothing (no event, the request still pending); the same command line without --dry-run, with the same key, then
/// decides. The answers of the dry run and of the decision, by name.
async fn decided_after_a_dry_run(
    service: &Service,
    db: &TestDb,
    owner: &str,
    decision: &str,
    key: &str,
) -> (Value, Value) {
    let events = "select count(*) from kernel.event";
    let decide = [
        "approval",
        decision,
        "--request",
        "APR-000001",
        "--key",
        key,
    ];
    let status = || {
        let (_, reply, _) = tql(
            service,
            owner,
            &["approval", "get", "--request", "APR-000001"],
        );
        reply["result"]["status"].clone()
    };
    let before = count(db, events).await;
    let (code, shown, text) = tql(service, owner, &[&decide[..], &["--dry-run"]].concat());
    assert_eq!(
        (count(db, events).await, status()),
        (before, Value::from("pending")),
        "a dry run decides nothing: {text}"
    );
    assert_eq!(code, 0, "{text}");
    assert_eq!(shown["type"], "preview", "what it would do: {shown}");
    let (code, done, text) = tql(service, owner, &decide);
    assert_eq!(code, 0, "the decision, with the same key: {text}");
    assert_eq!(done["type"], "result", "{done}");
    (shown, done)
}

#[tokio::test]
async fn a_dry_run_approval_through_tql_leaves_the_request_pending() {
    let (db, service, owner, _seeds, _folder) = shop_with_request().await;
    let posts = "select count(*) from kernel.event where command = 'journal.post'";
    let posts_before = count(&db, posts).await;
    decided_after_a_dry_run(&service, &db, &owner, "approve", "approve-1").await;
    let (_, reply, _) = tql(
        &service,
        &owner,
        &["approval", "get", "--request", "APR-000001"],
    );
    assert_eq!(reply["result"]["status"], "committed", "{reply}");
    assert_eq!(
        count(&db, posts).await,
        posts_before + 1,
        "the held sale, once"
    );
}

#[tokio::test]
async fn a_dry_run_rejection_through_tql_leaves_the_request_pending() {
    let (db, service, owner, _seeds, _folder) = shop_with_request().await;
    let (shown, _) = decided_after_a_dry_run(&service, &db, &owner, "reject", "reject-1").await;
    assert_eq!(
        shown["result"],
        serde_json::json!({"request": "APR-000001", "status": "rejected"}),
        "{shown}"
    );
    let (_, reply, _) = tql(
        &service,
        &owner,
        &["approval", "get", "--request", "APR-000001"],
    );
    assert_eq!(reply["result"]["status"], "rejected", "{reply}");
}

#[tokio::test]
async fn the_proposer_and_the_agents_person_are_refused_and_others_see_nothing() {
    // APR-010
    let (_db, service, owner, seeds, _folder) = shop_with_request().await;
    let (cookie, form, page) = session(&service, "APR-000001", "mei", &next_code(&seeds["mei"]));
    assert!(
        page.text.contains("journal.post"),
        "her agent's request: she sees it: {}",
        page.text
    );
    let refused = decide(&service, "APR-000001", &cookie, &form, "approve");
    assert_eq!(refused.status, 403, "{}", refused.text);
    assert!(
        refused.text.contains("another person decides"),
        "the gate's own words: {}",
        refused.text
    );
    let (_, reply, _) = tql(
        &service,
        &owner,
        &["approval", "get", "--request", "APR-000001"],
    );
    assert_eq!(reply["result"]["status"], "pending", "{reply}");
    // kim holds nothing: for them there is no such request, and the page of a made-up number is the same but for the
    // number (M8; signed in as another, since a code works once)
    let (_c, _f, theirs) = session(&service, "APR-000001", "kim", &next_code(&seeds["kim"]));
    let (_c, _f, made_up) = session(&service, "APR-999999", "owner", &next_code(&seeds["owner"]));
    assert_eq!(theirs.status, 404, "{}", theirs.text);
    assert_eq!(theirs.status, made_up.status);
    assert_eq!(
        *theirs.text,
        made_up.text.replace("APR-999999", "APR-000001")
    );
}

/// A clerk's sale at 68 % off, on the page of who decides (M8): what it comes to and the share first, the customer by name, no
/// amount twice; the clerk, and the manager of an agent that asked, read who can approve it, with no button that is refused.
#[tokio::test]
async fn the_page_says_what_a_sale_comes_to_and_who_can_approve_it() {
    let (db, service, owner, seeds, _folder) = shop_with_request().await;
    for pack in [
        "reference/ref-stock-country-1.0",
        "reference/ref-sales-country-1.0",
        "domain/stock-1.2",
        "domain/sales-1.3",
        "domain/customers-1.1",
    ] {
        let done = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
            .args([
                "pack",
                "install",
                &format!("{}/../../packs/{pack}.toml", env!("CARGO_MANIFEST_DIR")),
            ])
            .env_clear()
            .envs(db.env(Role::Owner))
            .output()
            .unwrap();
        assert!(
            done.status.success(),
            "{pack}: {}{}",
            String::from_utf8_lossy(&done.stdout),
            String::from_utf8_lossy(&done.stderr)
        );
    }
    for line in [
        "setting set --code sales.sales_account --value SALES --key p1",
        "setting set --code sales.customers_boundary --value BND-CUSTOMERS --key p2",
        "setting set --code sales.method.cash --value CASH --key p3",
        "setting set --code tax.rounding --value line --key p4",
        "location add --code LOC-SHOP --name Shop --kind shop --unit ROOT --key p5",
        "item add --code SHIRT --name Linen-shirt --kind good --variant sku=SHIRT-S --key p6",
        "party add --code P-SUP --kind organisation --name Sup --roles supplier --key p7",
        "stock receive --location LOC-SHOP --supplier P-SUP --line sku=SHIRT-S,quantity=5,unit_cost=24.00 --key p8",
        "party add --code lim --kind person --name Lim-Mei --roles customer --key p9",
        "role grant --actor kim --role staff --units ROOT --key p10",
    ] {
        let words: Vec<&str> = line.split_whitespace().collect();
        let (code, _, text) = tql(&service, &owner, &words);
        assert_eq!(code, 0, "{line}: {text}");
    }
    let held = |credential: &str, key: &str| {
        let line = format!(
            "sale record --location LOC-SHOP --party lim --line sku=SHIRT-S,quantity=1,unit_price=59.00,tax_code=ES,discount=40.00 \
             --payment method=cash,amount=19.00 --key {key}"
        );
        let words: Vec<&str> = line.split_whitespace().collect();
        let (code, reply, text) = tql(&service, credential, &words);
        assert_eq!(code, 3, "{text}");
        reply["error"]["facts"]["request"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let clerks = held(&db.credential("kim").await, "k1");
    let agents = held(&db.credential("mei-agent").await, "k2");
    let (_, _, page) = session(&service, &clerks, "owner", &next_code(&seeds["owner"]));
    let (open, _) = page
        .text
        .split_once("<details><summary>As it was sent</summary>")
        .unwrap_or_else(|| panic!("{}", page.text));
    for said in [
        "<b>S$19.00 for goods of S$59.00: S$40.00 off, 68 %</b>",
        "Lim-Mei",
        "<b>S$40.00</b> (68 % off)",
        ">Approve</button>",
        ">Reject</button>",
    ] {
        assert_eq!(open.matches(said).count(), 1, "{said}: {open}");
    }
    assert!(
        !open.contains(">40.00<") && !open.contains("unit_price"),
        "{open}"
    );
    // the name is personal data: that it was read is kept
    let read: i64 = sqlx::query_scalar(
        "select count(*) from control.access_log l join foundation.actor a on a.business_id = l.business_id and a.id = l.actor_id \
          where l.what = 'read-personal' and l.subject = 'party:lim' and a.code = 'owner'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(read > 0);
    // `approval get` says no name: an agent may ask it
    let (_, reply, _) = tql(&service, &owner, &["approval", "get", "--request", &clerks]);
    assert!(
        !reply.to_string().contains("Lim-Mei") && reply["result"]["glance"].is_null(),
        "{reply}"
    );
    // the manager whose agent asked: who can, and only the button that works
    let (cookie, form, page) = session(&service, &agents, "mei", &next_code(&seeds["mei"]));
    assert!(!page.text.contains(">Approve</button>"), "{}", page.text);
    assert!(
        page.text
            .contains("another person approves it: <b>owner</b> can.")
            && page.text.contains(">Take it back</button>"),
        "{}",
        page.text
    );
    // goods lost: what it moves is what they cost, and who reads the page may not know that. No sentence, no figure
    let kim = db.credential("kim").await;
    let owner_does = |line: &str| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let (code, reply, text) = tql(&service, &owner, &words);
        assert_eq!(code, 0, "{line}: {text}");
        reply["result"].clone()
    };
    owner_does("actor add --code zoe --kind person --key z1");
    let grant = owner_does("role grant --actor zoe --role manager --units ROOT --key z2");
    let words =
        "stock adjust --location LOC-SHOP --reason lost --line sku=SHIRT-S,quantity=1 --key k3";
    let words: Vec<&str> = words.split_whitespace().collect();
    let (code, reply, text) = tql(&service, &kim, &words);
    assert_eq!(code, 3, "{text}");
    let lost = reply["error"]["facts"]["request"].as_str().unwrap();
    // ivy can only since it was asked, and is named too
    owner_does("actor add --code ivy --kind person --key i1");
    owner_does("role grant --actor ivy --role manager --units ROOT --key i2");
    // zoe could decide it when it was asked, and can't any more: nobody is sent to them
    let noted = owner_does(&format!("approval get --request {lost}"));
    assert!(noted["approvers"].to_string().contains("zoe"), "{noted}");
    let grant = grant["grant"].as_str().unwrap();
    owner_does(&format!("role revoke --grant {grant} --key z3"));
    let (_, _, lost) = session(&service, lost, "kim", &next_code(&seeds["kim"]));
    assert!(
        lost.text.contains("<b>mei</b>")
            && lost.text.contains("<b>ivy</b>")
            && !lost.text.contains("zoe"),
        "{}",
        lost.text
    );
    assert!(
        lost.text.contains("SHIRT-S")
            && !lost.text.contains("class=\"lead\"")
            && !lost.text.contains("24.00"),
        "{}",
        lost.text
    );
    // money that goes out reads so, and a yes is a yes
    let sold = owner_does(
        "sale record --location LOC-SHOP --line sku=SHIRT-S,quantity=3,unit_price=59.00,tax_code=ES --payment method=cash,amount=177.00 --key z4",
    );
    let sold = sold["document"].as_str().unwrap();
    let back = format!(
        "refund record --of {sold} --line sku=SHIRT-S,quantity=3 --restock true --payment method=cash,amount=177.00 --key k4"
    );
    let words: Vec<&str> = back.split_whitespace().collect();
    let (code, reply, text) = tql(&service, &kim, &words);
    assert_eq!(code, 3, "{text}");
    let back = reply["error"]["facts"]["request"].as_str().unwrap();
    // a code works once, and kim has used this one: half a minute later
    sqlx::query("update foundation.sign_in_code set last_step = last_step - 2")
        .execute(&db.owner)
        .await
        .unwrap();
    let (_, _, back) = session(&service, back, "kim", &next_code(&seeds["kim"]));
    assert!(
        back.text.contains("<b>S$177.00 given back</b>") && back.text.contains("<td>yes</td>"),
        "{}",
        back.text
    );
    // pressed all the same, the gate judges it
    let refused = decide(&service, &agents, &cookie, &form, "approve");
    assert_eq!(refused.status, 403, "{}", refused.text);
}

/// The person an agent asked for takes its request back on the page (F3), where only another could end it before.
#[tokio::test]
async fn the_agents_person_withdraws_on_the_page() {
    let (_db, service, owner, seeds, _folder) = shop_with_request().await;
    let (cookie, form, _) = session(&service, "APR-000001", "mei", &next_code(&seeds["mei"]));
    let done = decide(&service, "APR-000001", &cookie, &form, "reject");
    assert_eq!(done.status, 200, "{}", done.text);
    let (_, reply, _) = tql(
        &service,
        &owner,
        &["approval", "get", "--request", "APR-000001"],
    );
    assert_eq!(reply["result"]["status"], "rejected", "{reply}");
    assert_eq!(reply["result"]["withdrawn_by"], "mei", "{reply}");
}

/// Another approver met the new rule first, through `tql`: the request names it since, and a page read before that does not
/// approve what it never showed.
#[tokio::test]
async fn a_page_read_before_a_rule_was_added_does_not_approve_it() {
    let (db, service, owner, seeds, _folder) = shop_with_request().await;
    let (cookie, form, page) =
        session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    assert!(!page.text.contains("sale.more"), "{}", page.text);
    let set = "rule set --code sale.more --applies-to group:journal --effect approval --fact quantity --over 1 --roles manager \
               --key more";
    let (code, _, text) = tql(
        &service,
        &owner,
        &set.split_whitespace().collect::<Vec<_>>(),
    );
    assert_eq!(code, 0, "{text}");
    let approve = "approval approve --request APR-000001 --key elsewhere";
    let (code, _, text) = tql(
        &service,
        &owner,
        &approve.split_whitespace().collect::<Vec<_>>(),
    );
    assert_eq!(code, 3, "it waits still, with the rule named: {text}");
    let press = |rules: usize| {
        http_with(
            &service,
            "POST",
            "/approve/APR-000001/decision",
            &[("Cookie", &cookie)],
            Some(&format!("form={form}&rules={rules}&decision=approve")),
        )
    };
    let recorded = "select count(*) from kernel.event where command = 'journal.post' and approved_by is not null";
    let told = press(1);
    assert_eq!(
        count(&db, recorded).await,
        0,
        "approved unread: {}",
        told.text
    );
    assert_eq!(told.status, 409, "{}", told.text);
    assert!(told.text.contains("sale.more"), "{}", told.text);
    assert_eq!(press(2).status, 200);
    assert_eq!(count(&db, recorded).await, 1);
}

/// One more rule holds the request since it was asked: the first press says so and shows the page again with it; the
/// second, in the same session, approves, once however often it is pressed. A form that named fewer rules approves
/// nothing.
#[tokio::test]
async fn a_new_rule_is_read_and_then_approved_in_the_same_session() {
    let (db, service, owner, seeds, _folder) = shop_with_request().await;
    let set = |code: &str, key: &str| {
        let (exit, _, text) = tql(
            &service,
            &owner,
            &[
                "rule",
                "set",
                "--code",
                code,
                "--applies-to",
                "group:journal",
                "--effect",
                "approval",
                "--fact",
                "quantity",
                "--over",
                "1",
                "--roles",
                "manager",
                "--key",
                key,
            ],
        );
        assert_eq!(exit, 0, "{text}");
    };
    let (cookie, form, _) = session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    let press = |decision: &str, rules: usize| {
        http_with(
            &service,
            "POST",
            "/approve/APR-000001/decision",
            &[("Cookie", &cookie)],
            Some(&format!("form={form}&rules={rules}&decision={decision}")),
        )
    };
    let recorded = "select count(*) from kernel.event where command = 'journal.post' and approved_by is not null";
    set("sale.more", "more");
    // pressed, and pressed again on the page as it was: told of the new rule each time
    for _ in 0..2 {
        let told = press("approve", 1);
        assert_eq!(told.status, 409, "{}", told.text);
        assert!(
            told.text.contains("another rule holds this now") && told.text.contains("sale.more"),
            "{}",
            told.text
        );
        assert!(
            told.text.contains("name=\"rules\" value=\"2\""),
            "{}",
            told.text
        );
        assert_eq!(count(&db, recorded).await, 0);
    }
    // read, and approved, twice at a double press: recorded once
    for _ in 0..2 {
        let done = press("approve", 2);
        assert_eq!(done.status, 200, "{}", done.text);
        assert!(done.text.contains("is approved"), "{}", done.text);
    }
    assert_eq!(count(&db, recorded).await, 1);
    // decided now: another decision is refused, as before
    assert_eq!(press("reject", 2).status, 409);
}

/// While the request waits still, the session may also say no after it was told of a new rule.
#[tokio::test]
async fn after_a_new_rule_the_same_session_may_reject() {
    let (db, service, owner, seeds, _folder) = shop_with_request().await;
    let (cookie, form, _) = session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    let (exit, _, text) = tql(
        &service,
        &owner,
        &[
            "rule",
            "set",
            "--code",
            "sale.more",
            "--applies-to",
            "group:journal",
            "--effect",
            "approval",
            "--fact",
            "quantity",
            "--over",
            "1",
            "--roles",
            "manager",
            "--key",
            "more",
        ],
    );
    assert_eq!(exit, 0, "{text}");
    assert_eq!(
        decide(&service, "APR-000001", &cookie, &form, "approve").status,
        409
    );
    let done = decide(&service, "APR-000001", &cookie, &form, "reject");
    assert_eq!(done.status, 200, "{}", done.text);
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where approved_by is not null"
        )
        .await,
        0
    );
}

/// Roles change after a request was made: kim, made a manager since, may decide it with a command, and so on the page. The page
/// went by the approvers noted with the request, and told the right person that it wasn't theirs.
#[tokio::test]
async fn one_made_a_manager_since_decides_on_the_page() {
    let (_db, service, owner, seeds, _folder) = shop_with_request().await;
    let grant = |role: &str, key: &str| {
        let words = [
            "role", "grant", "--actor", "kim", "--role", role, "--units", "ROOT", "--key", key,
        ];
        let (code, _, text) = tql(&service, &owner, &words);
        assert_eq!(code, 0, "{text}");
    };
    grant("manager", "late");
    let (cookie, form, seen) = session(&service, "APR-000001", "kim", &next_code(&seeds["kim"]));
    assert_eq!(seen.status, 200, "{}", seen.text);
    assert!(seen.text.contains("journal.post"), "{}", seen.text);
    let done = decide(&service, "APR-000001", &cookie, &form, "approve");
    assert!(done.text.contains("pproved"), "{}", done.text);
    // loaded anew, or by the back button: who decided it reads how it ended
    let again = http_with(
        &service,
        "GET",
        "/approve/APR-000001",
        &[("Cookie", &cookie)],
        None,
    );
    assert!(!again.text.contains("not among"), "{}", again.text);
    assert!(again.text.contains("by kim"), "{}", again.text);
}

/// A reason says no. One that comes with an approval was pressed by Enter in its field, or by mistake: nothing is decided, and the
/// page asks which it is, with the reason still there (M8).
#[tokio::test]
async fn an_approval_with_a_reason_asks_which_it_is() {
    let (db, service, _owner, seeds, _folder) = shop_with_request().await;
    let (cookie, form, _) = session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    let press = |words: &str| {
        http_with(
            &service,
            "POST",
            "/approve/APR-000001/decision",
            &[("Cookie", &cookie)],
            Some(&format!("form={form}&{words}")),
        )
    };
    let status = || async {
        sqlx::query_scalar::<_, String>(
            "select status from control.pending_command where number = 'APR-000001'",
        )
        .fetch_one(&db.owner)
        .await
        .unwrap()
    };
    let asked = press("decision=approve&reason=too+much%2C+%22ask%22+Mei");
    assert_eq!(status().await, "pending", "nothing is booked");
    assert_eq!(asked.status, 409, "{}", asked.text);
    for said in [
        "which is it?",
        "value=\"too much, &quot;ask&quot; Mei\"",
        ">Approve</button>",
        ">Reject</button>",
    ] {
        assert!(asked.text.contains(said), "{said}: {}", asked.text);
    }
    assert_eq!(status().await, "pending");
    // blanks are no reason; and the session can decide still
    let done = press("decision=approve&reason=+");
    assert!(done.text.contains("is approved"), "{}", done.text);
    assert_eq!(status().await, "committed");
}

/// A request whose command this version doesn't know: the page says so, offers no approval, and rejects it.
#[tokio::test]
async fn one_of_an_unknown_command_is_rejected_on_the_page() {
    let (db, service, _owner, seeds, _folder) = shop_with_request().await;
    // the database keeps what a request asks: its guard is off for this
    sqlx::raw_sql(
        "alter table control.pending_command disable trigger user; \
         update control.pending_command set command = 'price.change'; \
         alter table control.pending_command enable trigger user",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let (cookie, form, seen) =
        session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    assert_eq!(seen.status, 200, "{}", seen.text);
    assert!(
        seen.text.contains("know the command price.change"),
        "{}",
        seen.text
    );
    assert!(!seen.text.contains("value=\"approve\""), "{}", seen.text);
    let done = decide(&service, "APR-000001", &cookie, &form, "reject");
    assert_eq!(done.status, 200, "{}", done.text);
    assert!(done.text.contains("ejected"), "{}", done.text);
}

/// A request past its time that the job hasn't closed yet: its approver sees it, and that it can't be decided any more; they aren't
/// told that they were never among those who may.
#[tokio::test]
async fn one_past_its_time_is_still_shown_to_its_approver() {
    let (db, service, _owner, seeds, _folder) = shop_with_request().await;
    let (cookie, form, seen) =
        session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    assert_eq!(seen.status, 200, "{}", seen.text);
    sqlx::query(
        "update control.pending_command set expires_at = clock_timestamp() - interval '1 second'",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let again = http_with(
        &service,
        "GET",
        "/approve/APR-000001",
        &[("Cookie", &cookie)],
        None,
    );
    assert!(again.text.contains("journal.post"), "{}", again.text);
    let done = decide(&service, "APR-000001", &cookie, &form, "approve");
    assert!(!done.text.contains("not among"), "{}", done.text);
    assert!(done.text.contains("past its time"), "{}", done.text);
}

/// Someone who finds the request and may not decide it is told so, and nothing of it: a role that reads requests and may not run
/// what this one holds. While it waits, and after it ended.
#[tokio::test]
async fn one_who_finds_the_request_and_may_not_decide_it_is_told_so() {
    let (_db, service, owner, seeds, _folder) = shop_with_request().await;
    for (n, words) in [
        vec![
            "role",
            "add",
            "--code",
            "reader",
            "--name",
            "Reader",
            "--for-kind",
            "person",
        ],
        vec![
            "permission",
            "set",
            "--role",
            "reader",
            "--resource",
            "group:approval",
            "--scope",
            "all",
        ],
        vec![
            "role", "grant", "--actor", "kim", "--role", "reader", "--units", "ROOT",
        ],
    ]
    .into_iter()
    .enumerate()
    {
        let key = format!("reader-{n}");
        let mut words = words;
        words.extend(["--key", &key]);
        let (code, _, text) = tql(&service, &owner, &words);
        assert_eq!(code, 0, "{text}");
    }
    let nothing_of_it = |seen: &Answer| {
        assert_eq!(seen.status, 200, "{}", seen.text);
        assert!(seen.text.contains("not among"), "{}", seen.text);
        assert!(
            !seen.text.contains("journal.post") && !seen.text.contains("SHOE"),
            "{}",
            seen.text
        );
    };
    let (cookie, _f, seen) = session(&service, "APR-000001", "kim", &next_code(&seeds["kim"]));
    nothing_of_it(&seen);
    // nor once it has ended: it is shown to whose it was, the approvers noted with it and who decided it
    let words = [
        "approval",
        "reject",
        "--request",
        "APR-000001",
        "--reason",
        "too many",
        "--key",
        "no",
    ];
    let (code, _, text) = tql(&service, &owner, &words);
    assert_eq!(code, 0, "{text}");
    let ended = http_with(
        &service,
        "GET",
        "/approve/APR-000001",
        &[("Cookie", &cookie)],
        None,
    );
    nothing_of_it(&ended);
}

#[tokio::test]
async fn a_post_from_another_site_or_without_the_forms_token_decides_nothing() {
    // APR-012
    let (_db, service, owner, seeds, _folder) = shop_with_request().await;
    let (cookie, form, _) = session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    let from_elsewhere = http_with(
        &service,
        "POST",
        "/approve/APR-000001/decision",
        &[("Cookie", &cookie), ("Origin", "https://evil.example")],
        Some(&format!("form={form}&decision=approve")),
    );
    assert_eq!(from_elsewhere.status, 403, "{}", from_elsewhere.text);
    let wrong_token = decide(&service, "APR-000001", &cookie, &"0".repeat(64), "approve");
    assert_eq!(wrong_token.status, 403, "{}", wrong_token.text);
    let no_token = http_with(
        &service,
        "POST",
        "/approve/APR-000001/decision",
        &[("Cookie", &cookie)],
        Some("decision=approve"),
    );
    assert_eq!(no_token.status, 403, "{}", no_token.text);
    let no_cookie = http_with(
        &service,
        "POST",
        "/approve/APR-000001/decision",
        &[],
        Some(&format!("form={form}&decision=approve")),
    );
    assert_eq!(no_cookie.status, 401, "{}", no_cookie.text);
    let (_, reply, _) = tql(
        &service,
        &owner,
        &["approval", "get", "--request", "APR-000001"],
    );
    assert_eq!(
        reply["result"]["status"], "pending",
        "nothing decided: {reply}"
    );
}

/// The `Origin` a browser sends with a form of the page to the page itself, under the referrer policy the page answered
/// with (the Fetch standard, "serializing a request origin"): with `no-referrer` it is "null" even on the page's own
/// form; with any policy that keeps a same-origin referrer it is the page's own origin.
fn browser_origin(page: &Answer, own: &str) -> String {
    match page.headers.get("referrer-policy").map(String::as_str) {
        Some("no-referrer") => "null".to_string(),
        _ => own.to_string(),
    }
}

#[tokio::test]
async fn a_browsers_own_forms_are_taken() {
    // APR-016: found by M7's hand check, where a real browser could neither enrol nor sign in ("A form from another
    // site is refused"): the page answered `Referrer-Policy: no-referrer`, so the browser sent its own forms with
    // `Origin: null`. The page's forms, sent as a browser sends them, are taken; another site's still are not.
    let (_db, service, owner, seeds, _folder) = shop_with_request().await;
    let own = service.url.clone();
    // enrolment of a new person: the link opened, then the app's first code, as the browser sends it
    let (code, _, text) = tql(
        &service,
        &owner,
        &[
            "actor", "add", "--code", "noor", "--kind", "person", "--key", "s-noor",
        ],
    );
    assert_eq!(code, 0, "{text}");
    let link = enrol(&service, &owner, "noor", "e-noor");
    let opened = http(&service, "GET", &link, None);
    assert_a_page(&opened, "the enrolment link");
    let seed = secret_on(&opened.text);
    let origin = browser_origin(&opened, &own);
    let confirmed = http_with(
        &service,
        "POST",
        &link,
        &[("Origin", &origin)],
        Some(&format!("code={}", right_code(&seed))),
    );
    assert_eq!(
        confirmed.status, 200,
        "the browser's own confirmation (Origin {origin}): {}",
        confirmed.text
    );
    // sign-in: the request's page, then its form, as the browser sends it
    let shown = http(&service, "GET", "/approve/APR-000001", None);
    let origin = browser_origin(&shown, &own);
    let signed = http_with(
        &service,
        "POST",
        "/approve/APR-000001",
        &[("Origin", &origin)],
        Some(&format!("actor=owner&code={}", next_code(&seeds["owner"]))),
    );
    assert_eq!(
        signed.status, 303,
        "the browser's own sign-in (Origin {origin}): {}",
        signed.text
    );
    let cookie = signed
        .headers
        .get("set-cookie")
        .cloned()
        .unwrap_or_default();
    let cookie = cookie.split(';').next().unwrap_or_default().to_string();
    // the decision: the signed-in page, then its form, as the browser sends it
    let page = http_with(
        &service,
        "GET",
        "/approve/APR-000001",
        &[("Cookie", &cookie)],
        None,
    );
    assert_a_page(&page, "the request, signed in");
    let start = page
        .text
        .find("name=\"form\" value=\"")
        .map_or(0, |i| i + 19);
    let form: String = page.text[start..]
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    let origin = browser_origin(&page, &own);
    let decided = http_with(
        &service,
        "POST",
        "/approve/APR-000001/decision",
        &[("Cookie", &cookie), ("Origin", &origin)],
        Some(&format!("form={form}&decision=approve")),
    );
    assert_eq!(
        decided.status, 200,
        "the browser's own decision (Origin {origin}): {}",
        decided.text
    );
    // another site's form, and a page in a sandbox ("null"), are still refused
    for foreign in ["https://evil.example", "null"] {
        let refused = http_with(
            &service,
            "POST",
            "/approve/APR-000001",
            &[("Origin", foreign)],
            Some(&format!("actor=owner&code={}", next_code(&seeds["owner"]))),
        );
        assert_eq!(refused.status, 403, "Origin {foreign}: {}", refused.text);
    }
}

/// A person decides on S$1,234.00 at 17:38 by the shop's clock, not on 123400 at 09:38: on the page and in `tql`'s table, with
/// what was sent beside it. A currency whose places nobody here knows is not guessed at.
#[tokio::test]
async fn a_request_says_money_and_time_as_a_person_does() {
    let (db, service, owner, seeds, _folder) = shop_with_request().await;
    let agent = db.credential("mei-agent").await;
    for line in [
        "account add --code CASH --name Till-at-Bugis --kind money --currency SGD --key c1",
        "account add --code BANK --name Bank --kind money --currency SGD --allow-negative true --key c2",
        "account add --code ODD --name Odd --kind money --currency XTS --key c3",
        "account add --code ODD-2 --name Odd-two --kind money --currency XTS --allow-negative true --key c4",
        "rule set --code every --applies-to group:journal --effect approval --fact amount_minor --currency SGD --over 100 \
         --roles manager --key c5",
        "rule set --code odd --applies-to group:journal --effect approval --fact amount_minor --currency XTS --over 1 \
         --roles manager --key c6",
    ] {
        let words: Vec<&str> = line.split_whitespace().collect();
        let (code, _, text) = tql(&service, &owner, &words);
        assert_eq!(code, 0, "{line}: {text}");
    }
    let ask = |currency: &str, to: &str, from: &str, key: &str| {
        let line = format!(
            "journal post --kind money --line account={to},amount_minor=123400,currency={currency} \
             --line account={from},amount_minor=-123400,currency={currency} --effective-at 2026-12-20T09:38:23.849885+00:00 --key {key}"
        );
        let words: Vec<&str> = line.split_whitespace().collect();
        let (code, reply, text) = tql(&service, &agent, &words);
        assert_eq!(code, 3, "{text}");
        reply["error"]["facts"]["request"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let known = ask("SGD", "CASH", "BANK", "m1");
    let odd = ask("XTS", "ODD", "ODD-2", "m2");
    let (_, _, page) = session(&service, &known, "owner", &next_code(&seeds["owner"]));
    for said in [
        "<b>S$1,234.00</b>",
        "<b>-S$1,234.00</b>",
        "20 December 2026, 17:38",
        "Till-at-Bugis",
    ] {
        assert!(page.text.contains(said), "{said}: {}", page.text);
    }
    assert!(
        page.text.contains(">123400<") && page.text.contains("09:38:23.849885"),
        "as sent, beside it: {}",
        page.text
    );
    let waits = page
        .text
        .split("It waits until ")
        .nth(1)
        .unwrap_or_default();
    assert!(
        !waits.starts_with("20") || waits[..6].contains(' '),
        "in words: {waits}"
    );
    // tql's table, and the words are in the answer for whoever draws one
    let (_, reply, _) = tql(&service, &owner, &["approval", "get", "--request", &known]);
    assert_eq!(
        reply["result"]["said"]["lines"][0]["amount_minor"]["$said"], "S$1,234.00",
        "{reply}"
    );
    assert_eq!(
        reply["result"]["inputs"]["lines"][0]["amount_minor"], 123400,
        "what was sent is as it was"
    );
    let table = Command::new(program("tql"))
        .args(["approval", "get", "--request", &known, "--output", "table"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &owner)
        .output()
        .unwrap();
    let table = String::from_utf8_lossy(&table.stdout).to_string();
    assert!(
        table.contains("S$1,234.00 (123400)") && table.contains("CASH (Till-at-Bugis)"),
        "{table}"
    );
    let (_, reply, _) = tql(&service, &owner, &["approval", "get", "--request", &odd]);
    assert!(
        reply["result"]["said"]["lines"][0]
            .get("amount_minor")
            .is_none(),
        "not guessed: {reply}"
    );
}

/// Every decimal input of a command is money or an amount of goods: a new one is decided on before it reaches the page.
#[test]
fn every_decimal_input_is_money_or_goods() {
    fn walk(command: &str, inputs: &[ledger_api::InputSpec], unknown: &mut Vec<String>) {
        for input in inputs {
            let name = input.name.as_str();
            if input.kind == ledger_api::InputKind::Decimal
                && ledger_gate::said::MONEY.contains(&name)
                    == ledger_gate::said::AMOUNTS_OF_GOODS.contains(&name)
            {
                unknown.push(format!("{command} {name}"));
            }
            walk(command, &input.fields, unknown);
        }
    }
    let mut unknown = Vec::new();
    for command in &support::registry().commands {
        walk(&command.name, &command.inputs, &mut unknown);
    }
    assert_eq!(unknown, Vec::<String>::new());
}

#[tokio::test]
async fn a_secret_moved_to_another_persons_row_signs_no_one_in() {
    // the seal is bound to its person: a row copied in the database opens for no one else
    let (db, service, _owner, seeds, _folder) = shop_with_request().await;
    sqlx::query(
        "update foundation.sign_in_code o set secret_sealed = m.secret_sealed, last_step = 0 \
           from foundation.sign_in_code m, foundation.actor ma, foundation.actor oa \
          where ma.id = m.actor_id and ma.code = 'mei' and oa.id = o.actor_id and oa.code = 'owner'")
        .execute(&db.owner).await.unwrap();
    let refused = sign_in(&service, "APR-000001", "owner", &next_code(&seeds["mei"]));
    assert_eq!(refused.status, 401, "{}", refused.text);
}

#[tokio::test]
async fn the_database_counts_each_code_once_and_keeps_the_lock_whoever_asks() {
    // level 1, past the gate: the service role cannot read the sessions; the database refuses a step already used and
    // a right step while the person is locked out, and says nothing of a locked-out person's secret
    let (db, _service, _owner, _seeds, _folder) = shop_with_request().await;
    let read = sqlx::query("select count(*) from foundation.page_session")
        .fetch_one(&db.app)
        .await;
    let problem = read.err().map(|e| e.to_string()).unwrap_or_default();
    assert!(problem.contains("permission denied"), "{problem}");
    let business: String = sqlx::query_scalar("select id::text from foundation.business")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let last: i64 = sqlx::query_scalar(
        "select s.last_step from foundation.sign_in_code s join foundation.actor a on a.id = s.actor_id \
          where a.code = 'owner'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    let record = |step: i64| {
        let (app, business) = (db.app.clone(), business.clone());
        async move {
            let mut tx = app.begin().await.unwrap();
            sqlx::query("select set_config('ledger.business_id', $1, true)")
                .bind(&business)
                .execute(&mut *tx)
                .await
                .unwrap();
            let said: String = sqlx::query_scalar("select foundation.record_sign_in('owner', $1)")
                .bind(step)
                .fetch_one(&mut *tx)
                .await
                .unwrap();
            let of: String = sqlx::query_scalar("select status || coalesce(length(secret_sealed)::text, '') from foundation.sign_in_code_of('owner')")
                .fetch_one(&mut *tx)
                .await
                .unwrap();
            tx.commit().await.unwrap();
            (said, of)
        }
    };
    assert_eq!(record(last).await.0, "wrong", "a step already used");
    assert_eq!(record(last + 1).await.0, "ok");
    assert_eq!(record(last + 1).await.0, "wrong", "once, whoever asks");
    sqlx::query("update foundation.sign_in_code set locked_until = clock_timestamp() + interval '15 minutes'")
        .execute(&db.owner)
        .await
        .unwrap();
    let (said, of) = record(last + 5).await;
    assert_eq!(said, "locked", "a right step while locked out");
    assert_eq!(of, "locked", "nothing of the secret while locked out");
}

// ---- part 3, the link (APR-013) ----

const PUBLIC: &str = "https://ledger.bugis.lan:7443";

/// One JSON-RPC call to `/mcp`, as a credential.
fn mcp_call(service: &Service, credential: &str, tool: &str, arguments: Value) -> Value {
    let address = service.url.trim_start_matches("http://");
    let body = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": tool, "arguments": arguments}})
    .to_string();
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let head = format!(
        "POST /mcp HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nAuthorization: Bearer {credential}\r\n\
         Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body.as_bytes()).unwrap();
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    let text = answer.split_once("\r\n\r\n").map_or("", |(_, t)| t);
    serde_json::from_str(text).unwrap_or(Value::Null)
}

#[tokio::test]
async fn a_held_answer_carries_the_link_when_the_address_is_set() {
    // APR-013
    let (db, service, owner, _seeds, _folder, held) = shop_with_request_at(Some(PUBLIC)).await;
    let link = format!("{PUBLIC}/approve/APR-000001");
    assert_eq!(
        held["error"]["facts"]["approval_url"],
        link.as_str(),
        "the first hold: {held}"
    );
    let agent = db.credential("mei-agent").await;
    let again = [
        "journal",
        "post",
        "--kind",
        "quantity",
        "--key",
        "sale-1",
        "--line",
        "account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-3",
        "--line",
        "account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=3",
    ];
    let (code, reply, text) = tql(&service, &agent, &again);
    assert_eq!(code, 3, "{text}");
    assert_eq!(
        reply["error"]["facts"]["approval_url"],
        link.as_str(),
        "sent again with its key: {reply}"
    );
    // tql's words for a person
    let shown = Command::new(program("tql"))
        .args(["--output", "table"])
        .args(again)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &agent)
        .output()
        .unwrap();
    let words = String::from_utf8_lossy(&shown.stdout);
    assert!(words.contains(&format!("approve at {link}")), "{words}");
    // over MCP
    let result = mcp_call(
        &service,
        &agent,
        "journal_post",
        serde_json::json!({
        "kind": "quantity", "key": "mcp-1", "lines": [
            {"account": "LOC-BUGIS", "sku": "SHOE-38-BLK", "quantity": "-4"},
            {"account": "BND-CUSTOMERS", "sku": "SHOE-38-BLK", "quantity": "4"}]}),
    );
    let facts = &result["result"]["structuredContent"]["error"]["facts"];
    assert_eq!(
        facts["approval_url"],
        format!("{PUBLIC}/approve/APR-000002").as_str(),
        "over MCP: {result}"
    );
    // an enrolment link is whole too
    let (code, reply, text) = tql(
        &service,
        &owner,
        &["signin", "enrol", "--actor", "kim", "--key", "whole-1"],
    );
    assert_eq!(code, 0, "{text}");
    let whole = reply["result"]["link"].as_str().unwrap_or_default();
    assert!(
        whole.starts_with(&format!("{PUBLIC}/approve/enrol/"))
            && whole.len() == PUBLIC.len() + 15 + 64,
        "{whole}"
    );
}

#[tokio::test]
async fn a_public_address_with_more_than_https_and_a_host_stops_the_service() {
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
    for bad in [
        "http://ledger.bugis.lan:7443",
        "ledger.bugis.lan",
        "https://",
        "https://ledger.bugis.lan:7443/approve",
        "https://mei@example.com",
        "https://ledger.bugis.lan?x=1",
        "https://ledger.bugis.lan:0",
        "https://ledger.bugis.lan:99999",
        "https://ledger bugis.lan",
    ] {
        let out = service_command(&db)
            .env("LEDGER_PUBLIC_URL", bad)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(78), "{bad}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("LEDGER_PUBLIC_URL"),
            "{bad}"
        );
    }
    // a trailing slash is taken, and links have no double slash
    let mut command = service_command(&db);
    command.env("LEDGER_PUBLIC_URL", format!("{PUBLIC}/"));
    let folder = tempfile_dir::Dir::new();
    command.env("LEDGER_PAGE_KEY_FILE", key_file(folder.path(), KEY));
    let service = Service::start_from(command, Stdio::null());
    let owner = db.credential("owner").await;
    let (code, reply, text) = tql(
        &service,
        &owner,
        &["signin", "enrol", "--actor", "owner", "--key", "s1"],
    );
    assert_eq!(code, 0, "{text}");
    assert!(
        reply["result"]["link"]
            .as_str()
            .unwrap_or_default()
            .starts_with(&format!("{PUBLIC}/approve/enrol/")),
        "{reply}"
    );
}

// "Connect my agent" (M8, task T14d; decision 0019, point 8). A person signs in on the page at `/connect` with their
// name and a code, as on a request's page, and makes a key for an agent that works for them: shown once, on the page,
// never in the event. Only a person makes a key this way, and only for their own agent. Written before the code.

/// Sign in on the connect page.
fn connect_sign_in(service: &Service, actor: &str, code: &str) -> Answer {
    http_with(
        service,
        "POST",
        "/connect",
        &[],
        Some(&format!("actor={actor}&code={code}")),
    )
}

/// The connect page's session cookie, as the page set it, and the form's token from the page it leads to.
fn connect_session(service: &Service, actor: &str, code: &str) -> (String, String, Answer) {
    let signed = connect_sign_in(service, actor, code);
    assert_eq!(signed.status, 303, "{actor} signs in: {}", signed.text);
    assert_eq!(
        signed.headers.get("location").map(String::as_str),
        Some("/connect")
    );
    let set = signed
        .headers
        .get("set-cookie")
        .cloned()
        .unwrap_or_default();
    for part in [
        "Path=/connect",
        "HttpOnly",
        "Secure",
        "SameSite=Strict",
        "Max-Age=600",
    ] {
        assert!(set.contains(part), "the cookie has {part}: {set}");
    }
    let cookie = set.split(';').next().unwrap_or_default().to_string();
    assert!(cookie.starts_with("ledger_page="), "{set}");
    let page = http_with(service, "GET", "/connect", &[("Cookie", &cookie)], None);
    assert_eq!(page.status, 200, "{}", page.text);
    assert_a_page(&page, "the connect page, signed in");
    let form = connect_form(&page);
    (cookie, form, page)
}

/// What the form that makes a key sends of its own: the session's token, and the word that lets one form make one key. A page
/// without that form has the token alone.
fn connect_form(page: &Answer) -> String {
    let hidden = |name: &str| -> String {
        let field = format!("name=\"{name}\" value=\"");
        page.text
            .split_once(&field)
            .map_or(String::new(), |(_, rest)| {
                rest.chars().take_while(char::is_ascii_hexdigit).collect()
            })
    };
    match hidden("once") {
        once if once.is_empty() => hidden("form"),
        once => format!("{}&once={once}", hidden("form")),
    }
}

fn connect_key(service: &Service, cookie: &str, form: &str, agent: &str) -> Answer {
    http_with(
        service,
        "POST",
        "/connect/key",
        &[("Cookie", cookie)],
        Some(&format!("form={form}&agent={agent}")),
    )
}

/// The key a page shows, if it shows one.
fn key_on(page: &str) -> Option<String> {
    let start = page.find("tqk1_")?;
    let key: String = page[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    ledger_control::parse(&key).map(|_| key.clone())
}

async fn credentials(db: &TestDb) -> i64 {
    count(db, "select count(*) from foundation.credential").await
}

#[tokio::test]
async fn a_person_makes_a_key_for_their_own_agent_shown_once() {
    // CON-001
    let (db, service, owner, seeds, _folder) = shop_with_request().await;
    let before = credentials(&db).await;
    let (cookie, form, page) = connect_session(&service, "mei", &next_code(&seeds["mei"]));
    assert!(
        page.text.contains("mei-agent"),
        "the page names the agent that works for mei: {}",
        page.text
    );
    assert!(
        key_on(&page.text).is_none(),
        "no key before it is asked for"
    );
    let shown = connect_key(&service, &cookie, &form, "");
    assert_eq!(shown.status, 200, "{}", shown.text);
    assert_a_page(&shown, "the key, shown once");
    let key = key_on(&shown.text).expect("the page shows the agent's key");
    assert_eq!(credentials(&db).await, before + 1, "one credential made");
    // the key is the agent's: it acts as mei-agent, for mei
    let (code, me, text) = tql(&service, &key, &["actor", "me"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(me["result"]["actor"], "mei-agent", "{me}");
    assert_eq!(me["result"]["for"], "mei", "{me}");
    // the record names the person who made it and the agent, never the key
    let event = last_event(&service, &owner);
    assert_eq!(event["command"], "credential.connect", "{event}");
    assert_eq!(event["actor"], "mei", "{event}");
    assert_eq!(event["inputs"]["agent"], "mei-agent", "{event}");
    let (_, secret) = ledger_control::parse(&key).unwrap();
    let (_, _, everything) = tql(&service, &owner, &["event", "list", "--limit", "1000"]);
    assert!(
        !everything.contains(secret),
        "the key's secret is in no event"
    );
    // shown once: the page again shows no key
    let again = http_with(&service, "GET", "/connect", &[("Cookie", &cookie)], None);
    assert_eq!(again.status, 200, "{}", again.text);
    assert!(key_on(&again.text).is_none(), "{}", again.text);
    // the same form sent again, by a page loaded anew or a second press, makes no second key, and says so (finding of M8)
    let same = connect_key(&service, &cookie, &form, "");
    assert_eq!(same.status, 409, "{}", same.text);
    assert!(
        same.text.contains("has made its key already")
            && same.text.contains("<a href=\"/connect\">")
            && key_on(&same.text).is_none(),
        "{}",
        same.text
    );
    assert_eq!(credentials(&db).await, before + 1, "one form, one key");
    assert_eq!(
        connect_key(&service, &cookie, form.split('&').next().unwrap(), "").status,
        403,
        "a form without its word makes none"
    );
    // asked again on the page as it is now, a new key, and the first still works until the owner revokes it. A name as a phone
    // writes it, with a capital, is the same agent
    let second = connect_key(&service, &cookie, &connect_form(&again), "Mei-agent");
    assert_eq!(second.status, 200, "{}", second.text);
    let key2 = key_on(&second.text).expect("a second key");
    assert_ne!(key, key2);
    assert_eq!(credentials(&db).await, before + 2);
    assert_eq!(tql(&service, &key, &["actor", "me"]).0, 0);
    assert_eq!(tql(&service, &key2, &["actor", "me"]).0, 0);
}

/// A person with two agents chooses one, and none is chosen for them; the owner without an agent is told how to add one (M8).
#[tokio::test]
async fn which_agent_is_a_choice() {
    let (_db, service, owner, seeds, _folder) = shop_with_request().await;
    let (_, _, page) = connect_session(&service, "owner", &next_code(&seeds["owner"]));
    assert!(
        page.text
            .contains("tql actor add --code owner-agent --kind agent --for owner"),
        "{}",
        page.text
    );
    let second = [
        "actor", "add", "--code", "mei-two", "--kind", "agent", "--for", "mei", "--key", "two",
    ];
    let (code, _, text) = tql(&service, &owner, &second);
    assert_eq!(code, 0, "{text}");
    let (cookie, form, page) = connect_session(&service, "mei", &next_code(&seeds["mei"]));
    for choice in [
        "<select id=\"agent\" name=\"agent\" required>",
        "<option value=\"\">Choose one</option>",
        "<option>mei-agent</option>",
        "<option>mei-two</option>",
    ] {
        assert_eq!(
            page.text.matches(choice).count(),
            1,
            "{choice}: {}",
            page.text
        );
    }
    let made = connect_key(&service, &cookie, &form, "mei-two");
    assert!(
        made.text.contains("The key of <b>mei-two</b>"),
        "{}",
        made.text
    );
}

#[tokio::test]
async fn only_a_person_makes_a_key_and_only_for_their_own_agent() {
    // CON-002
    let (db, service, owner, seeds, _folder) = shop_with_request().await;
    // an agent never makes a key, through tql or MCP, for itself or another
    let agent = db.credential("mei-agent").await;
    // counted after the agent's own test key, which the test writes itself
    let before = credentials(&db).await;
    for asked in [
        vec!["credential", "connect"],
        vec!["credential", "connect", "--agent", "mei-agent"],
    ] {
        let (code, reply, text) = tql(&service, &agent, &asked);
        assert_eq!(code, 5, "an agent is refused: {text}");
        assert_eq!(reply["error"]["code"], "forbidden", "{reply}");
    }
    let tool = mcp_call(
        &service,
        &agent,
        "credential_connect",
        serde_json::json!({}),
    );
    assert_eq!(tool["result"]["isError"], true, "{tool}");
    assert_eq!(credentials(&db).await, before, "nothing made by the agent");
    // a person with no role makes no key: connecting is in the group `self`, which a role gives
    let (cookie, form, _) = connect_session(&service, "kim", &next_code(&seeds["kim"]));
    // no agent works for kim, so the page offers no form; a post made by hand still carries the session's own token, and a word
    assert!(form.is_empty(), "a page with no agent has no form");
    let form = format!(
        "{}&once={}",
        ledger_gate::page_form_of(cookie.trim_start_matches("ledger_page=")),
        "0a".repeat(16)
    );
    let no_role = connect_key(&service, &cookie, &form, "");
    assert_eq!(no_role.status, 403, "{}", no_role.text);
    assert!(
        !no_role.text.contains("not the page's own"),
        "refused by the gate, not by the form: {}",
        no_role.text
    );
    assert!(key_on(&no_role.text).is_none());
    let (code, _, text) = tql(
        &service,
        &owner,
        &[
            "role", "grant", "--actor", "kim", "--role", "staff", "--units", "ROOT", "--key", "k0",
        ],
    );
    assert_eq!(code, 0, "{text}");
    // a person with no agent: told so, nothing made
    let page = http_with(&service, "GET", "/connect", &[("Cookie", &cookie)], None);
    assert!(
        page.text.contains("No agent works for you"),
        "{}",
        page.text
    );
    let none = connect_key(&service, &cookie, &form, "");
    assert_eq!(none.status, 400, "{}", none.text);
    assert!(key_on(&none.text).is_none());
    assert_eq!(credentials(&db).await, before);
    // another person's agent: refused, nothing made
    let (code, _, text) = tql(
        &service,
        &owner,
        &[
            "actor",
            "add",
            "--code",
            "kim-agent",
            "--kind",
            "agent",
            "--for",
            "kim",
            "--key",
            "k1",
        ],
    );
    assert_eq!(code, 0, "{text}");
    let (code, _, text) = tql(
        &service,
        &owner,
        &[
            "role",
            "grant",
            "--actor",
            "kim-agent",
            "--role",
            "assistant-agent",
            "--units",
            "ROOT",
            "--key",
            "k2",
        ],
    );
    assert_eq!(code, 0, "{text}");
    let (mei_cookie, mei_form, _) = connect_session(&service, "mei", &next_code(&seeds["mei"]));
    let other = connect_key(&service, &mei_cookie, &mei_form, "kim-agent");
    assert_eq!(other.status, 403, "{}", other.text);
    assert!(key_on(&other.text).is_none());
    assert_eq!(credentials(&db).await, before);
    // kim, now with an agent, makes its key
    let mine = connect_key(&service, &cookie, &form, "kim-agent");
    assert_eq!(mine.status, 200, "{}", mine.text);
    let key = key_on(&mine.text).expect("kim's agent's key");
    let (code, me, _) = tql(&service, &key, &["actor", "me"]);
    assert_eq!(code, 0);
    assert_eq!(me["result"]["actor"], "kim-agent", "{me}");
    assert_eq!(credentials(&db).await, before + 1);
}

#[tokio::test]
async fn a_connect_sign_in_serves_the_connect_page_only() {
    // CON-003
    let (db, service, _owner, seeds, _folder) = shop_with_request().await;
    let before = credentials(&db).await;
    let mei = &seeds["mei"];
    // a wrong code: the same refusal as the request's page, nothing made
    let wrong = connect_sign_in(&service, "mei", &wrong_code(mei));
    assert_eq!(wrong.status, 401, "{}", wrong.text);
    assert!(wrong.text.contains(REFUSED), "{}", wrong.text);
    // a request's session (the owner's) does not open the connect page, nor make a key
    let (request_cookie, request_form, _) =
        session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    let page = http_with(
        &service,
        "GET",
        "/connect",
        &[("Cookie", &request_cookie)],
        None,
    );
    assert!(
        page.text.contains("name=\"code\"") && !page.text.contains("Signed in as"),
        "a request's session shows the sign-in form here: {}",
        page.text
    );
    let made = connect_key(&service, &request_cookie, &request_form, "");
    assert_eq!(made.status, 401, "{}", made.text);
    // the connect session does not open a request
    let (cookie, form, _) = connect_session(&service, "mei", &next_code(mei));
    let request = http_with(
        &service,
        "GET",
        "/approve/APR-000001",
        &[("Cookie", &cookie)],
        None,
    );
    assert!(
        !request.text.contains("/decision\"") && request.text.contains("name=\"code\""),
        "the connect session shows a request's sign-in form, not its decision: {}",
        request.text
    );
    // without the form's token, or from another site: refused
    let no_form = http_with(
        &service,
        "POST",
        "/connect/key",
        &[("Cookie", &cookie)],
        Some("agent="),
    );
    assert_eq!(no_form.status, 403, "{}", no_form.text);
    // all else as it should be, so that nothing but the token refuses it
    let borrowed = format!("{request_form}&once={}", "a".repeat(32));
    let not_its_own = connect_key(&service, &cookie, &borrowed, "");
    assert_eq!(
        not_its_own.status, 403,
        "another session's form token: {}",
        not_its_own.text
    );
    let elsewhere = http_with(
        &service,
        "POST",
        "/connect/key",
        &[("Cookie", &cookie), ("Origin", "https://elsewhere.example")],
        Some(&format!("form={form}&agent=")),
    );
    assert_eq!(elsewhere.status, 403, "{}", elsewhere.text);
    assert_eq!(credentials(&db).await, before, "nothing made");
}

/// The page names every rule that holds the request, each in its words, one that began to hold since among them; and
/// the press that found it says that the request waits still (M8).
#[tokio::test]
async fn the_page_names_every_rule_that_holds_it() {
    let (db, service, owner, seeds, _folder) = shop_with_request().await;
    let (code, _, text) = tql(
        &service,
        &owner,
        &[
            "rule",
            "set",
            "--code",
            "sale.any",
            "--applies-to",
            "group:journal",
            "--effect",
            "approval",
            "--fact",
            "quantity",
            "--over",
            "1",
            "--roles",
            "manager",
            "--key",
            "late-rule",
        ],
    );
    assert_eq!(code, 0, "{text}");
    let (cookie, form, page) =
        session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    assert!(
        page.text.contains("sale.big") && !page.text.contains("sale.any"),
        "{}",
        page.text
    );
    let pressed = decide(&service, "APR-000001", &cookie, &form, "approve");
    assert_eq!(pressed.status, 409, "{}", pressed.text);
    assert!(
        pressed.text.contains("sale.any") && pressed.text.contains("Not approved yet"),
        "{}",
        pressed.text
    );
    let (status, rules): (String, Vec<String>) =
        sqlx::query_as("select status, rules from control.pending_command")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(status, "pending");
    assert_eq!(rules, ["sale.big", "sale.any"]);
    // the same session reads the request again: both rules, in their words
    let again = http_with(
        &service,
        "GET",
        "/approve/APR-000001",
        &[("Cookie", &cookie)],
        None,
    );
    assert!(
        again.text.contains("sale.big") && again.text.contains("sale.any"),
        "{}",
        again.text
    );
}

/// The page says in words that a request is for another day, and the agent's own person decides it there (M8).
#[tokio::test]
async fn the_page_says_the_day_and_the_agents_person_decides() {
    let (db, service, _owner, seeds, _folder) = shop_with_request().await;
    let agent = db.credential("mei-agent").await;
    let (code, reply, text) = tql(
        &service,
        &agent,
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--key",
            "july",
            "--effective-at",
            "2026-07-09T10:00:00+08:00",
            "--line",
            "account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=1",
            "--line",
            "account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-1",
        ],
    );
    assert_eq!(code, 3, "{text}");
    let request = reply["error"]["facts"]["request"].as_str().unwrap();
    let (cookie, form, page) = session(&service, request, "mei", &next_code(&seeds["mei"]));
    assert!(
        page.text.contains("To be recorded for 9 July 2026, "),
        "{}",
        page.text
    );
    // on a phone the inputs are longer than the screen: the reason and the day stand above them
    let sent = page.text.find("<th>When").unwrap();
    for first in [
        "It waits, because of: <b>an agent&#39;s entry for another day than today</b>",
        "To be recorded for 9 July 2026, ",
    ] {
        assert!(
            page.text.find(first).unwrap() < sent,
            "{first}: {}",
            page.text
        );
    }
    let done = decide(&service, request, &cookie, &form, "approve");
    assert_eq!(done.status, 200, "{}", done.text);
    let recorded = "select count(*) from kernel.event where command = 'journal.post' and approved_by is not null \
                      and inputs ->> 'effective_at' like '2026-07-09%'";
    assert_eq!(count(&db, recorded).await, 1);
}

/// The page an owner reads before pressing Approve says the rule's sentence, not what the program worked out (M8).
#[tokio::test]
async fn the_page_says_the_rules_sentence() {
    let (_db, service, owner, seeds, _folder) = shop_with_request().await;
    let set = |words: Option<&str>, key: &str| {
        let mut step = vec![
            "rule",
            "set",
            "--code",
            "sale.big",
            "--applies-to",
            "group:journal",
            "--effect",
            "approval",
            "--condition",
            "lines.any(l, l.quantity * 100 > 200)",
            "--roles",
            "manager",
            "--key",
            key,
        ];
        step.extend(words.iter().flat_map(|words| ["--words", *words]));
        let (code, _, text) = tql(&service, &owner, &step);
        assert_eq!(code, 0, "{text}");
    };
    // a sentence that says less than its rule: both are there, what the rule does one tap away
    set(Some("more than 2 pairs <at once>"), "w1");
    let (cookie, _, page) = session(&service, "APR-000001", "mei", &next_code(&seeds["mei"]));
    assert!(
        page.text
            .contains("It waits, because of: <b>more than 2 pairs &lt;at once&gt;</b>")
            && page.text.contains("sale.big"),
        "{}",
        page.text
    );
    let (open, closed) = page
        .text
        .split_once("<details><summary>The rule, word for word</summary>")
        .unwrap_or_else(|| panic!("the rule itself is not there: {}", page.text));
    assert!(!open.contains(" times "), "{open}");
    let (closed, after) = closed.split_once("</details>").unwrap();
    assert!(closed.contains(" times 100 is over 200"), "{closed}");
    assert!(!after.contains(" times "), "{after}");
    // set again without a sentence: the old one would lie, so what the rule does is said
    set(None, "w2");
    let page = http_with(
        &service,
        "GET",
        "/approve/APR-000001",
        &[("Cookie", &cookie)],
        None,
    );
    assert!(!page.text.contains("more than 2 pairs"), "{}", page.text);
    assert!(page.text.contains(" times "), "{}", page.text);
}

/// The connect page lists the keys that work, a person's and their agents', and takes one back; never a key itself; a
/// form without the page's token, or another person's key, takes back nothing (M8).
#[tokio::test]
async fn a_lost_key_is_taken_back_on_the_connect_page() {
    let (db, service, _owner, seeds, _folder) = shop_with_request().await;
    let agent = db.credential("mei-agent").await;
    let owners = db.credential("owner").await;
    let id = |key: &str| ledger_control::parse(key).unwrap().0.to_string();
    let (cookie, form, page) = connect_session(&service, "mei", &next_code(&seeds["mei"]));
    assert!(
        page.text.contains(&id(&agent)) && page.text.contains("Take back"),
        "{}",
        page.text
    );
    assert!(
        !page.text.contains(&id(&owners)),
        "only their own: {}",
        page.text
    );
    assert!(key_on(&page.text).is_none(), "never a key: {}", page.text);
    assert!(!page.text.contains("resting"), "{}", page.text);
    // a key that guessed says so beside itself, to its agent's person, on this page and in no task of theirs
    let signed = format!("Bearer {agent}");
    for n in 0..30 {
        http_with(
            &service,
            "GET",
            &format!("/no-{n}"),
            &[("Authorization", &signed)],
            None,
        );
    }
    let page = http_with(&service, "GET", "/connect", &[("Cookie", &cookie)], None);
    assert!(
        page.text.contains("resting until ")
            && page.text.contains(": it tried 30 different addresses"),
        "{}",
        page.text
    );
    // its last use stands there by the shop's own clock, eight hours ahead of UTC, as the rest of the page has its days
    let used: String = sqlx::query_scalar(
        "select to_char(last_used_hour at time zone 'Asia/Singapore', 'FMDD FMMonth YYYY, \"after\" HH24:MI') \
           from foundation.credential where last_used_hour is not null and replace(id::text, '-', '') = $1",
    )
    .bind(id(&agent))
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(
        page.text
            .contains(&format!("<td data-name=\"Last used\">{used}</td>"))
            && !page.text.contains("UTC"),
        "{used}: {}",
        page.text
    );
    let (_, tasks, _) = tql(&service, &db.credential("mei").await, &["task", "list"]);
    assert!(!tasks.to_string().contains("mei-agent"), "{tasks}");
    let take = |form: &str, credential: &str| {
        http_with(
            &service,
            "POST",
            "/connect/takeback",
            &[("Cookie", &cookie)],
            Some(&format!("form={form}&credential={credential}")),
        )
    };
    assert_eq!(take(&"0".repeat(64), &id(&agent)).status, 403);
    assert_eq!(take(&form, &id(&owners)).status, 400);
    let agent = db.credential("mei-agent").await;
    let (code, _, text) = tql(&service, &agent, &["actor", "me"]);
    assert_eq!(code, 0, "it works still: {text}");
    // the first press asks once more, and says what stops: nothing has ended yet
    let asked = take(&form, &id(&agent));
    assert_eq!(asked.status, 200, "{}", asked.text);
    assert_a_page(&asked, "asked once more");
    assert!(
        asked.text.contains("Your agent <b>mei-agent</b>") && asked.text.contains(">Keep it</a>"),
        "{}",
        asked.text
    );
    let (code, _, text) = tql(&service, &agent, &["actor", "me"]);
    assert_eq!(code, 0, "asking ends nothing: {text}");
    let sure = format!("{form}&sure=yes");
    let done = take(&sure, &id(&agent));
    assert_eq!(done.status, 200, "{}", done.text);
    assert_a_page(&done, "taken back");
    assert!(done.text.contains("<a href=\"/connect\">"), "{}", done.text);
    let (code, _, _) = tql(&service, &agent, &["actor", "me"]);
    assert_ne!(code, 0, "it works no more");
    // the button pressed twice says the same; and to be asked about one that is gone is to be told so
    assert_eq!(take(&sure, &id(&agent)).status, 200);
    assert_eq!(take(&form, &id(&agent)).status, 400);
    assert_eq!(
        take(&sure, &id(&owners)).status,
        400,
        "another's key, whatever is sent"
    );
}

/// Whether an answer is the sign-in and shows nothing of the request.
fn asks_to_sign_in(answer: &Answer) -> bool {
    answer.status == 401 && answer.text.contains("Sign in") && !answer.text.contains("journal.post")
}

fn shows_the_request(service: &Service, cookie: &str) -> bool {
    http_with(
        service,
        "GET",
        "/approve/APR-000001",
        &[("Cookie", cookie)],
        None,
    )
    .text
    .contains("journal.post")
}

/// A sign-in taken away ends the sessions it had opened, at once: the form that was already on the lost phone decides
/// nothing. Another person's stays (M8). Red on main: the request is approved.
#[tokio::test]
async fn a_revoked_sign_in_ends_its_open_sessions() {
    let (_db, service, owner, seeds, _folder) = shop_with_request().await;
    let (cookie, form, _) = session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    let (hers, _, _) = session(&service, "APR-000001", "mei", &next_code(&seeds["mei"]));
    assert!(shows_the_request(&service, &cookie) && shows_the_request(&service, &hers));
    let (code, _, text) = tql(
        &service,
        &owner,
        &["signin", "revoke", "--actor", "owner", "--key", "rv1"],
    );
    assert_eq!(code, 0, "{text}");
    let late = decide(&service, "APR-000001", &cookie, &form, "approve");
    assert!(asks_to_sign_in(&late), "{}: {}", late.status, late.text);
    let (_, request, _) = tql(
        &service,
        &owner,
        &["approval", "get", "--request", "APR-000001"],
    );
    assert_eq!(request["result"]["status"], "pending", "{request}");
    assert!(!shows_the_request(&service, &cookie));
    assert!(shows_the_request(&service, &hers), "another person's stays");
}

/// The same when a new phone takes the old one's place; the link alone, not yet confirmed, ends nothing; and the new
/// phone signs in (M8). Red on main: the old session approves.
#[tokio::test]
async fn a_new_enrolment_ends_the_old_one_s_sessions() {
    let (_db, service, owner, seeds, _folder) = shop_with_request().await;
    let (cookie, form, _) = session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    let (hers, _, _) = session(&service, "APR-000001", "mei", &next_code(&seeds["mei"]));
    let link = enrol(&service, &owner, "owner", "new-phone");
    let seed = secret_on(&http(&service, "GET", &link, None).text);
    assert!(shows_the_request(&service, &cookie), "not yet replaced");
    let confirmed = http(
        &service,
        "POST",
        &link,
        Some(&format!("code={}", right_code(&seed))),
    );
    assert_eq!(confirmed.status, 200, "{}", confirmed.text);
    let late = decide(&service, "APR-000001", &cookie, &form, "approve");
    assert!(asks_to_sign_in(&late), "{}: {}", late.status, late.text);
    assert!(shows_the_request(&service, &hers), "another person's stays");
    let (cookie, form, _) = session(&service, "APR-000001", "owner", &next_code(&seed));
    let done = decide(&service, "APR-000001", &cookie, &form, "approve");
    assert_eq!(done.status, 200, "{}", done.text);
}

/// Who manages access at one shop finds their own enrolment in the list and nobody else's (M8). Red on main: everybody's.
#[tokio::test]
async fn a_role_at_one_shop_does_not_list_everybody_s_sign_in() {
    let (db, service, owner, _seeds, _folder) = shop_with_request().await;
    for line in [
        "unit add --code SHOP-A --name A --under ROOT --key d1",
        "role add --code door --name Door --for-kind person --key d2",
        "permission set --role door --resource group:access --scope unit --key d3",
        "role grant --actor kim --role door --units SHOP-A --key d4",
    ] {
        let arguments: Vec<&str> = line.split(' ').collect();
        let (code, _, text) = tql(&service, &owner, &arguments);
        assert_eq!(code, 0, "{line}: {text}");
    }
    let whose = |key: &str| -> Vec<Value> {
        enrolled(&service, key)
            .iter()
            .map(|row| row["actor"].clone())
            .collect()
    };
    assert_eq!(whose(&db.credential("kim").await), ["kim"]);
    assert_eq!(whose(&owner), ["kim", "mei", "owner"]);
}

/// An owner alone: a key decides nothing where there is a page and they are enrolled, as it may lie beside their agent's. The answer has
/// the link, the page says why it is theirs, and there it is decided.
#[tokio::test]
async fn who_is_alone_decides_on_the_page() {
    let (db, service, owner, seeds, _folder, _) =
        shop_with_request_at(Some("https://ledger.test:7443")).await;
    let run = |credential: &str, line: &str| -> (i32, Value) {
        let words: Vec<&str> = line.split(' ').collect();
        let (code, reply, _) = tql(&service, credential, &words);
        (code, reply)
    };
    for line in [
        "actor disable --actor mei --key o1",
        "rule set --code sale.big --applies-to group:journal --effect approval --fact quantity --over 2 --key o2",
        "actor add --code owner-agent --kind agent --for owner --key o3",
        "role grant --actor owner-agent --role back-office-agent --units ROOT --key o4",
    ] {
        let (code, reply) = run(&owner, line);
        assert_eq!(code, 0, "{line}: {reply}");
    }
    let agent = db.credential("owner-agent").await;
    let sale = "journal post --kind quantity --key sale-2 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-3 \
                --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=3";
    let (code, held) = run(&agent, sale);
    assert_eq!(code, 3, "{held}");
    assert_eq!(
        held["error"]["facts"]["approvers"],
        serde_json::json!(["owner"]),
        "{held}"
    );
    let number = held["error"]["facts"]["request"]
        .as_str()
        .unwrap()
        .to_string();
    let recorded = async || -> Vec<Value> {
        sqlx::query_scalar(
            "select coalesce(e.result -> 'nobody_else', 'null') from kernel.event e where e.idempotency_key <> 's6' and e.command = 'journal.post'",
        )
        .fetch_all(&db.owner)
        .await
        .unwrap()
    };
    let (code, by_key) = run(
        &owner,
        &format!("approval approve --request {number} --key d1"),
    );
    assert_eq!(code, 2, "{by_key}");
    assert_eq!(
        by_key["error"]["rule"]["id"], "approval.on-the-page",
        "{by_key}"
    );
    assert_eq!(
        by_key["error"]["facts"]["approval_url"],
        format!("https://ledger.test:7443/approve/{number}").as_str(),
        "{by_key}"
    );
    assert!(recorded().await.is_empty());
    let (cookie, form, page) = session(&service, &number, "owner", &next_code(&seeds["owner"]));
    assert!(
        page.text.contains("Nobody else here may approve it"),
        "{}",
        page.text
    );
    let done = decide(&service, &number, &cookie, &form, "approve");
    assert!(done.status < 400, "{}", done.text);
    assert_eq!(recorded().await, [serde_json::json!(true)]);
}

/// A command of `tql`, its words apart by single spaces: how it ended, and its answer.
fn words_of(service: &Service, credential: &str, line: &str) -> (i32, Value) {
    let words: Vec<&str> = line.split(' ').collect();
    let (code, reply, _) = tql(service, credential, &words);
    (code, reply)
}

/// The first sale of the shop asked for again, under another key: APR-000002. There are goods for both. `kim` owns the shop as well, so
/// that two people can decide at once.
async fn asked_twice() -> (TestDb, Service, HashMap<String, Vec<u8>>, tempfile_dir::Dir) {
    let (db, service, owner, seeds, folder) = shop_with_request().await;
    for line in [
        "journal post --kind quantity --key more --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=10 \
         --line account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-10",
        "role grant --actor kim --role owner --units ROOT --key too",
    ] {
        let (code, reply) = words_of(
            &service,
            &owner,
            &line.split_whitespace().collect::<Vec<_>>().join(" "),
        );
        assert_eq!(code, 0, "{line}: {reply}");
    }
    let agent = db.credential("mei-agent").await;
    let (code, held) = words_of(
        &service,
        &agent,
        "journal post --kind quantity --key sale-2 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-3 \
         --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=3",
    );
    assert_eq!(code, 3, "{held}");
    assert_eq!(held["error"]["facts"]["request"], "APR-000002", "{held}");
    (db, service, seeds, folder)
}

/// What the page's form says is booked and like it.
fn like_on(page: &Answer) -> String {
    let (_, rest) = page
        .text
        .split_once("name=\"like\" value=\"")
        .unwrap_or_else(|| panic!("the form names what is like it: {}", page.text));
    rest.split('"').next().unwrap_or_default().replace(' ', "+")
}

fn approve_with(service: &Service, request: &str, cookie: &str, form: &str, like: &str) -> Answer {
    http_with(
        service,
        "POST",
        &format!("/approve/{request}/decision"),
        &[("Cookie", cookie)],
        Some(&format!("form={form}&rules=1&like={like}&decision=approve")),
    )
}

const SOLD: &str =
    "select count(*) from kernel.event where command = 'journal.post' and approved_by is not null";

/// Two pages open, of one sale asked twice. Each says that the other waits; when one is approved, the page that doesn't know approves
/// nothing: it is shown again with what was booked, above everything it is about, and the next press decides.
#[tokio::test]
async fn a_page_that_does_not_say_what_was_booked_since_approves_nothing() {
    let (db, service, seeds, _folder) = asked_twice().await;
    let (one, two) = ("APR-000001", "APR-000002");
    let (cookie, form, first) = session(&service, one, "owner", &next_code(&seeds["owner"]));
    let (theirs, their_form, second) = session(&service, two, "kim", &next_code(&seeds["kim"]));
    for (page, other) in [(&first, two), (&second, one)] {
        let said = format!("<b>Like {other}, asked by mei-agent today at ");
        assert!(
            page.text.contains(&said) && page.text.contains(": it waits too.</b>"),
            "{}",
            page.text
        );
        assert_eq!(like_on(page), "", "nothing is booked");
    }
    let done = approve_with(&service, one, &cookie, &form, "");
    assert_eq!(done.status, 200, "{}", done.text);
    assert_eq!(count(&db, SOLD).await, 1);
    // pressed on the old page, twice
    for _ in 0..2 {
        let told = approve_with(&service, two, &theirs, &their_form, "");
        assert_eq!(told.status, 409, "{}", told.text);
        assert!(
            told.text.contains("one like it was booked since"),
            "{}",
            told.text
        );
        assert_eq!(like_on(&told), format!("{one}+*"));
        let said = told
            .text
            .find(&format!("<b>Like {one}, approved by owner today at "))
            .unwrap_or_else(|| panic!("{}", told.text));
        for below in ["because of", "<table>", "value=\"approve\""] {
            let there = told
                .text
                .find(below)
                .unwrap_or_else(|| panic!("{below}: {}", told.text));
            assert!(said < there, "{below} stands under it: {}", told.text);
        }
        assert_eq!(count(&db, SOLD).await, 1, "nothing booked unread");
    }
    // read, and approved all the same: two customers buy the same shoe
    let done = approve_with(&service, two, &theirs, &their_form, one);
    assert_eq!(done.status, 200, "{}", done.text);
    assert_eq!(count(&db, SOLD).await, 2);
}

/// At a busy counter the same is sold again while the page is read. It is shown again once, and says that the next press decides: it does.
#[tokio::test]
async fn a_page_shown_again_decides_whatever_came_since() {
    let (db, service, seeds, _folder) = asked_twice().await;
    let owner = db.credential("owner").await;
    let sells = |key: &str| {
        let sale = format!(
            "journal post --kind quantity --key {key} --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-3 \
             --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=3"
        );
        let (code, booked) = words_of(&service, &owner, &sale);
        assert_eq!(code, 0, "{booked}");
        booked["result"]["document"].as_str().unwrap().to_string()
    };
    let (cookie, form, _) = session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    let first = sells("till-1");
    let told = approve_with(&service, "APR-000001", &cookie, &form, "");
    assert_eq!(told.status, 409, "{}", told.text);
    assert!(
        told.text.contains("your next press decides"),
        "{}",
        told.text
    );
    assert_eq!(like_on(&told), format!("{first}+*"));
    sells("till-2");
    assert_eq!(count(&db, SOLD).await, 0);
    let done = approve_with(&service, "APR-000001", &cookie, &form, &like_on(&told));
    assert_eq!(done.status, 200, "{}", done.text);
    assert_eq!(count(&db, SOLD).await, 1);
}

/// Two people press in one second, each on their page, and neither page says that anything is booked. Both presses are held where the
/// decision takes the business's lock: the second to pass it sees what the first booked.
#[tokio::test]
async fn of_two_presses_at_once_the_second_is_shown_the_first() {
    let (db, service, seeds, _folder) = asked_twice().await;
    let (cookie, form, _) = session(&service, "APR-000001", "owner", &next_code(&seeds["owner"]));
    let (theirs, their_form, _) = session(&service, "APR-000002", "kim", &next_code(&seeds["kim"]));
    let service = std::sync::Arc::new(service);
    let mut held = db.owner.begin().await.unwrap();
    sqlx::query("select pg_advisory_xact_lock(hashtextextended(b.id::text, 726500118)) from foundation.business b")
        .execute(&mut *held)
        .await
        .unwrap();
    let presses: Vec<_> = [
        ("APR-000001", cookie, form),
        ("APR-000002", theirs, their_form),
    ]
    .into_iter()
    .map(|(request, cookie, form)| {
        let service = service.clone();
        std::thread::spawn(move || approve_with(&service, request, &cookie, &form, "").status)
    })
    .collect();
    let waiting = "select count(*) from pg_locks l join pg_database d on d.oid = l.database \
                    where d.datname = current_database() and l.locktype = 'advisory' and not l.granted";
    let mut both = 0;
    for _ in 0..200 {
        both = sqlx::query_scalar::<_, i64>(waiting)
            .fetch_one(&mut *held)
            .await
            .unwrap();
        if both == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(both, 2, "both presses wait at the lock");
    held.commit().await.unwrap();
    let mut answers: Vec<u16> = presses
        .into_iter()
        .map(|press| press.join().unwrap())
        .collect();
    answers.sort_unstable();
    assert_eq!(answers, [200, 409]);
    assert_eq!(count(&db, SOLD).await, 1);
    // the other waits still
    let waits = "select count(*) from control.pending_command where status = 'pending'";
    assert_eq!(count(&db, waits).await, 1);
}

/// Who asks may see less than who decides. The press is judged by what the person at the page may see, not by what the asker may: a paper
/// that somebody whose role only posts can't read ends it as well.
#[tokio::test]
async fn a_paper_the_asker_may_not_see_ends_the_press_too() {
    let (db, service, owner, seeds, _folder) = shop_with_request().await;
    let sale = "--kind quantity --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-2 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=2";
    for line in [
        "journal post --kind quantity --key more --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=10 --line account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-10",
        "role add --code typist --name Typist --for-kind person --key t1",
        "permission set --role typist --resource command:journal.post --scope unit --key t2",
        "actor add --code sam --kind person --key t3",
        "role grant --actor sam --role typist --units ROOT --key t4",
        "rule set --code typist.asks --applies-to command:journal.post --effect approval --condition true --roles typist --key t5",
    ] {
        let (code, reply) = words_of(&service, &owner, line);
        assert_eq!(code, 0, "{line}: {reply}");
    }
    let sam = db.credential("sam").await;
    let (code, held) = words_of(&service, &sam, &format!("journal post --key sam-1 {sale}"));
    assert_eq!(code, 3, "{held}");
    let request = held["error"]["facts"]["request"].as_str().unwrap();
    let (cookie, form, page) = session(&service, request, "owner", &next_code(&seeds["owner"]));
    assert!(!page.text.contains("<b>Like "), "{}", page.text);
    let (code, booked) = words_of(&service, &owner, &format!("journal post --key till {sale}"));
    assert_eq!(code, 0, "{booked}");
    let paper = booked["result"]["document"].as_str().unwrap();
    let told = approve_with(&service, request, &cookie, &form, "");
    assert_eq!(told.status, 409, "{}", told.text);
    assert_eq!(like_on(&told), format!("{paper}+*"));
    assert_eq!(count(&db, SOLD).await, 0);
    // sam hears nothing of it: they may not read papers
    let (code, theirs) = words_of(&service, &sam, &format!("approval get --request {request}"));
    assert_eq!(code, 0, "{theirs}");
    assert!(theirs["result"]["like"].is_null(), "{theirs}");
    let done = approve_with(&service, request, &cookie, &form, paper);
    assert_eq!(done.status, 200, "{}", done.text);
    assert_eq!(count(&db, SOLD).await, 1);
}

/// What an agent may only propose is its own person's to decide, also where others could. A stored key, which may lie beside the agent's,
/// doesn't: the person does, on the page. Who isn't enrolled there decides by key, as before.
#[tokio::test]
async fn what_their_own_agent_proposed_is_decided_on_the_page() {
    let (db, service, owner, seeds, _folder, _) =
        shop_with_request_at(Some("https://ledger.test:7443")).await;
    for (n, resource) in ["group:journal", "command:journal.post"].iter().enumerate() {
        let (code, reply, text) = tql(
            &service,
            &owner,
            &[
                "permission",
                "set",
                "--role",
                "back-office-agent",
                "--resource",
                resource,
                "--scope",
                "unit",
                "--propose",
                "--key",
                &format!("only-{n}"),
            ],
        );
        assert_eq!(code, 0, "{reply} {text}");
    }
    let (agent, mei) = (db.credential("mei-agent").await, db.credential("mei").await);
    let proposes = |quantity: u32, key: &str| -> String {
        let line = format!(
            "journal post --kind quantity --key {key} --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-{quantity} \
             --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity={quantity}"
        );
        let (code, held) = words_of(&service, &agent, &line);
        assert_eq!(code, 3, "{held}");
        assert_eq!(held["error"]["rule"]["id"], "propose-only", "{held}");
        held["error"]["facts"]["request"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let number = proposes(1, "small-1");
    let (code, by_key) = words_of(
        &service,
        &mei,
        &format!("approval approve --request {number} --key d1"),
    );
    assert_eq!(code, 2, "{by_key}");
    let error = &by_key["error"];
    assert_eq!(error["rule"]["id"], "approval.on-the-page", "{by_key}");
    assert_eq!(
        error["facts"]["approval_url"],
        format!("https://ledger.test:7443/approve/{number}").as_str(),
        "{by_key}"
    );
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .starts_with("your own agent asks for "),
        "{by_key}"
    );
    assert_eq!(count(&db, SOLD).await, 0);
    let (cookie, form, _) = session(&service, &number, "mei", &next_code(&seeds["mei"]));
    let done = decide(&service, &number, &cookie, &form, "approve");
    assert_eq!(done.status, 200, "{}", done.text);
    assert_eq!(count(&db, SOLD).await, 1);
    // somebody else's key decides, as before
    let another = proposes(2, "small-2");
    let (code, reply) = words_of(
        &service,
        &owner,
        &format!("approval approve --request {another} --key d2"),
    );
    assert_eq!(code, 0, "{reply}");
    // and mei's does once they have no sign-in
    let (code, reply) = words_of(&service, &owner, "signin revoke --actor mei --key gone");
    assert_eq!(code, 0, "{reply}");
    let (code, reply) = words_of(
        &service,
        &mei,
        &format!(
            "approval approve --request {} --key d3",
            proposes(1, "small-3")
        ),
    );
    assert_eq!(code, 0, "{reply}");
}
