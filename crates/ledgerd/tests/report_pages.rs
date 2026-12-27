//! A report as one page and as CSV through `tql` and the running service (milestone M7, task 8d: EXD-008). Written
//! before the code, from `docs/design/m7-shared-services.md`, "Task 8 in detail" and "Task 8d: what reading the code
//! settled".
//!
//! As these tests use them:
//!   tql report render <code> --format pdf|csv --file <path>: a saved report as one page, or its rows as CSV.
//!   tql report render --measures ... [--group-by ...] [--where ...] [--period ...] --format ... --file <path>: a
//!   question, the same way. The page is drawn with the fonts of the service's fonts folder, and read back with the
//!   tests' reader (`read_back.rs` of `ledger-services`, the same file).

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
        "ledgerd-report-pages-{}-{name}-{}",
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

/// The sales of the day at the counter, to three customers and one without a party: the fixture of EXD-008.
fn sales(service: &Service) {
    for (code, name) in [
        ("CHAN", "陈大文"),
        ("LIM", "Lim Ah Kow"),
        ("TAN", "Tan Mei"),
    ] {
        tql_ok(
            service,
            &[
                "party",
                "add",
                "--code",
                code,
                "--kind",
                "person",
                "--name",
                name,
                "--roles",
                "customer",
                "--key",
                &format!("p-{code}"),
            ],
        );
    }
    for (key, party, minor) in [
        ("s1", Some("CHAN"), 12000),
        ("s2", Some("LIM"), 4550),
        ("s3", Some("CHAN"), 3000),
        ("s4", Some("TAN"), 123456),
        ("s5", None, 990),
    ] {
        let sale = match party {
            Some(party) => {
                format!("account=SALES,currency=SGD,amount_minor=-{minor},party={party}")
            }
            None => format!("account=SALES,currency=SGD,amount_minor=-{minor}"),
        };
        posted(service, key, "Counter sale", &[money("CASH", minor), sale]);
    }
}

/// `tql report render` with `arguments`, into `folder/name`: its exit code, what it said, and the file if it wrote one.
fn render(
    service: &Service,
    arguments: &[&str],
    folder: &Path,
    name: &str,
) -> (i32, Value, Option<Vec<u8>>) {
    let path = folder.join(name);
    let mut all = vec!["report", "render"];
    all.extend(arguments);
    all.extend(["--file", path.to_str().unwrap()]);
    let (code, said) = tql(service, &all);
    (code, said, std::fs::read(&path).ok())
}

const QUESTION: [&str; 6] = [
    "--measures",
    "amount_total,line_count",
    "--group-by",
    "party",
    "--where",
    "account = SALES",
];

