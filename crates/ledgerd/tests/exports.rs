//! The accountant's file through `tql` and the running service (milestone M7, task 8a: EXD-001 to EXD-003, EXD-004's
//! entries file, EXD-010's limit and EXD-011's digest). Written before the code, from `docs/design/m7-shared-services.md`,
//! "Task 8 in detail".
//!
//! As these tests use it: `tql export entries --from <day> --to <day> [--account <code>] [--unit <code>] --file <path>`
//! reads `export.entries`, checks the answer's SHA-512 against its bytes and writes them to the path, never over a file
//! that is there; its answer names the file, its bytes, its rows and its digest. The file is CSV (RFC 4180, CR LF,
//! UTF-8, no byte-order mark) with the columns `date,document,entry,line,account_code,account_name,description,debit,
//! credit,currency,tax_code,unit,party`.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

mod support;
use support::{Service, service_command};

const DAY: &str = "2026-12-14";
const DAY_BEFORE: &str = "2026-12-13";

fn fixture(name: &str) -> String {
    format!(
        "{}/../tql/tests/fixtures/setup/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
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

/// A folder of the test's own, for its files.
fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "ledger-exports-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|time| time.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&path).unwrap();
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
        .stdin(Stdio::null())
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

/// The business of SET-012, set up from its answers.
async fn business(db: &TestDb) -> Service {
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
    let mut service = Service::start(db);
    service.credential = db.credential("owner").await;
    tql_ok(&service, &["setup", "--answers", &fixture("setup.toml")]);
    service
}

/// A money posting from CASH to SALES, for a party, with a reason.
fn taking(
    service: &Service,
    key: &str,
    at: &str,
    minor: i64,
    party: &str,
    reason: &str,
) -> (i32, Value) {
    tql(
        service,
        &[
            "journal",
            "post",
            "--kind",
            "money",
            "--effective-at",
            at,
            "--line",
            &format!("account=CASH,currency=SGD,amount_minor={minor},party={party}"),
            "--line",
            &format!(
                "account=SALES,currency=SGD,amount_minor={},party={party}",
                -minor
            ),
            "--reason",
            reason,
            "--key",
            key,
        ],
    )
}

/// EXD's fixture: a day of takings, one reversed, a hold left and one voided, one refused, one dated back; and
/// shoes received and one pair sold, quantity entries.
async fn the_day(db: &TestDb) -> Service {
    let service = business(db).await;
    for (code, name) in [
        ("TAN", "Tan, Ah Kow"),
        ("HYP", "=HYPERLINK(\"x\")"),
        ("LB", "two\nlines"),
    ] {
        tql_ok(
            &service,
            &[
                "party", "add", "--code", code, "--kind", "person", "--name", name, "--roles",
                "customer", "--key", code,
            ],
        );
    }
    let at = |time: &str| format!("{DAY}T{time}+08:00");
    for (key, time, minor, party, reason) in [
        ("t1", "10:00:00", 12000, "TAN", "Tan, Ah Kow paid"),
        ("t2", "11:00:00", 5000, "HYP", "=HYPERLINK(\"x\")"),
        ("t3", "12:00:00", 3000, "LB", "two\nlines"),
    ] {
        let (code, said) = taking(&service, key, &at(time), minor, party, reason);
        assert_eq!(code, 0, "{key}: {said}");
    }
    tql_ok(
        &service,
        &[
            "event",
            "reverse",
            "--event",
            "t1",
            "--effective-at",
            &at("15:00:00"),
            "--key",
            "r1",
        ],
    );
    for key in ["h1", "h2"] {
        tql_ok(
            &service,
            &[
                "journal",
                "post",
                "--kind",
                "money",
                "--pending",
                "true",
                "--effective-at",
                &at("16:00:00"),
                "--line",
                "account=CASH,currency=SGD,amount_minor=-700",
                "--line",
                "account=SALES,currency=SGD,amount_minor=700",
                "--key",
                key,
            ],
        );
    }
    tql_ok(&service, &["hold", "void", "--hold", "h2", "--key", "v2"]);
    // refused: it does not balance
    let (code, said) = tql(
        &service,
        &[
            "journal",
            "post",
            "--kind",
            "money",
            "--effective-at",
            &at("17:00:00"),
            "--line",
            "account=CASH,currency=SGD,amount_minor=100",
            "--line",
            "account=SALES,currency=SGD,amount_minor=-90",
            "--key",
            "x1",
        ],
    );
    assert_ne!(code, 0, "{said}");
    // a pair of shoes leaves the shop on the day: a quantity entry, which the accountant's file does not hold
    tql_ok(
        &service,
        &[
            "item",
            "add",
            "--code",
            "SHOE",
            "--name",
            "Shoe",
            "--kind",
            "good",
            "--unit",
            "pair",
            "--variant",
            "sku=SHOE-38",
            "--key",
            "i1",
        ],
    );
    tql_ok(
        &service,
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--effective-at",
            &at("13:00:00"),
            "--line",
            "account=BND-OPENING,sku=SHOE-38,quantity=-5",
            "--line",
            "account=LOC-BUGIS,sku=SHOE-38,quantity=5",
            "--key",
            "q1",
        ],
    );
    tql_ok(
        &service,
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--effective-at",
            &at("13:30:00"),
            "--line",
            "account=LOC-BUGIS,sku=SHOE-38,quantity=-1",
            "--line",
            "account=BND-CUSTOMERS,sku=SHOE-38,quantity=1",
            "--key",
            "q2",
        ],
    );
    // dated back: posted on the day, taking effect the evening before
    let (code, said) = taking(
        &service,
        "d1",
        &format!("{DAY_BEFORE}T18:00:00+08:00"),
        4000,
        "TAN",
        "late entry",
    );
    assert_eq!(code, 0, "{said}");
    service
}

