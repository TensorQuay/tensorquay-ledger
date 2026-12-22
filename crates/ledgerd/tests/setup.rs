//! The guided set-up through `tql` and the running service (milestone M7, task 7b, part 2: SET-012 to SET-018 and
//! SET-023). Written before the code, from `docs/design/m7-shared-services.md`, "`tql setup` reaches the set-up by three
//! reads".
//!
//! As these tests use it: `tql setup --answers <file>` reads `setup.plan`, then applies the profile (`profile.apply`)
//! and each opening (`journal.post`), each with its key; its answer names the business, the answers' digest, the
//! profile's outcome, each opening, and the next steps. `--dry-run` makes nothing. `--ask` asks each question on
//! standard error and reads a line from standard input, asks a refused one again, writes the answers to `setup.toml`
//! (never over a file) and applies them. Without a terminal and without either, it is refused at once.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

mod support;
use support::Service;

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

/// A folder of the test's own, to run `tql` in.
fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "ledger-setup-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|time| time.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&path).unwrap();
    path
}

/// `tql` run in a folder with this credential and these lines on its standard input (none: not a terminal, empty).
fn tql_in(
    service: &Service,
    credential: &str,
    folder: &Path,
    arguments: &[&str],
    input: Option<&str>,
) -> (i32, Value, String) {
    let mut child = Command::new(program("tql"))
        .args(arguments)
        .current_dir(folder)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .arg("--output")
        .arg("json")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(input) = input {
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(input.as_bytes()).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

fn tql(service: &Service, arguments: &[&str]) -> (i32, Value) {
    let (code, said, _) = tql_in(
        service,
        &service.credential,
        &std::env::temp_dir(),
        arguments,
        None,
    );
    (code, said)
}

fn tql_ok(service: &Service, arguments: &[&str]) -> Value {
    let (code, said) = tql(service, arguments);
    assert_eq!(code, 0, "{arguments:?}: {said}");
    said["result"].clone()
}

async fn business(db: &TestDb) {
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
}

async fn service(db: &TestDb) -> Service {
    let mut service = Service::start(db);
    service.credential = db.credential("owner").await;
    service
}

async fn events(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// The balance of an account: its money in minor units, or the quantity of one SKU.
fn balance(service: &Service, account: &str, sku: Option<&str>) -> f64 {
    let listed = tql_ok(service, &["balance", "list", "--account", account]);
    listed["balances"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|row| row["sku"].as_str() == sku)
        .map(|row| match sku {
            Some(_) => row["quantity"]
                .as_str()
                .and_then(|text| text.parse().ok())
                .unwrap_or(f64::NAN),
            None => row["amount_minor"].as_f64().unwrap_or(f64::NAN),
        })
        .unwrap_or(0.0)
}

/// SET-012: a new business set up from its answers. SET-014: the same answers applied again.
#[tokio::test]
async fn set_012_and_014_a_business_set_up_from_its_answers_and_again() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let here = folder("012");
    let answers = fixture("setup.toml");
    let (code, said, _) = tql_in(
        &service,
        &service.credential,
        &here,
        &["setup", "--answers", &answers],
        None,
    );
    assert_eq!(code, 0, "{said}");
    let done = &said["result"];
    assert_eq!(done["business"], "Bugis Shoes");
    assert_eq!(done["digest"].as_str().map(str::len), Some(128), "{done}");
    assert!(done["profile"]["made"].as_i64().unwrap_or(0) > 0, "{done}");
    assert_eq!(done["openings"][0]["account"], "CASH", "{done}");
    let next = done["next"].to_string();
    assert!(next.contains("tql import upload items.csv"), "{next}");
    // its profile export holds what the answers made
    let profile = tql_ok(&service, &["profile", "export"]);
    let text = profile.to_string();
    for code in [
        "BUGIS",
        "LOC-BUGIS",
        "CASH",
        "SALES",
        "OPENING",
        "BND-OPENING",
        "cashier",
    ] {
        assert!(text.contains(&format!("\"{code}\"")), "{code}: {text}");
    }
    // CASH holds SGD 200.00 from the start of the day before the first day
    assert_eq!(balance(&service, "CASH", None), 20000.0);
    let made = events(&db).await;

    // SET-014: applied again: every step a replay, no new event
    let (code, again, _) = tql_in(
        &service,
        &service.credential,
        &here,
        &["setup", "--answers", &answers],
        None,
    );
    assert_eq!(code, 0, "{again}");
    assert_eq!(events(&db).await, made, "no new event: {again}");
    let replay = &again["result"];
    assert_eq!(
        replay["profile"]["made"], 0,
        "every step a replay: {replay}"
    );
    assert_eq!(replay["openings"][0]["replayed"], true, "{replay}");
    assert_eq!(replay["digest"], done["digest"]);
    assert_eq!(balance(&service, "CASH", None), 20000.0);
    std::fs::remove_dir_all(&here).ok();
    db.drop().await;
}

/// SET-013: ready for the first sale: the items and the opening stock imported, then a sale of one pair for cash.
#[tokio::test]
async fn set_013_ready_for_the_first_sale() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let here = folder("013");
    let (code, said, _) = tql_in(
        &service,
        &service.credential,
        &here,
        &["setup", "--answers", &fixture("setup.toml")],
        None,
    );
    assert_eq!(code, 0, "{said}");
    // the items, then the stock counted before the first day
    for (file, kind, mapping) in [
        ("items.csv", "items", vec!["--proposed"]),
        (
            "opening-stock.csv",
            "opening_balances",
            vec![
                "--proposed",
                "--fixed",
                "effective_at:2026-12-13T00:00:00+08:00",
            ],
        ),
    ] {
        let batch = tql_ok(
            &service,
            &["import", "upload", &fixture(file), "--kind", kind],
        )["batch"]
            .as_str()
            .unwrap()
            .to_string();
        let mut map = vec!["import", "map", "--batch", &batch];
        map.extend(mapping.iter().copied());
        tql_ok(&service, &map);
        tql_ok(&service, &["import", "preview", "--batch", &batch]);
        let applied = tql_ok(&service, &["import", "apply", "--batch", &batch]);
        assert_eq!(applied["state"], "applied", "{file}: {applied}");
    }
    assert_eq!(balance(&service, "LOC-BUGIS", Some("SHOE-38-BLK")), 5.0);
    // a sale: the pair out to the customer, the money into CASH
    tql_ok(
        &service,
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--line",
            "account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1",
            "--line",
            "account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1",
            "--key",
            "sale-1-pair",
        ],
    );
    tql_ok(
        &service,
        &[
            "journal",
            "post",
            "--kind",
            "money",
            "--line",
            "account=CASH,amount_minor=5900,currency=SGD",
            "--line",
            "account=SALES,amount_minor=-5900,currency=SGD",
            "--key",
            "sale-1-cash",
        ],
    );
    assert_eq!(balance(&service, "LOC-BUGIS", Some("SHOE-38-BLK")), 4.0);
    assert_eq!(balance(&service, "LOC-BUGIS", Some("SHOE-39-BLK")), 3.0);
    assert_eq!(balance(&service, "CASH", None), 25900.0);
    assert_eq!(balance(&service, "SALES", None), -5900.0);
    std::fs::remove_dir_all(&here).ok();
    db.drop().await;
}