#[tokio::test]
async fn exd_008_a_saved_report_as_one_page_and_as_csv() {
    let db = support::fresh().await;
    let service = business(&db, &fonts_folder(&BOTH)).await;
    sales(&service);
    let mut saving = vec![
        "report",
        "save",
        "--code",
        "sales-by-party",
        "--name",
        "Sales by party",
    ];
    saving.extend(QUESTION);
    saving.extend(["--key", "save-1"]);
    tql_ok(&service, &saving);
    // the numbers the page and the file must give: report.run's
    let asked = tql_ok(&service, &["report", "run", "--code", "sales-by-party"]);
    assert_eq!(
        asked["rows"],
        json!([
            {"party": "CHAN", "currency": "SGD", "amount_total": -15000, "line_count": 2},
            {"party": "LIM", "currency": "SGD", "amount_total": -4550, "line_count": 1},
            {"party": "TAN", "currency": "SGD", "amount_total": -123456, "line_count": 1},
            {"party": null, "currency": "SGD", "amount_total": -990, "line_count": 1}
        ]),
        "{asked}"
    );
    let here = folder("008");

    // one page: its numbers read back as report.run's, in the currency's decimals, thousands apart
    let (code, said, page) = render(
        &service,
        &["sales-by-party", "--format", "pdf"],
        &here,
        "page.pdf",
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(said["result"]["media_type"], "application/pdf", "{said}");
    let pages = read_back::rows(&page.expect("the page is written"));
    assert_eq!(pages.len(), 1, "one page: {pages:?}");
    let text = &pages[0];
    assert_eq!(text[..2], ["Bugis Shoes", "Sales by party"]);
    let head = text
        .iter()
        .position(|r| r == "Customer (code) Currency Amount Lines")
        .expect("the table's head");
    assert_eq!(
        text[head + 1..head + 5],
        [
            "CHAN SGD -150.00 2",
            "LIM SGD -45.50 1",
            "TAN SGD -1,234.56 1",
            "(no customer) SGD -9.90 1"
        ],
        "{text:?}"
    );
    assert!(
        text.last()
            .unwrap()
            .starts_with("Sales by party · made on "),
        "{text:?}"
    );

    // the rows as CSV: the same numbers, money a plain decimal, never guarded
    let (code, said, csv) = render(
        &service,
        &["sales-by-party", "--format", "csv"],
        &here,
        "rows.csv",
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        said["result"]["media_type"], "text/csv; charset=utf-8",
        "{said}"
    );
    assert_eq!(
        String::from_utf8(csv.expect("the file is written")).unwrap(),
        "Customer (code),Currency,Amount,Lines\r\nCHAN,SGD,-150.00,2\r\nLIM,SGD,-45.50,1\r\nTAN,SGD,-1234.56,1\r\n,SGD,-9.90,1\r\n"
    );
}

#[tokio::test]
async fn a_question_renders_as_a_saved_report_does() {
    let db = support::fresh().await;
    let service = business(&db, &fonts_folder(&BOTH)).await;
    sales(&service);
    let here = folder("question");
    let mut arguments: Vec<&str> = QUESTION.to_vec();
    arguments.extend(["--format", "csv"]);
    let (code, said, csv) = render(&service, &arguments, &here, "question.csv");
    assert_eq!(code, 0, "{said}");
    let csv = String::from_utf8(csv.expect("the file is written")).unwrap();
    assert!(
        csv.starts_with("Customer (code),Currency,Amount,Lines\r\n"),
        "{csv}"
    );
    assert!(csv.contains("\r\nCHAN,SGD,-150.00,2\r\n"), "{csv}");
    // and as a page, named by its subject, over every day as no period was asked
    let mut arguments: Vec<&str> = QUESTION.to_vec();
    arguments.extend(["--format", "pdf"]);
    let (code, said, page) = render(&service, &arguments, &here, "question.pdf");
    assert_eq!(code, 0, "{said}");
    let text = read_back::text_of(&page.expect("the page is written"));
    assert_eq!(text[1], "journal_line");
    assert!(text.iter().any(|r| r == "All days"), "{text:?}");
}

#[tokio::test]
async fn a_report_too_long_for_a_page_or_a_saved_report_not_there_writes_no_file() {
    let db = support::fresh().await;
    let service = business(&db, &fonts_folder(&BOTH)).await;
    // sixty parties, a sale each: more rows than a page holds
    for i in 0..60 {
        let code = format!("P{i:02}");
        tql_ok(
            &service,
            &[
                "party",
                "add",
                "--code",
                &code,
                "--kind",
                "organisation",
                "--name",
                &code,
                "--roles",
                "customer",
                "--key",
                &format!("p{i}"),
            ],
        );
        posted(
            &service,
            &format!("s{i}"),
            "Sale",
            &[
                money("CASH", 100),
                format!("account=SALES,currency=SGD,amount_minor=-100,party={code}"),
            ],
        );
    }
    let here = folder("refused");
    let mut arguments: Vec<&str> = QUESTION.to_vec();
    arguments.extend(["--format", "pdf"]);
    let (code, said, page) = render(&service, &arguments, &here, "long.pdf");
    assert_eq!(code, 4, "{said}");
    assert!(
        said["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("--format csv"),
        "{said}"
    );
    assert!(page.is_none(), "no file is written");
    // the same as CSV is a file
    let mut arguments: Vec<&str> = QUESTION.to_vec();
    arguments.extend(["--format", "csv"]);
    let (code, said, csv) = render(&service, &arguments, &here, "long.csv");
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        String::from_utf8(csv.unwrap())
            .unwrap()
            .matches("\r\n")
            .count(),
        61
    );
    // a saved report the business does not have
    let (code, said, page) = render(
        &service,
        &["nothing-here", "--format", "pdf"],
        &here,
        "none.pdf",
    );
    assert_eq!(code, 4, "{said}");
    assert!(
        said["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("there is no report nothing-here"),
        "{said}"
    );
    assert!(page.is_none(), "no file is written");
}