/// `tql export entries` for these days into a new file in `here`: the answer, and the file's text.
fn export(service: &Service, here: &Path, name: &str, from: &str, to: &str) -> (Value, String) {
    export_narrowed(service, here, name, from, to, &[])
}

/// The same, narrowed by more words, such as `--account CASH`.
fn export_narrowed(
    service: &Service,
    here: &Path,
    name: &str,
    from: &str,
    to: &str,
    more: &[&str],
) -> (Value, String) {
    let path = here.join(name);
    let mut words = vec![
        "export",
        "entries",
        "--from",
        from,
        "--to",
        to,
        "--file",
        path.to_str().unwrap(),
    ];
    words.extend_from_slice(more);
    let done = tql_ok(service, &words);
    let bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.starts_with(&[0xef, 0xbb, 0xbf]), "a byte-order mark");
    (done, String::from_utf8(bytes).expect("UTF-8"))
}

/// A CSV file's rows as maps from its header, read as RFC 4180 says (quotes, doubled quotes, line breaks in quotes).
fn rows(text: &str) -> Vec<BTreeMap<String, String>> {
    let mut records: Vec<Vec<String>> = Vec::new();
    let (mut record, mut field, mut quoted, mut chars) =
        (Vec::new(), String::new(), false, text.chars().peekable());
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            (true, '"') => quoted = false,
            (true, c) => field.push(c),
            (false, '"') if field.is_empty() => quoted = true,
            (false, ',') => record.push(std::mem::take(&mut field)),
            (false, '\r') => {
                assert_eq!(chars.next(), Some('\n'), "a line not ended by CR LF");
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            (false, '\n') => panic!("a line ended by LF alone"),
            (false, c) => field.push(c),
        }
    }
    assert!(
        record.is_empty() && field.is_empty(),
        "the last line is not ended"
    );
    let header = records.remove(0);
    records
        .into_iter()
        .map(|record| {
            assert_eq!(record.len(), header.len(), "{record:?}");
            header.iter().cloned().zip(record).collect()
        })
        .collect()
}

/// An amount as the file writes it, in minor units (SGD: two places).
fn minor(written: &str) -> i64 {
    if written.is_empty() {
        return 0;
    }
    let (units, cents) = written.split_once('.').expect("two places");
    assert_eq!(cents.len(), 2, "{written}");
    units.parse::<i64>().unwrap() * 100 + cents.parse::<i64>().unwrap()
}

fn net(row: &BTreeMap<String, String>) -> i64 {
    minor(&row["debit"]) - minor(&row["credit"])
}

/// An account's posted money, all its parties together.
fn posted(service: &Service, account: &str) -> i64 {
    tql_ok(service, &["balance", "list", "--account", account])["balances"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["amount_minor"].as_i64())
        .sum()
}