/// SET-015: a dry run makes nothing. SET-017: without a terminal and without answers, refused at once.
#[tokio::test]
async fn set_015_and_017_a_dry_run_and_no_terminal() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let here = folder("015");
    let before = events(&db).await;
    let (code, said, _) = tql_in(
        &service,
        &service.credential,
        &here,
        &["setup", "--answers", &fixture("setup.toml"), "--dry-run"],
        None,
    );
    assert_eq!(code, 0, "{said}");
    let plan = &said["result"];
    assert_eq!(plan["dry_run"], true, "{plan}");
    assert!(
        plan["profile"]["plan"]
            .as_array()
            .map(Vec::len)
            .unwrap_or(0)
            > 0,
        "the steps listed: {plan}"
    );
    assert_eq!(
        plan["openings"][0]["inputs"]["effective_at"],
        "2026-12-13T00:00:00+08:00"
    );
    assert_eq!(events(&db).await, before, "nothing made");

    // SET-017: standard input is not a terminal, and neither --ask nor --answers: refused at once with the usage
    let (code, said, asked) = tql_in(&service, &service.credential, &here, &["setup"], None);
    assert_eq!(code, 4, "{said}");
    let message = said["error"]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("--answers") && message.contains("--ask"),
        "{said}"
    );
    assert!(!asked.contains("currency"), "nothing asked: {asked}");
    assert_eq!(events(&db).await, before, "nothing made");
    assert!(!here.join("setup.toml").exists(), "nothing written");
    std::fs::remove_dir_all(&here).ok();
    db.drop().await;
}

