//! A journal as a voucher through `tql` and the running service (milestone M7, task 8c: EXD-006, EXD-007, EXD-012).
//! Written before the code, from `docs/design/m7-shared-services.md`, "Task 8 in detail" and "Task 8c: what reading
//! the code settled".
//!
//! As these tests use them:
//!   tql document render <number> --file <path>: the document as a PDF, saved once the bytes are their digest.
//!   The service draws with the fonts of its fonts folder, `LEDGER_FONTS_DIR`; here, the tests' own two fonts, or one.
//!   The PDF is read back with the tests' reader (`read_back.rs` of `ledger-services`, the same file).

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

mod support;
use support::{Service, service_command};

#[path = "../../ledger-services/src/exports/read_back.rs"]
mod read_back;

fn fixture(name: &str) -> String {
    format!(
        "{}/../tql/tests/fixtures/setup/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn fonts(file: &str) -> PathBuf {
    PathBuf::from(format!(
        "{}/../ledger-services/tests/fixtures/fonts/{file}",
        env!("CARGO_MANIFEST_DIR")
    ))
}

fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{} is not built: run the whole check first",
        path.display()
    );
    path
}

fn tql(service: &Service, arguments: &[&str]) -> (i32, Value) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .arg("--output")
        .arg("json")
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
    )
}

fn tql_ok(service: &Service, arguments: &[&str]) -> Value {
    let (code, said) = tql(service, arguments);
    assert_eq!(code, 0, "{arguments:?}: {said}");
    said["result"].clone()
}

/// A folder of the test's own.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "ledgerd-vouchers-{}-{name}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// A fonts folder holding these of the tests' fonts.
fn fonts_folder(files: &[&str]) -> PathBuf {
    let folder = folder("fonts");
    for file in files {
        std::fs::copy(fonts(file), folder.join(file)).unwrap();
    }
    folder
}

const BOTH: [&str; 2] = ["LedgerTestSans-Regular.ttf", "LedgerTestCJK-Regular.otf"];

/// The shop at Bugis (the guided set-up's answers), its service drawing with the fonts of `fonts`.
async fn business(db: &TestDb, fonts: &Path) -> Service {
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
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let mut command = service_command(db);
    command.env("LEDGER_FONTS_DIR", fonts);
    let mut service = Service::start_from(command, Stdio::null());
    service.credential = db.credential("owner").await;
    tql_ok(&service, &["setup", "--answers", &fixture("setup.toml")]);
    service
}

/// A money posting, its lines `account=...` and the rest; its document's number.
fn posted(service: &Service, key: &str, reason: &str, lines: &[String]) -> String {
    let mut arguments = vec![
        "journal", "post", "--kind", "money", "--reason", reason, "--key", key,
    ];
    for line in lines {
        arguments.extend(["--line", line.as_str()]);
    }
    tql_ok(service, &arguments)["document"]
        .as_str()
        .unwrap()
        .to_string()
}

fn money(account: &str, minor: i64) -> String {
    format!("account={account},currency=SGD,amount_minor={minor}")
}

/// The document rendered into `folder`: tql's answer and the bytes it saved.
fn rendered(service: &Service, number: &str, folder: &Path, name: &str) -> (Value, Vec<u8>) {
    let path = folder.join(name);
    let said = tql_ok(
        service,
        &[
            "document",
            "render",
            number,
            "--file",
            path.to_str().unwrap(),
        ],
    );
    (said, std::fs::read(&path).unwrap())
}

#[tokio::test]
async fn exd_006_a_journal_renders_as_its_voucher() {
    let db = support::fresh().await;
    let service = business(&db, &fonts_folder(&BOTH)).await;
    let number = posted(
        &service,
        "sale-1",
        "Counter sale",
        &[money("CASH", 12000), money("SALES", -12000)],
    );
    let got = tql_ok(&service, &["document", "get", "--number", &number]);
    let document = &got["document"];
    let here = folder("006");

    let (said, bytes) = rendered(&service, &number, &here, "j1.pdf");
    assert_eq!(said["media_type"], "application/pdf", "{said}");
    assert!(bytes.starts_with(b"%PDF-"));
    let (_, again) = rendered(&service, &number, &here, "j1-again.pdf");
    assert_eq!(
        bytes, again,
        "two renders of the same document, byte for byte the same"
    );

    let text = read_back::text_of(&bytes);
    let lines = document["lines"].as_array().unwrap();
    let mut expected = vec![
        "Bugis Shoes".to_string(),
        format!("Journal voucher {number}"),
        format!(
            "Day: {} Status: {} Unit: {}",
            document["day"].as_str().unwrap(),
            document["status"].as_str().unwrap(),
            document["unit"].as_str().unwrap()
        ),
        "Reason: Counter sale".to_string(),
        "Line Account Name Party or SKU Debit Credit Currency".to_string(),
    ];
    for line in lines {
        let minor = line["amount_minor"].as_i64().unwrap();
        let amount = format!("{}.{:02}", minor.abs() / 100, minor.abs() % 100);
        expected.push(format!(
            "{} {} {} {amount} SGD",
            line["line"],
            line["account"].as_str().unwrap(),
            line["account_name"].as_str().unwrap()
        ));
    }
    expected.push("Total 120.00 120.00 SGD".to_string());
    expected.push(format!("{number} · page 1 of 1"));
    assert_eq!(
        text, expected,
        "the voucher holds what document.get answers"
    );
}

