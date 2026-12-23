//! Tests of `ledgerd init` (milestone M1, task 8): the one way to create the business of a database, before the
//! service can serve it. Written before the code.
//!
//! `ledgerd init --business <name> --time-zone <zone>` signs in as the owner of the schema, as `migrate` does, and
//! creates the business and its built-in actor, the owner. It does so once: a database holds one business in M1.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use sqlx::Row;
use std::process::{Command, Output, Stdio};

mod support;

fn ledgerd(arguments: &[&str], settings: &[(String, String)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(arguments)
        .env_clear()
        .envs(settings.iter().cloned())
        .stdin(Stdio::null())
        .output()
        .expect("ledgerd runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

async fn count(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query(sql).fetch_one(&db.owner).await.unwrap().get(0)
}

#[tokio::test]
async fn init_creates_the_business_and_its_owner_once() {
    let db = support::fresh().await;
    let owner = db.env(Role::Owner);
    let first = ledgerd(
        &[
            "init",
            "--business",
            "Bugis Shoes",
            "--time-zone",
            "Asia/Singapore",
        ],
        &owner,
    );
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stderr));
    let said = text(&first.stdout);
    assert!(
        said.contains("Bugis Shoes") && said.contains("Asia/Singapore"),
        "{said}"
    );
    let row = sqlx::query("select name, time_zone from foundation.business")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(
        (row.get::<String, _>(0), row.get::<String, _>(1)),
        ("Bugis Shoes".into(), "Asia/Singapore".into())
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from foundation.actor where code = 'owner'"
        )
        .await,
        1
    );

    let second = ledgerd(
        &[
            "init",
            "--business",
            "Another Shop",
            "--time-zone",
            "Asia/Singapore",
        ],
        &owner,
    );
    assert_eq!(
        second.status.code(),
        Some(1),
        "a second business is refused"
    );
    assert!(
        text(&second.stderr).contains("Bugis Shoes"),
        "names the business there is: {}",
        text(&second.stderr)
    );
    assert_eq!(
        count(&db, "select count(*) from foundation.business").await,
        1,
        "nothing changed"
    );
    assert_eq!(
        count(&db, "select count(*) from foundation.actor").await,
        3,
        "the owner, and the two actors that ship with every business: the job worker's (M2, task 4) and the installer's (M7, task 2)"
    );
}