/// SET-016: the questions from standard input, one empty line taking a default and one bad answer given again.
/// SET-023: `--ask` never writes over a file.
#[tokio::test]
async fn set_016_and_023_the_questions_from_standard_input() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let here = folder("016");
    // the digest the answers file makes, by a dry run that makes nothing
    let (_, planned, _) = tql_in(
        &service,
        &service.credential,
        &here,
        &["setup", "--answers", &fixture("setup.toml"), "--dry-run"],
        None,
    );
    let digest = planned["result"]["digest"].clone();
    assert!(digest.is_string(), "{planned}");

    // currency: an empty line, SGD; the roles: owner, refused, then both
    let lines = "\n2026-12-14\nBUGIS Bugis shop\nCASH\nowner\nmanager, cashier\n200.00\n";
    let (code, said, asked) = tql_in(
        &service,
        &service.credential,
        &here,
        &["setup", "--ask"],
        Some(lines),
    );
    assert_eq!(code, 0, "{said}\n{asked}");
    assert!(asked.contains("[SGD]"), "the default in brackets: {asked}");
    assert!(
        asked.contains("owner is not a role the set-up offers"),
        "the bad answer asked again with why: {asked}"
    );
    assert_eq!(
        asked.matches("Which roles do the staff hold").count(),
        2,
        "{asked}"
    );
    assert_eq!(
        said["result"]["digest"], digest,
        "the same business as SET-012"
    );
    assert_eq!(balance(&service, "CASH", None), 20000.0);
    let written = std::fs::read_to_string(here.join("setup.toml")).unwrap();
    assert!(written.contains("BUGIS"), "{written}");

    // SET-023: setup.toml is there: refused before the first question, the file as it was
    let made = events(&db).await;
    let (code, said, asked) = tql_in(
        &service,
        &service.credential,
        &here,
        &["setup", "--ask"],
        Some(lines),
    );
    assert_eq!(code, 4, "{said}");
    assert!(!asked.contains("Which currency"), "nothing asked: {asked}");
    assert_eq!(
        std::fs::read_to_string(here.join("setup.toml")).unwrap(),
        written
    );
    assert_eq!(events(&db).await, made, "nothing made");
    // input that ends before the last question: refused, nothing written, nothing made
    let short = folder("016-short");
    let (code, said, _) = tql_in(
        &service,
        &service.credential,
        &short,
        &["setup", "--ask"],
        Some("\n2026-12-14\n"),
    );
    assert_eq!(code, 4, "{said}");
    assert!(!short.join("setup.toml").exists());
    assert_eq!(events(&db).await, made, "nothing made");
    std::fs::remove_dir_all(&here).ok();
    std::fs::remove_dir_all(&short).ok();
    db.drop().await;
}

/// SET-018: only the configuration group sets up: a member of staff, without it, is refused before any step.
#[tokio::test]
async fn set_018_only_the_configuration_group_sets_up() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    tql_ok(
        &service,
        &["actor", "add", "--code", "mei", "--kind", "person"],
    );
    tql_ok(
        &service,
        &[
            "role", "grant", "--actor", "mei", "--role", "staff", "--units", "ROOT",
        ],
    );
    let mei = db.credential("mei").await;
    let before = events(&db).await;
    let here = folder("018");
    let (code, said, _) = tql_in(
        &service,
        &mei,
        &here,
        &["setup", "--answers", &fixture("setup.toml")],
        None,
    );
    assert_eq!(code, 5, "{said}");
    assert_eq!(events(&db).await, before, "no event");
    std::fs::remove_dir_all(&here).ok();
    db.drop().await;
}