/// EXD-001: the file balances, entry by entry and in all, and agrees with the balances.
#[tokio::test]
async fn exd_001_the_entries_export_balances() {
    let db = support::fresh().await;
    let service = the_day(&db).await;
    let here = folder("001");
    let (done, text) = export(&service, &here, "both.csv", DAY_BEFORE, DAY);
    let lines = rows(&text);
    assert_eq!(
        text.split("\r\n").next().unwrap(),
        "date,document,entry,line,account_code,account_name,description,debit,credit,currency,tax_code,unit,party"
    );
    assert_eq!(done["rows"], lines.len(), "{done}");
    // each entry balances; and the file does
    let mut by_entry: BTreeMap<String, i64> = BTreeMap::new();
    for row in &lines {
        assert!(
            row["debit"].is_empty() != row["credit"].is_empty(),
            "{row:?}"
        );
        *by_entry.entry(row["entry"].clone()).or_default() += net(row);
    }
    assert!(by_entry.values().all(|sum| *sum == 0), "{by_entry:?}");
    assert_eq!(lines.iter().map(net).sum::<i64>(), 0);
    // over every day there is, each account's net is its balance (the opening, the takings, the reversal, the late one)
    for account in ["CASH", "SALES"] {
        let in_file: i64 = lines
            .iter()
            .filter(|row| row["account_code"] == account)
            .map(net)
            .sum();
        assert_eq!(in_file, posted(&service, account), "{account}");
    }
}

/// EXD-002: posted entries only, each on the day it takes effect.
#[tokio::test]
async fn exd_002_only_posted_entries_by_the_day_they_take_effect() {
    let db = support::fresh().await;
    let service = the_day(&db).await;
    let here = folder("002");
    let day = rows(&export(&service, &here, "day.csv", DAY, DAY).1);
    let before = rows(&export(&service, &here, "before.csv", DAY_BEFORE, DAY_BEFORE).1);
    assert!(day.iter().all(|row| row["date"] == DAY), "{day:?}");
    assert!(
        before.iter().all(|row| row["date"] == DAY_BEFORE),
        "{before:?}"
    );
    let cash = |rows: &[BTreeMap<String, String>]| -> Vec<i64> {
        rows.iter()
            .filter(|row| row["account_code"] == "CASH")
            .map(net)
            .collect()
    };
    // three takings and the reversal of the first; no hold, left or voided (each 7.00); the refused one made nothing
    let mut on_the_day = cash(&day);
    on_the_day.sort();
    assert_eq!(on_the_day, vec![-12000, 3000, 5000, 12000]);
    // the day before: the opening cash and the late entry
    let mut the_day_before = cash(&before);
    the_day_before.sort();
    assert_eq!(the_day_before, vec![4000, 20000]);
    // no quantity entry: no shoe, no location
    assert!(
        day.iter()
            .all(|row| !row["account_code"].starts_with("LOC-")
                && !row["account_code"].starts_with("BND-")),
        "{day:?}"
    );
    // the reversal is its own entry, filed under the first's document (migration 0009)
    let entries: std::collections::BTreeSet<&String> =
        day.iter().map(|row| &row["entry"]).collect();
    let documents: std::collections::BTreeSet<&String> =
        day.iter().map(|row| &row["document"]).collect();
    assert_eq!(
        (entries.len(), documents.len()),
        (4, 3),
        "{entries:?} {documents:?}"
    );
}

/// EXD-003: each currency's places, and no float.
#[tokio::test]
async fn exd_003_amounts_by_their_currencys_digits() {
    let db = support::fresh().await;
    let service = business(&db).await;
    for (code, currency) in [
        ("CASH-JPY", "JPY"),
        ("SALES-JPY", "JPY"),
        ("CASH-BHD", "BHD"),
        ("SALES-BHD", "BHD"),
    ] {
        tql_ok(
            &service,
            &[
                "account",
                "add",
                "--code",
                code,
                "--name",
                code,
                "--kind",
                "money",
                "--currency",
                currency,
                "--allow-negative",
                "true",
                "--key",
                code,
            ],
        );
    }
    for (key, currency, minor) in [("j", "JPY", 1500), ("b", "BHD", 1250)] {
        tql_ok(
            &service,
            &[
                "journal",
                "post",
                "--kind",
                "money",
                "--effective-at",
                &format!("{DAY}T10:00:00+08:00"),
                "--line",
                &format!("account=CASH-{currency},currency={currency},amount_minor={minor}"),
                "--line",
                &format!("account=SALES-{currency},currency={currency},amount_minor=-{minor}"),
                "--key",
                key,
            ],
        );
    }
    let here = folder("003");
    let lines = rows(&export(&service, &here, "day.csv", DAY, DAY).1);
    let written = |account: &str, column: &str| {
        lines
            .iter()
            .find(|row| row["account_code"] == account)
            .map(|row| row[column].clone())
            .unwrap()
    };
    assert_eq!(written("CASH-JPY", "debit"), "1500");
    assert_eq!(written("SALES-JPY", "credit"), "1500");
    assert_eq!(written("CASH-BHD", "debit"), "1.250");
    assert_eq!(written("SALES-BHD", "credit"), "1.250");
    assert!(
        lines
            .iter()
            .all(|row| !row["debit"].contains(['e', 'E']) && !row["credit"].contains(['e', 'E']))
    );
}