#[tokio::test]
async fn init_refuses_a_time_zone_the_database_does_not_know_and_writes_nothing() {
    let db = support::fresh().await;
    let out = ledgerd(
        &[
            "init",
            "--business",
            "Bugis Shoes",
            "--time-zone",
            "Asia/Nowhere",
        ],
        &db.env(Role::Owner),
    );
    assert_eq!(out.status.code(), Some(64));
    assert!(
        text(&out.stderr).contains("Asia/Nowhere"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(
        count(&db, "select count(*) from foundation.business").await,
        0
    );
}

#[tokio::test]
async fn init_names_what_is_missing() {
    let db = support::fresh().await;
    let owner = db.env(Role::Owner);
    for (arguments, missing) in [
        (&["init", "--time-zone", "Asia/Singapore"][..], "--business"),
        (&["init", "--business", "Bugis Shoes"][..], "--time-zone"),
        (
            &["init", "--business", "  ", "--time-zone", "Asia/Singapore"][..],
            "--business",
        ),
        (
            &[
                "init",
                "--business",
                "Bugis Shoes",
                "--time-zone",
                "Asia/Singapore",
                "--colour",
                "red",
            ][..],
            "--colour",
        ),
    ] {
        let out = ledgerd(arguments, &owner);
        assert_eq!(out.status.code(), Some(64), "{arguments:?}");
        assert!(
            text(&out.stderr).contains(missing),
            "{arguments:?}: {}",
            text(&out.stderr)
        );
    }
    assert_eq!(
        count(&db, "select count(*) from foundation.business").await,
        0
    );
}

#[tokio::test]
async fn init_signs_in_as_the_owner_of_the_schema() {
    let db = support::fresh().await;
    let out = ledgerd(
        &[
            "init",
            "--business",
            "Bugis Shoes",
            "--time-zone",
            "Asia/Singapore",
        ],
        &db.env(Role::App),
    );
    assert_eq!(
        out.status.code(),
        Some(78),
        "the service role's settings are not enough"
    );
    assert!(
        text(&out.stderr).contains("LEDGER_DB_OWNER_"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(
        count(&db, "select count(*) from foundation.business").await,
        0
    );
}

#[tokio::test]
async fn serve_on_a_database_without_a_business_says_to_run_init() {
    let db = support::fresh().await;
    let mut settings = db.env(Role::App);
    settings.push(("LEDGER_LISTEN".into(), "127.0.0.1:0".into()));
    let out = ledgerd(&["serve"], &settings);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("ledgerd init"),
        "{}",
        text(&out.stderr)
    );
}

/// The credential in a file, and whether the database holds it: its id, and the digest of its secret.
async fn holds(db: &TestDb, token: &str) -> bool {
    let Some((id, secret)) = token
        .strip_prefix("tqk1_")
        .and_then(|rest| rest.split_once('_'))
    else {
        return false;
    };
    sqlx::query_scalar::<_, i64>(
        "select count(*) from foundation.credential c join foundation.actor a on a.business_id = c.business_id \
            and a.id = c.actor_id where replace(c.id::text, '-', '') = $1 \
            and c.secret_digest = sha512(convert_to($2, 'UTF8')) and c.hash_alg = 'sha512' \
            and a.code = 'owner' and c.revoked_at is null",
    )
    .bind(id)
    .bind(secret)
    .fetch_one(&db.owner)
    .await
    .unwrap()
        == 1
}

#[tokio::test]
async fn init_writes_the_owners_first_credential_to_a_file_of_its_own_and_never_prints_it() {
    // M3, task 3: the owner's credential, made through the gate (an event), written to the file named, readable by
    // its owner only; and a new one when it is lost, by whoever holds the database owner's settings
    use std::os::unix::fs::PermissionsExt;
    let db = support::fresh().await;
    let owner = db.env(Role::Owner);
    let folder = std::env::temp_dir().join(format!("ledger-init-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("owner.credential");
    let _ = std::fs::remove_file(&file);
    let path = file.to_str().unwrap();
    let first = ledgerd(
        &[
            "init",
            "--business",
            "Bugis Shoes",
            "--time-zone",
            "Asia/Singapore",
            "--credential-file",
            path,
        ],
        &owner,
    );
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stderr));
    let token = std::fs::read_to_string(&file).unwrap().trim().to_string();
    assert!(token.starts_with("tqk1_"), "the file holds the credential");
    assert_eq!(
        std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600,
        "readable by its owner only"
    );
    let secret = &token[token.len() - 64..];
    assert!(
        !text(&first.stdout).contains(secret) && !text(&first.stderr).contains(secret),
        "never printed"
    );
    assert!(holds(&db, &token).await, "the database holds it, by digest");
    let issued = count(
        &db,
        "select count(*) from kernel.event where command = 'credential.issue'",
    )
    .await;
    assert_eq!(issued, 1, "made through the gate, as an event");

    // lost: a new one, by the database owner's settings; an existing file is not overwritten
    let refused = ledgerd(
        &["credential", "reset-owner", "--credential-file", path],
        &owner,
    );
    assert_ne!(
        refused.status.code(),
        Some(0),
        "the file exists: {}",
        text(&refused.stderr)
    );
    let fresh = folder.join("owner-2.credential");
    let _ = std::fs::remove_file(&fresh);
    let second = ledgerd(
        &[
            "credential",
            "reset-owner",
            "--credential-file",
            fresh.to_str().unwrap(),
        ],
        &owner,
    );
    assert_eq!(second.status.code(), Some(0), "{}", text(&second.stderr));
    let new_token = std::fs::read_to_string(&fresh).unwrap().trim().to_string();
    assert!(
        new_token != token && holds(&db, &new_token).await,
        "a second, working credential"
    );
    // the lost one stops working, revoked through the gate as an event (OPERATING: "The old one stops working"; found
    // by M7, task 11a's OPC-004: the reset issued a new credential and left the lost one working)
    assert!(
        !holds(&db, &token).await,
        "the lost credential stops working"
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where command = 'credential.revoke'"
        )
        .await,
        1,
        "revoked through the gate, as an event; the refused reset revoked nothing"
    );
    // after a theft everybody's: another person's key, an enrolment waiting and a sign-in open on the page too (M8)
    sqlx::raw_sql(
        "insert into foundation.actor (business_id, code, kind, display_name) \
         select id, 'mei', 'person', 'Mei' from foundation.business",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    db.credential("mei").await;
    assert_eq!(
        count(
            &db,
            "select count(*) from foundation.credential where revoked_at is null"
        )
        .await,
        2,
        "the owner's and another person's"
    );
    sqlx::raw_sql(
        "insert into foundation.sign_in_link (business_id, actor_id, token_digest, expires_at, created_event_id) \
         select a.business_id, a.id, decode(repeat('ab', 64), 'hex'), clock_timestamp() + interval '1 day', \
                (select id from kernel.event order by seq limit 1) from foundation.actor a where a.code = 'owner'",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let third = folder.join("owner-3.credential");
    let _ = std::fs::remove_file(&third);
    let stolen = ledgerd(
        &[
            "credential",
            "reset-owner",
            "--credential-file",
            third.to_str().unwrap(),
            "--stolen",
        ],
        &owner,
    );
    assert_eq!(stolen.status.code(), Some(0), "{}", text(&stolen.stderr));
    let last = std::fs::read_to_string(&third).unwrap().trim().to_string();
    assert!(holds(&db, &last).await, "the owner's new one works");
    assert!(!holds(&db, &new_token).await, "no other does");
    assert_eq!(
        count(
            &db,
            "select count(*) from foundation.credential where revoked_at is null"
        )
        .await,
        1
    );
    assert_eq!(
        count(&db, "select count(*) from foundation.sign_in_link where confirmed_event_id is null and expires_at > clock_timestamp()").await,
        0,
        "a link waiting enrols no one"
    );
    std::fs::remove_dir_all(&folder).ok();
}