#[tokio::test]
async fn exd_007_numbers_without_a_gap_each_with_its_voucher() {
    let db = support::fresh().await;
    let service = business(&db, &fonts_folder(&BOTH)).await;
    let first = posted(
        &service,
        "a",
        "First",
        &[money("CASH", 100), money("SALES", -100)],
    );
    let (code, refused) = tql(
        &service,
        &[
            "journal",
            "post",
            "--kind",
            "money",
            "--line",
            &money("CASH", 100),
            "--line",
            &money("SALES", -99),
            "--key",
            "unbalanced",
        ],
    );
    assert_ne!(code, 0, "an unbalanced posting is refused: {refused}");
    let second = posted(
        &service,
        "b",
        "Second",
        &[money("CASH", 200), money("SALES", -200)],
    );
    let n = |number: &str| number.trim_start_matches("J-").parse::<u32>().unwrap();
    assert_eq!(
        n(&second),
        n(&first) + 1,
        "{first} then {second}: the refused posting took no number"
    );
    let here = folder("007");
    for number in [&first, &second] {
        let (_, bytes) = rendered(&service, number, &here, &format!("{number}.pdf"));
        assert!(read_back::text_of(&bytes).contains(&format!("Journal voucher {number}")));
    }
}

#[tokio::test]
async fn exd_012_other_scripts_and_a_party_by_its_code_only() {
    let db = support::fresh().await;
    let service = business(&db, &fonts_folder(&BOTH)).await;
    tql_ok(
        &service,
        &[
            "account",
            "add",
            "--code",
            "DEP",
            "--name",
            "订金",
            "--kind",
            "money",
            "--currency",
            "SGD",
            // a deposit held is owed to the customer: the account stands below zero
            "--allow-negative",
            "true",
            "--key",
            "dep",
        ],
    );
    tql_ok(
        &service,
        &[
            "party",
            "add",
            "--code",
            "CHAN",
            "--kind",
            "person",
            "--name",
            "陈大文",
            "--roles",
            "customer",
            "--key",
            "chan",
        ],
    );
    let number = posted(
        &service,
        "deposit",
        "陈大文的订金",
        &[
            money("CASH", 5000),
            "account=DEP,currency=SGD,amount_minor=-5000,party=CHAN".to_string(),
        ],
    );
    let here = folder("012");
    let (_, bytes) = rendered(&service, &number, &here, "deposit.pdf");
    let text = read_back::text_of(&bytes);
    assert!(
        text.contains(&"Reason: 陈大文的订金".to_string()),
        "{text:?}"
    );
    assert!(
        text.iter()
            .any(|row| row.ends_with("DEP 订金 CHAN 50.00 SGD")),
        "the party by its code: {text:?}"
    );
    assert_eq!(
        text.iter().filter(|row| row.contains("陈大文")).count(),
        1,
        "the name only in the reason: {text:?}"
    );

    // the same service's document, drawn by a service without the CJK font: refused, no file
    let mut command = service_command(&db);
    command.env(
        "LEDGER_FONTS_DIR",
        fonts_folder(&["LedgerTestSans-Regular.ttf"]),
    );
    let mut latin = Service::start_from(command, Stdio::null());
    latin.credential = service.credential.clone();
    let path = here.join("refused.pdf");
    let (code, said) = tql(
        &latin,
        &[
            "document",
            "render",
            &number,
            "--file",
            path.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 1, "{said}");
    let message = said["error"]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("needs a font for Chinese") && message.contains("fonts folder"),
        "{said}"
    );
    assert!(!path.exists(), "no file");
}

#[tokio::test]
async fn without_a_fonts_folder_a_render_says_what_to_do_and_other_reads_go_on() {
    let db = support::fresh().await;
    let missing = folder("none").join("fonts");
    let service = business(&db, &missing).await;
    let number = posted(
        &service,
        "a",
        "First",
        &[money("CASH", 100), money("SALES", -100)],
    );
    let path = folder("nofonts").join("j.pdf");
    let (code, said) = tql(
        &service,
        &[
            "document",
            "render",
            &number,
            "--file",
            path.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 1, "{said}");
    assert!(
        said["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("fonts folder"),
        "{said}"
    );
    assert!(!path.exists());
    let got = tql_ok(&service, &["document", "get", "--number", &number]);
    assert_eq!(
        got["found"],
        json!(true),
        "the service runs on without its fonts"
    );
}

#[tokio::test]
async fn no_such_document_no_file() {
    let db = support::fresh().await;
    let service = business(&db, &fonts_folder(&BOTH)).await;
    let path = folder("none").join("j.pdf");
    let (code, said) = tql(
        &service,
        &[
            "document",
            "render",
            "J-999999",
            "--file",
            path.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 4, "an input that names nothing: {said}");
    let message = said["error"]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("no such document"),
        "it says so, not that the read is unknown: {said}"
    );
    assert!(!path.exists());
}