/// EXD-004 (the entries file): reasons that start as a formula are guarded; commas, quotes and line breaks are quoted;
/// read back, each reason is the one posted once the guard is taken off.
#[tokio::test]
async fn exd_004_the_entries_file_is_safe_and_reads_back() {
    let db = support::fresh().await;
    let service = the_day(&db).await;
    let here = folder("004");
    let (_, text) = export(&service, &here, "day.csv", DAY, DAY);
    assert!(text.contains(",\"'=HYPERLINK(\"\"x\"\")\","), "{text}");
    assert!(text.contains(",\"Tan, Ah Kow paid\","), "{text}");
    assert!(text.contains(",\"two\nlines\","), "{text}");
    let reasons: std::collections::BTreeSet<String> = rows(&text)
        .iter()
        .map(|row| match row["description"].strip_prefix('\'') {
            Some(rest) if rest.starts_with('=') => rest.to_string(),
            _ => row["description"].clone(),
        })
        .collect();
    for reason in ["Tan, Ah Kow paid", "=HYPERLINK(\"x\")", "two\nlines"] {
        assert!(reasons.contains(reason), "{reason:?}: {reasons:?}");
    }
    // a party is named by its code
    assert!(rows(&text).iter().any(|row| row["party"] == "HYP"));
}

/// EXD-010 (the limit): more lines than `LEDGER_EXPORT_MAX_ROWS` is refused, never cut.
#[tokio::test]
async fn exd_010_more_lines_than_the_limit_are_refused() {
    let db = support::fresh().await;
    let service = the_day(&db).await;
    let limited = {
        let mut command = service_command(&db);
        command.env("LEDGER_EXPORT_MAX_ROWS", "4");
        let mut limited = Service::start_from(command, Stdio::null());
        limited.credential = service.credential.clone();
        limited
    };
    // a limit that is not a whole number from 1 to 1,000,000: the service does not start
    for wrong in ["0", "ten", "1000001"] {
        let out = service_command(&db)
            .env("LEDGER_EXPORT_MAX_ROWS", wrong)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(78), "{wrong}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("LEDGER_EXPORT_MAX_ROWS"),
            "{wrong}"
        );
    }
    let here = folder("010");
    // the day before has 4 lines (the opening and the late entry): the file
    let (_, text) = export(&limited, &here, "before.csv", DAY_BEFORE, DAY_BEFORE);
    assert_eq!(rows(&text).len(), 4);
    // the day has 8: refused, and no file
    let path = here.join("day.csv");
    let (code, said) = tql(
        &limited,
        &[
            "export",
            "entries",
            "--from",
            DAY,
            "--to",
            DAY,
            "--file",
            path.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 4, "{said}");
    assert!(
        said["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("narrow the days"),
        "{said}"
    );
    assert!(!path.exists());
}

/// EXD-011 (the digest): the file is the bytes its digest names; a file that is there is never written over.
#[tokio::test]
async fn exd_011_the_file_is_its_digest_and_never_written_over() {
    let db = support::fresh().await;
    let service = the_day(&db).await;
    let here = folder("011");
    let (done, text) = export(&service, &here, "day.csv", DAY, DAY);
    let digest = {
        use sha2::Digest;
        sha2::Sha512::digest(text.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    assert_eq!(done["digest"], digest.as_str(), "{done}");
    assert_eq!(done["hash_alg"], "sha512");
    // again to the same file: refused, the file as it was
    let path = here.join("day.csv");
    let (code, said) = tql(
        &service,
        &[
            "export",
            "entries",
            "--from",
            DAY,
            "--to",
            DAY,
            "--file",
            path.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 4, "{said}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    // --file and no path
    let (code, said) = tql(
        &service,
        &["export", "entries", "--from", DAY, "--to", DAY, "--file"],
    );
    assert_eq!(code, 4, "{said}");
}

/// `tql entry list` for the day, narrowed by more words: its lines.
fn listed(service: &Service, more: &[&str]) -> Vec<Value> {
    let mut words = vec!["entry", "list", "--from", DAY, "--to", DAY];
    words.extend_from_slice(more);
    tql_ok(service, &words)["rows"]
        .as_array()
        .expect("rows")
        .clone()
}

/// EXD-013: narrowed by an account, a unit or a document; the file narrowed to an account keeps its entries whole.
#[tokio::test]
async fn exd_013_narrowed_by_account_unit_or_document() {
    let db = support::fresh().await;
    let service = the_day(&db).await;
    tql_ok(
        &service,
        &[
            "journal",
            "post",
            "--kind",
            "money",
            "--unit",
            "BUGIS",
            "--effective-at",
            &format!("{DAY}T18:00:00+08:00"),
            "--line",
            "account=CASH,currency=SGD,amount_minor=2500",
            "--line",
            "account=SALES,currency=SGD,amount_minor=-2500",
            "--reason",
            "at the shop",
            "--key",
            "b1",
        ],
    );
    let here = folder("013");
    let all = listed(&service, &[]);
    let file = rows(&export(&service, &here, "day.csv", DAY, DAY).1);
    // the list's lines are the file's, in its order
    assert_eq!(all.len(), file.len(), "{all:?}");
    for (line, row) in all.iter().zip(&file) {
        assert_eq!(
            line["document"].as_str(),
            Some(row["document"].as_str()),
            "{line}"
        );
        assert_eq!(
            line["account_code"].as_str(),
            Some(row["account_code"].as_str()),
            "{line}"
        );
        assert_eq!(line["unit"].as_str(), Some(row["unit"].as_str()), "{line}");
    }
    // an account: its lines alone
    let cash = listed(&service, &["--account", "CASH"]);
    assert!(
        cash.iter().all(|line| line["account_code"] == "CASH"),
        "{cash:?}"
    );
    let in_all = all
        .iter()
        .filter(|line| line["account_code"] == "CASH")
        .count();
    assert!(in_all > 0 && cash.len() == in_all, "{cash:?}");
    // a unit: the shop's taking alone
    let shop = listed(&service, &["--unit", "BUGIS"]);
    assert_eq!(shop.len(), 2, "{shop:?}");
    assert!(
        shop.iter()
            .all(|line| line["unit"] == "BUGIS" && line["description"] == "at the shop"),
        "{shop:?}"
    );
    assert!(all.len() > shop.len(), "every line is in the shop's unit");
    // a document: the first taking's, which its reversal shares
    let first = all[0]["document"].as_str().expect("a document").to_string();
    let document = listed(&service, &["--document", &first]);
    assert!(
        document
            .iter()
            .all(|line| line["document"] == first.as_str()),
        "{document:?}"
    );
    let entries: std::collections::BTreeSet<i64> = document
        .iter()
        .map(|line| line["entry"].as_i64().unwrap())
        .collect();
    assert_eq!((document.len(), entries.len()), (4, 2), "{document:?}");
    // the file narrowed to an account: each entry that touches it, whole, and it balances
    let (done, text) = export_narrowed(
        &service,
        &here,
        "cash.csv",
        DAY,
        DAY,
        &["--account", "CASH"],
    );
    let narrowed = rows(&text);
    assert_eq!(done["rows"], narrowed.len(), "{done}");
    let touching: std::collections::BTreeSet<String> = file
        .iter()
        .filter(|row| row["account_code"] == "CASH")
        .map(|row| row["entry"].clone())
        .collect();
    let whole: Vec<&BTreeMap<String, String>> = file
        .iter()
        .filter(|row| touching.contains(&row["entry"]))
        .collect();
    assert_eq!(narrowed.iter().collect::<Vec<_>>(), whole);
    assert!(narrowed.iter().any(|row| row["account_code"] == "SALES"));
    assert_eq!(narrowed.iter().map(net).sum::<i64>(), 0);
}

/// EXD-014: a code that names nothing is refused, never answered with an empty list or file.
#[tokio::test]
async fn exd_014_a_code_that_names_nothing_is_refused() {
    let db = support::fresh().await;
    let service = the_day(&db).await;
    let here = folder("014");
    let path = here.join("none.csv");
    for (flag, code, what) in [
        ("--account", "CASHH", "there is no account CASHH"),
        ("--unit", "NOWHERE", "there is no unit NOWHERE"),
        ("--document", "J-999999", "there is no document J-999999"),
    ] {
        let (exit, said) = tql(
            &service,
            &["entry", "list", "--from", DAY, "--to", DAY, flag, code],
        );
        assert_eq!(exit, 4, "{flag}: {said}");
        assert!(
            said["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .contains(what),
            "{flag}: {said}"
        );
        if flag == "--document" {
            continue; // the file is not narrowed by a document
        }
        let (exit, said) = tql(
            &service,
            &[
                "export",
                "entries",
                "--from",
                DAY,
                "--to",
                DAY,
                flag,
                code,
                "--file",
                path.to_str().unwrap(),
            ],
        );
        assert_eq!(exit, 4, "{flag}: {said}");
        assert!(
            said["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .contains(what),
            "{flag}: {said}"
        );
        assert!(!path.exists(), "a file was written");
    }
}
