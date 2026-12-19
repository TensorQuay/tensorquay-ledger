//! The records files through `tql` and the running service (milestone M7, task 8b: EXD-004's import, EXD-005).
//! Written before the code, from `docs/design/m7-shared-services.md`, "Task 8 in detail" and "Task 8b: what reading
//! the code settled".
//!
//! As these tests use them:
//!   tql export records <party | item | accounts> --file <path>: the records as a CSV with the import's own column
//!     names, saved once the bytes are their digest; the answer names the file, its rows and what it left out.
//!   A second business takes the first's company profile (task 7a), then imports the files with the import's proposal
//!     as it stands: no column named by hand.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Command;

mod support;
use support::Service;

fn fixture(name: &str) -> String {
    format!(
        "{}/../tql/tests/fixtures/import/{name}",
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

async fn business(db: &TestDb, name: &str) -> Service {
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(["init", "--business", name, "--time-zone", "Asia/Singapore"])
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
    service
}

/// A folder of the test's own.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "ledgerd-records-{}-{name}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn path(folder: &std::path::Path, name: &str) -> String {
    folder.join(name).to_str().unwrap().to_string()
}

/// A file uploaded, mapped with the proposal and what is given, previewed and applied: the preview's counts.
fn imported(service: &Service, file: &str, kind: &str, mapping: &[&str]) -> Value {
    let batch = tql_ok(service, &["import", "upload", file, "--kind", kind])["batch"]
        .as_str()
        .unwrap()
        .to_string();
    let mut arguments = vec!["import", "map", "--batch", &batch, "--proposed"];
    arguments.extend(mapping);
    let mapped = tql_ok(service, &arguments);
    assert_eq!(mapped["state"], "mapped", "{mapped}");
    let preview = tql_ok(service, &["import", "preview", "--batch", &batch]);
    let applied = tql_ok(service, &["import", "apply", "--batch", &batch]);
    assert_eq!(applied["state"], "applied", "{applied}");
    preview["counts"].clone()
}

/// The first business: a party field, an account that holds nothing, its people (names with a comma, quotes, a line
/// break and a formula) and the shoes, each with a size and a colour.
fn first_business(service: &Service, folder: &std::path::Path) {
    for words in [
        "field add --record-type party --name tier --data-type text",
        "account add --code TILL --name Till --kind money --currency SGD",
        "account add --code BND-RETURNS --name Returns --kind boundary",
    ] {
        let arguments: Vec<&str> = words.split(' ').collect();
        tql_ok(service, &arguments);
    }
    let people = path(folder, "people.csv");
    std::fs::write(
        &people,
        "code,name,kind,roles,phone,tier\n\
         C-0001,\"Tan, Ah Kow\",person,customer,+65 8000 0001,gold\n\
         C-0002,\"Acme \"\"Shoes\"\"\",organisation,supplier;customer,,silver\n\
         C-0003,\"=HYPERLINK(\"\"x\"\")\",person,customer,,\n\
         C-0004,\"Line one\nline two\",person,customer,,gold\n",
    )
    .unwrap();
    assert_eq!(
        imported(service, &people, "parties", &[]),
        json!({"would_be_done": 4})
    );
    imported(
        service,
        &fixture("items-shoes.csv"),
        "items",
        &["--columns", "7:attribute.size;8:attribute.colour"],
    );
}

/// The second business: the first's company profile, so it has the same fields and accounts.
async fn second_business(db: &TestDb, first: &Service, folder: &std::path::Path) -> Service {
    let profile = path(folder, "profile.toml");
    tql_ok(first, &["profile", "export", "--file", &profile]);
    let second = business(db, "Bugis Shoes Orchard").await;
    tql_ok(&second, &["profile", "apply", &profile, "--key", "apply-1"]);
    second
}

/// The names `record.list` gives, by code.
fn names(service: &Service) -> Vec<(String, String)> {
    tql_ok(service, &["record", "list", "--type", "party"])["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| {
            (
                record["code"].as_str().unwrap().to_string(),
                record["name"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect()
}

/// EXD-004 (the parties file): commas, quotes and a line break quoted; `=HYPERLINK("x")` written behind the guard
/// and its quotes doubled; a phone that starts with `+` guarded too. Imported into a second business with the
/// proposal alone, every row would be done and is; read back, every name is the one written, the guard taken off.
#[tokio::test]
async fn exd_004_the_parties_file_is_safe_and_reads_back() {
    let first_db = support::fresh().await;
    let first = business(&first_db, "Bugis Shoes").await;
    let here = folder("exd-004");
    first_business(&first, &here);
    let file = path(&here, "parties.csv");
    let saved = tql_ok(&first, &["export", "records", "party", "--file", &file]);
    assert_eq!(json!([saved["file"], saved["rows"]]), json!([file, 4]));
    let text = std::fs::read_to_string(&file).unwrap();
    for written in [
        "\"Tan, Ah Kow\"",
        "\"Acme \"\"Shoes\"\"\"",
        "\"Line one\nline two\"",
        "\"'=HYPERLINK(\"\"x\"\")\"",
        ",'+65 8000 0001,",
    ] {
        assert!(text.contains(written), "{written} not in {text}");
    }
    assert!(
        text.starts_with("code,kind,name,roles,phone,email,tier\r\n"),
        "{text}"
    );

    let second_db = support::fresh().await;
    let second = second_business(&second_db, &first, &here).await;
    assert_eq!(
        imported(&second, &file, "parties", &[]),
        json!({"would_be_done": 4})
    );
    let read_back = names(&second);
    assert_eq!(read_back, names(&first));
    assert_eq!(
        read_back[2].1, "=HYPERLINK(\"x\")",
        "the guard is taken off"
    );
    first_db.drop().await;
    second_db.drop().await;
}

/// EXD-005: the parties and items files of the first business, imported into a second with the proposal alone,
/// exported again: byte for byte the first files. Accounts have no import; the accounts file of each holds its
/// `account.list` rows, the account that holds nothing too, and the two are the same, as the profile made them.
#[tokio::test]
async fn exd_005_records_round_trip() {
    let first_db = support::fresh().await;
    let first = business(&first_db, "Bugis Shoes").await;
    let here = folder("exd-005");
    first_business(&first, &here);
    let export = |service: &Service, kind: &str, name: &str| -> Vec<u8> {
        let file = path(&here, name);
        let saved = tql_ok(service, &["export", "records", kind, "--file", &file]);
        assert_eq!(saved["file"], file.as_str());
        std::fs::read(&file).unwrap()
    };
    let parties = export(&first, "party", "parties-1.csv");
    let items = export(&first, "item", "items-1.csv");
    let accounts = export(&first, "accounts", "accounts-1.csv");
    let items_text = String::from_utf8(items.clone()).unwrap();
    assert!(
        items_text
            .starts_with("code,name,kind,unit,sku,barcode,attribute.colour,attribute.size\r\n"),
        "{items_text}"
    );
    assert_eq!(
        items_text.matches("\r\n").count(),
        13,
        "a header and twelve variants"
    );

    let second_db = support::fresh().await;
    let second = second_business(&second_db, &first, &here).await;
    assert_eq!(
        imported(&second, &path(&here, "parties-1.csv"), "parties", &[]),
        json!({"would_be_done": 4})
    );
    assert_eq!(
        imported(&second, &path(&here, "items-1.csv"), "items", &[]),
        json!({"would_be_done": 12})
    );
    assert_eq!(
        export(&second, "party", "parties-2.csv"),
        parties,
        "parties"
    );
    assert_eq!(export(&second, "item", "items-2.csv"), items, "items");

    // accounts: account.list's rows, the empty ones too; the same in both
    let listed = tql_ok(&first, &["account", "list"])["accounts"]
        .as_array()
        .unwrap()
        .len();
    let accounts_text = String::from_utf8(accounts.clone()).unwrap();
    assert_eq!(
        accounts_text.matches("\r\n").count(),
        listed + 1,
        "{accounts_text}"
    );
    assert!(
        accounts_text.contains("\r\nBND-RETURNS,Returns,boundary,,,yes\r\n"),
        "{accounts_text}"
    );
    assert_eq!(
        export(&second, "accounts", "accounts-2.csv"),
        accounts,
        "accounts"
    );
    first_db.drop().await;
    second_db.drop().await;
}