/// A step refused stops the set-up, with that step's answer: a business that already holds a role `cashier` of its own
/// is refused at that step, and no opening is posted.
#[tokio::test]
async fn set_012_a_step_refused_stops_the_set_up() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    tql_ok(
        &service,
        &[
            "role",
            "add",
            "--code",
            "cashier",
            "--name",
            "Till",
            "--for-kind",
            "agent",
        ],
    );
    let here = folder("012-refused");
    let (code, said, _) = tql_in(
        &service,
        &service.credential,
        &here,
        &["setup", "--answers", &fixture("setup.toml")],
        None,
    );
    assert_ne!(code, 0, "{said}");
    let message = said["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("cashier"), "the step named: {said}");
    let units = tql_ok(&service, &["unit", "list"]).to_string();
    assert!(
        !units.contains("BUGIS"),
        "looked at before the first step (M8): {units}"
    );
    assert_eq!(balance(&service, "CASH", None), 0.0, "no opening posted");
    std::fs::remove_dir_all(&here).ok();
    db.drop().await;
}

/// The cashier the set-up makes sees the documents of their own shop, and no other's (M8): the role is made by the
/// guided set-up itself, for two shops, and granted at one. Every item is theirs to read all the same.
#[tokio::test]
async fn the_cashier_it_makes_sees_their_own_shop_only() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let here = folder("cashier");
    let answers = std::fs::read_to_string(fixture("setup.toml"))
        .unwrap()
        .replace(
            "[opening_cash]",
            "[[locations]]\ncode = \"ORCHARD\"\nname = \"Orchard Road\"\n\n[opening_cash]",
        );
    std::fs::write(here.join("two.toml"), answers).unwrap();
    let (code, said, _) = tql_in(
        &service,
        &service.credential,
        &here,
        &["setup", "--answers", "two.toml"],
        None,
    );
    assert_eq!(code, 0, "{said}");
    tql_ok(
        &service,
        &[
            "item",
            "add",
            "--code",
            "SHOE",
            "--name",
            "Shoe",
            "--variant",
            "sku=SHOE-38",
            "--key",
            "i1",
        ],
    );
    for (person, shop) in [("tia", "BUGIS"), ("omar", "ORCHARD")] {
        tql_ok(
            &service,
            &[
                "actor", "add", "--code", person, "--kind", "person", "--key", person,
            ],
        );
        tql_ok(
            &service,
            &[
                "role",
                "grant",
                "--actor",
                person,
                "--role",
                "cashier",
                "--units",
                shop,
                "--key",
                &format!("g-{person}"),
            ],
        );
    }
    let mut numbers = Vec::new();
    for shop in ["BUGIS", "ORCHARD"] {
        let posted = tql_ok(
            &service,
            &[
                "journal",
                "post",
                "--kind",
                "money",
                "--unit",
                shop,
                "--line",
                "account=CASH,amount_minor=1000,currency=SGD",
                "--line",
                "account=SALES,amount_minor=-1000,currency=SGD",
                "--key",
                &format!("till-{shop}"),
            ],
        );
        numbers.push(posted["document"].as_str().unwrap().to_string());
    }
    let tia = db.credential("tia").await;
    let get = |number: &str| {
        tql_in(
            &service,
            &tia,
            &here,
            &["document", "get", "--number", number],
            None,
        )
    };
    let (code, own, _) = get(&numbers[0]);
    assert_eq!(code, 0, "{own}");
    assert_eq!(own["result"]["found"], true, "{own}");
    // another shop's is as one that does not exist
    let (code, theirs, _) = get(&numbers[1]);
    let (none_code, none, _) = get("J-999999");
    assert_eq!(code, none_code, "{theirs}");
    assert_eq!(
        theirs["result"].to_string(),
        none["result"].to_string().replace("J-999999", &numbers[1])
    );
    // and in lists: not one entry of the other shop
    let (code, entries, _) = tql_in(
        &service,
        &tia,
        &here,
        &[
            "entry",
            "list",
            "--from",
            "2026-01-01",
            "--to",
            "2099-12-31",
        ],
        None,
    );
    assert_eq!(code, 0, "{entries}");
    assert!(entries.to_string().contains(&numbers[0]), "{entries}");
    assert!(!entries.to_string().contains(&numbers[1]), "{entries}");
    let (code, items, _) = tql_in(
        &service,
        &tia,
        &here,
        &["record", "list", "--type", "item"],
        None,
    );
    assert_eq!(code, 0, "{items}");
    assert!(items.to_string().contains("SHOE"), "{items}");
    std::fs::remove_dir_all(&here).ok();
    db.drop().await;
}
