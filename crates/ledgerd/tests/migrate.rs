//! Tests of `ledgerd migrate` (milestone M1, task 3): the real program, run against a database of its own.
//! Written before the code.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use sqlx::Row;
use std::process::{Command, Output};

fn ledgerd(arguments: &[&str], settings: &[(String, String)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(arguments)
        .env_clear()
        .envs(settings.iter().cloned())
        .output()
        .expect("ledgerd runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[tokio::test]
async fn ledgerd_migrate_brings_an_empty_database_up_to_date_and_says_what_it_did() {
    let db = TestDb::empty().await;
    let settings = db.env(Role::Owner);

    let first = ledgerd(&["migrate"], &settings);
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stderr));
    let said = text(&first.stdout);
    assert!(said.contains("applied 112 migrations"), "{said}");
    assert!(
        said.contains("0001")
            && said.contains("0002")
            && said.contains("0003")
            && said.contains("0004")
            && said.contains("0005")
            && said.contains("0006")
            && said.contains("0007")
            && said.contains("0008")
            && said.contains("0009")
            && said.contains("0010")
            && said.contains("0011")
            && said.contains("0012")
            && said.contains("0013")
            && said.contains("0014")
            && said.contains("0015")
            && said.contains("0016")
            && said.contains("0017")
            && said.contains("0018")
            && said.contains("0019")
            && said.contains("0020")
            && said.contains("0021")
            && said.contains("0022")
            && said.contains("0023")
            && said.contains("0024")
            && said.contains("0025")
            && said.contains("0026")
            && said.contains("0027")
            && said.contains("0028")
            && said.contains("0029")
            && said.contains("0030"),
        "{said}"
    );
    assert!(said.contains("version 112"), "{said}");
    let tables: i64 =
        sqlx::query("select count(*) from pg_tables where schemaname in ('foundation', 'kernel')")
            .fetch_one(&db.owner)
            .await
            .unwrap()
            .get(0);
    assert_eq!(
        tables, 39,
        "M1's nine; party, party_version, party_role, party_role_kind; item_version, external_id; numbering, document, document_line, document_status, workflow_move; M3: org_unit, access_epoch, dimension, dimension_value, credential; M5: field_def, field_name, dictionary_epoch, record_custom, line_custom, record_custom_personal; M7: sign_in_link, sign_in_code, page_session; M8: link_kind, document_link, valuation, tax_code, purchase_invoice (control's follow_up, task, template and settings are not counted here)"
    );

    let second = ledgerd(&["migrate"], &settings);
    assert_eq!(second.status.code(), Some(0));
    let said = text(&second.stdout);
    assert!(said.contains("nothing to apply"), "{said}");
    assert!(said.contains("version 112"), "{said}");
    db.drop().await;
}

#[tokio::test]
async fn ledgerd_migrate_fails_plainly_and_keeps_its_secrets() {
    let db = TestDb::empty().await;
    let right = db.env(Role::Owner);
    let secret = right
        .iter()
        .find(|(name, _)| name == "LEDGER_DB_OWNER_PASSWORD")
        .map(|(_, value)| value.clone())
        .unwrap();

    // a wrong password: a plain error, exit code 1, and neither password in what is printed
    let guess = format!("not-{}", "the-right-one");
    let wrong: Vec<(String, String)> = right
        .iter()
        .map(|(name, value)| {
            if name == "LEDGER_DB_OWNER_PASSWORD" {
                (name.clone(), guess.clone())
            } else {
                (name.clone(), value.clone())
            }
        })
        .collect();
    let out = ledgerd(&["migrate"], &wrong);
    assert_eq!(out.status.code(), Some(1));
    let printed = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert!(
        printed.contains("ledger_owner@"),
        "it says who could not sign in: {printed}"
    );
    assert!(
        !printed.contains(&guess) && !printed.contains(&secret),
        "{printed}"
    );

    // a setting that is missing is named, with exit code 78
    let missing: Vec<(String, String)> = right
        .iter()
        .filter(|(name, _)| name != "LEDGER_DB_HOST")
        .cloned()
        .collect();
    let out = ledgerd(&["migrate"], &missing);
    assert_eq!(out.status.code(), Some(78));
    let printed = text(&out.stderr);
    assert!(printed.contains("LEDGER_DB_HOST"), "{printed}");
    assert!(!printed.contains(&secret), "{printed}");

    // nobody listens there: a plain error, and no endless wait
    let nowhere: Vec<(String, String)> = right
        .iter()
        .map(|(name, value)| {
            if name == "LEDGER_DB_PORT" {
                (name.clone(), String::from("9"))
            } else {
                (name.clone(), value.clone())
            }
        })
        .collect();
    let started = std::time::Instant::now();
    let out = ledgerd(&["migrate"], &nowhere);
    assert_eq!(out.status.code(), Some(1));
    assert!(started.elapsed().as_secs() < 20, "it gave up in good time");
    assert!(
        text(&out.stderr).contains("127.0.0.1:9"),
        "{}",
        text(&out.stderr)
    );

    // the service role may not migrate
    let out = ledgerd(&["migrate"], &db.env(Role::App));
    assert_eq!(
        out.status.code(),
        Some(78),
        "the owner's settings are missing: {}",
        text(&out.stderr)
    );
    db.drop().await;
}

#[test]
fn ledgerd_refuses_what_it_does_not_know() {
    for arguments in [vec![], vec!["sideways"], vec!["migrate", "--force"]] {
        let out = ledgerd(&arguments, &[]);
        assert_eq!(out.status.code(), Some(64), "{arguments:?}");
        assert!(
            text(&out.stderr).contains("usage: ledgerd"),
            "{arguments:?}"
        );
        assert!(out.stdout.is_empty());
    }
}
