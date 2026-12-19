//! The can-and-cannot table (milestone M3, task 8: case ACC-001, and the cells of ACC-010 to ACC-015 that M3 proves),
//! through `tql` and the real service, each actor signed in with its own credential. Written before task 8's code; the
//! behaviour it tests was built in tasks 3 to 7, so its breaks prove it.
//!
//! Every "no" is exit 5 with nothing written; every allowed cell is exit 0. The approval cells, "fields only" and
//! "propose only" are proven in M4 and M5 (`docs/design/m3-access-structure.md`, section 3).

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use sqlx::Row;
use std::path::PathBuf;
use std::process::Command;

mod support;
use support::Service;

fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{} is not built: run the whole check first",
        path.display()
    );
    path
}

/// `tql` as one actor: its exit code and its reply.
fn tql(service: &Service, credential: &str, arguments: &[&str]) -> (i32, Value) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .output()
        .unwrap();
    let reply = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    (out.status.code().unwrap_or(-1), reply)
}

/// The shop of ACC-001, its people and their grants, set up by the owner through `tql`; each actor's credential.
async fn shop_with_people() -> (TestDb, Service, Vec<(&'static str, String)>) {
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
    let service = Service::start(&db);
    let owner = db.credential("owner").await;

    // the shop, its people and their grants, set up by the owner through tql
    let setup: &[&[&str]] = &[
        &[
            "unit", "add", "--code", "RETAIL", "--name", "Retail", "--key", "s1",
        ],
        &[
            "unit",
            "add",
            "--code",
            "SHOP-BUGIS",
            "--name",
            "Bugis",
            "--under",
            "RETAIL",
            "--key",
            "s2",
        ],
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
            "--allow-negative",
            "true",
            "--key",
            "s3",
        ],
        &[
            "account",
            "add",
            "--code",
            "SALES",
            "--name",
            "Sales",
            "--kind",
            "money",
            "--currency",
            "SGD",
            "--allow-negative",
            "true",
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
            "party",
            "add",
            "--code",
            "P-ALICE",
            "--kind",
            "person",
            "--name",
            "Alice Tan",
            "--phone",
            "+65 8000 0001",
            "--roles",
            "customer",
            "--key",
            "s6",
        ],
        &[
            "actor", "add", "--code", "mgr", "--kind", "person", "--key", "s7",
        ],
        &[
            "actor", "add", "--code", "staff", "--kind", "person", "--key", "s8",
        ],
        &[
            "actor", "add", "--code", "acct", "--kind", "person", "--key", "s9",
        ],
        &[
            "actor", "add", "--code", "agent-a", "--kind", "agent", "--for", "staff", "--key",
            "s10",
        ],
        &[
            "actor", "add", "--code", "agent-b", "--kind", "agent", "--for", "mgr", "--key", "s11",
        ],
        &[
            "role", "grant", "--actor", "mgr", "--role", "manager", "--units", "RETAIL", "--key",
            "s12",
        ],
        &[
            "role",
            "grant",
            "--actor",
            "staff",
            "--role",
            "staff",
            "--units",
            "SHOP-BUGIS",
            "--key",
            "s13",
        ],
        &[
            "role",
            "grant",
            "--actor",
            "acct",
            "--role",
            "accountant",
            "--key",
            "s14",
        ],
        &[
            "role",
            "grant",
            "--actor",
            "agent-a",
            "--role",
            "assistant-agent",
            "--units",
            "SHOP-BUGIS",
            "--key",
            "s15",
        ],
        &[
            "role",
            "grant",
            "--actor",
            "agent-b",
            "--role",
            "back-office-agent",
            "--units",
            "RETAIL",
            "--key",
            "s16",
        ],
        &[
            "permission",
            "set",
            "--role",
            "manager",
            "--resource",
            "group:journal",
            "--scope",
            "unit",
            "--limits",
            "amount_minor:200000;currency:SGD;per_day:10",
            "--key",
            "s17",
        ],
    ];
    for args in setup {
        let (code, reply) = tql(&service, &owner, args);
        assert_eq!(code, 0, "{args:?}: {reply}");
    }
    let mut credentials = vec![("owner", owner.clone())];
    for actor in ["mgr", "staff", "acct", "agent-a", "agent-b"] {
        let (code, reply) = tql(
            &service,
            &owner,
            &[
                "credential",
                "issue",
                "--actor",
                actor,
                "--key",
                &format!("c-{actor}"),
            ],
        );
        assert_eq!(code, 0, "{reply}");
        credentials.push((
            actor,
            reply["result"]["credential"].as_str().unwrap().to_string(),
        ));
    }
    (db, service, credentials)
}

#[tokio::test]
async fn acc_001_the_can_and_cannot_table_of_the_starter_roles_through_tql() {
    let (db, service, credentials) = shop_with_people().await;

    // the table: for each role, each cell, what tql must answer (0 done, 5 not permitted)
    #[rustfmt::skip]
    // "fields" is ACC-011's "fields only" (M5, task 5): a manager changes the business's fields and no other
    // configuration
    let table: [(&str, [i32; 8], bool); 6] = [
        //            change   read   add       post     read      config  fields  audit    sees personal
        //            master   master customer  journal  journals
        ("owner",    [0,       0,     0,        0,       0,        0,      0,      0],      true),
        ("mgr",      [0,       0,     0,        0,       0,        5,      0,      5],      true),
        ("staff",    [5,       0,     0,        5,       5,        5,      5,      5],      true),
        ("acct",     [5,       0,     5,        5,       0,        5,      5,      0],      false),
        ("agent-a",  [5,       0,     0,        5,       5,        5,      5,      5],      true),
        ("agent-b",  [0,       0,     0,        0,       0,        5,      5,      5],      true),
    ];
    let events_before: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let mut written = 0;
    for (n, (actor, cells, sees_personal)) in table.iter().enumerate() {
        let credential = &credentials.iter().find(|(who, _)| who == actor).unwrap().1;
        let key = |cell: &str| format!("{actor}-{cell}");
        let account = format!("LOC-{n}");
        let customer = format!("P-NEW-{n}");
        let unit = format!("U-{n}");
        let field = format!("field_{n}");
        let tries: [(&str, Vec<String>); 8] = [
            (
                "change master data",
                [
                    "account",
                    "add",
                    "--code",
                    &account,
                    "--name",
                    "x",
                    "--kind",
                    "quantity",
                    "--unit",
                    "SHOP-BUGIS",
                    "--key",
                    &key("master"),
                ]
                .map(String::from)
                .to_vec(),
            ),
            (
                "read master data",
                ["record", "get", "--type", "item", "--code", "SHOE"]
                    .map(String::from)
                    .to_vec(),
            ),
            (
                "add a customer",
                [
                    "party",
                    "add",
                    "--code",
                    &customer,
                    "--kind",
                    "person",
                    "--name",
                    "New",
                    "--roles",
                    "customer",
                    "--key",
                    &key("customer"),
                ]
                .map(String::from)
                .to_vec(),
            ),
            (
                "post a journal",
                [
                    "journal",
                    "post",
                    "--kind",
                    "money",
                    "--unit",
                    "SHOP-BUGIS",
                    "--line",
                    "account=CASH,amount_minor=1000,currency=SGD",
                    "--line",
                    "account=SALES,amount_minor=-1000,currency=SGD",
                    "--key",
                    &key("journal"),
                ]
                .map(String::from)
                .to_vec(),
            ),
            (
                "read journals",
                ["balance", "list"].map(String::from).to_vec(),
            ),
            (
                "change configuration",
                [
                    "unit",
                    "add",
                    "--code",
                    &unit,
                    "--name",
                    "x",
                    "--under",
                    "RETAIL",
                    "--key",
                    &key("config"),
                ]
                .map(String::from)
                .to_vec(),
            ),
            (
                "change fields",
                [
                    "field",
                    "add",
                    "--record-type",
                    "item",
                    "--name",
                    &field,
                    "--data-type",
                    "text",
                    "--key",
                    &key("fields"),
                ]
                .map(String::from)
                .to_vec(),
            ),
            (
                "read the audit trail",
                ["event", "list"].map(String::from).to_vec(),
            ),
        ];
        for ((what, args), expected) in tries.iter().zip(cells) {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let (code, reply) = tql(&service, credential, &args);
            assert_eq!(
                code,
                *expected,
                "{actor} may {}{what}: {reply}",
                if *expected == 0 { "" } else { "not " }
            );
            if code == 0 && ["add", "post"].contains(&args[1]) {
                written += 1;
            }
        }
        let (code, reply) = tql(
            &service,
            credential,
            &["record", "get", "--type", "party", "--code", "P-ALICE"],
        );
        assert_eq!(code, 0, "{actor} reads P-ALICE: {reply}");
        let phone = &reply["result"]["record"]["phone"];
        assert_eq!(
            !phone.is_null(),
            *sees_personal,
            "{actor} and Alice's phone: {reply}"
        );
    }
    let events_after: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(
        events_after - events_before,
        written,
        "one event for each allowed write, none for a refusal"
    );
}

#[tokio::test]
async fn acc_003_a_refused_sign_in_through_tql_is_exit_5_and_says_only_not_permitted() {
    // Found by the rehearsal of the hand-check sheet (M3, task 9): tql asked for the registry first, and a refusal
    // there came out as exit 1, "the service did not give its registry (403)". A refused sign-in is `forbidden`, exit
    // 5, with the same words whatever the reason (design, section 5.1), and nothing is written.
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
    let service = Service::start(&db);
    let owner = db.credential("owner").await;
    let (code, reply) = tql(
        &service,
        &owner,
        &["credential", "issue", "--actor", "owner", "--key", "second"],
    );
    assert_eq!(code, 0, "{reply}");
    let revoked = reply["result"]["credential"].as_str().unwrap().to_string();
    let (code, reply) = tql(
        &service,
        &owner,
        &[
            "credential",
            "revoke",
            "--credential",
            reply["result"]["credential_id"].as_str().unwrap(),
            "--key",
            "gone",
        ],
    );
    assert_eq!(code, 0, "{reply}");
    let events_before: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    for (why, credential) in [
        ("none", ""),
        ("not one", "not-a-credential"),
        ("revoked", revoked.as_str()),
    ] {
        for arguments in [
            &["balance", "list"][..],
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
            ][..],
        ] {
            let (code, reply) = tql(&service, credential, arguments);
            assert_eq!(code, 5, "{why}, {arguments:?}: {reply}");
            assert_eq!(
                (
                    reply["error"]["code"].as_str(),
                    reply["error"]["message"].as_str()
                ),
                (Some("forbidden"), Some("not permitted")),
                "{why}, {arguments:?}: {reply}"
            );
        }
    }
    let events_after: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(events_after, events_before, "nothing was written");
}

#[tokio::test]
async fn gat_011_through_tql_a_preview_a_sale_by_another_and_the_stale_commit() {
    // M4, task 3, end to end: the owner previews a sale and keeps its token; the manager sells a pair from the same
    // place; the owner's commit with the token is a conflict, exit 6, and nothing is written. Without the token, the
    // same commit is judged on the state as it is.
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
    let service = Service::start(&db);
    let owner = db.credential("owner").await;
    for args in [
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
        ][..],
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
            "s2",
        ][..],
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
            "s3",
        ][..],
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
            "s4",
        ][..],
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--key",
            "s5",
            "--line",
            "account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=5",
            "--line",
            "account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-5",
        ][..],
        &[
            "actor", "add", "--code", "mgr", "--kind", "person", "--key", "s6",
        ][..],
        &[
            "role", "grant", "--actor", "mgr", "--role", "manager", "--units", "ROOT", "--key",
            "s7",
        ][..],
    ] {
        let (code, reply) = tql(&service, &owner, args);
        assert_eq!(code, 0, "{args:?}: {reply}");
    }
    let (code, reply) = tql(
        &service,
        &owner,
        &["credential", "issue", "--actor", "mgr", "--key", "c1"],
    );
    assert_eq!(code, 0, "{reply}");
    let mgr = reply["result"]["credential"].as_str().unwrap().to_string();
    let sale = |n: &str| {
        vec![
            "journal".to_string(),
            "post".into(),
            "--kind".into(),
            "quantity".into(),
            "--line".into(),
            format!("account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-{n}"),
            "--line".into(),
            format!("account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity={n}"),
        ]
    };
    let with = |base: Vec<String>, more: &[&str]| -> Vec<String> {
        base.into_iter()
            .chain(more.iter().map(|s| s.to_string()))
            .collect()
    };
    let preview = with(sale("2"), &["--dry-run"]);
    let (code, reply) = tql(&service, &owner, &words(&preview));
    assert_eq!(code, 0, "{reply}");
    let token = reply["state_token"]
        .as_str()
        .expect("the preview's token")
        .to_string();
    let other = with(sale("1"), &["--key", "mgr-1"]);
    let (code, reply) = tql(&service, &mgr, &words(&other));
    assert_eq!(code, 0, "the manager sells one: {reply}");
    let events_before: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let stale = with(sale("2"), &["--key", "own-1", "--state-token", &token]);
    let (code, reply) = tql(&service, &owner, &words(&stale));
    assert_eq!(code, 6, "{reply}");
    assert_eq!(
        reply["error"]["rule"]["id"], "gate.state-changed",
        "{reply}"
    );
    let events_after: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(events_after, events_before, "nothing was written");
    let fresh = with(sale("2"), &["--key", "own-2"]);
    let (code, reply) = tql(&service, &owner, &words(&fresh));
    assert_eq!(
        code, 0,
        "without the token, judged on the state as it is: {reply}"
    );
}

/// The words of a command line, as `tql` takes them.
fn words(line: &[String]) -> Vec<&str> {
    line.iter().map(String::as_str).collect()
}

// M4, task 10: the approval column of the can-and-cannot table, and the held journal, through `tql` (ACC-010, 011, 014
// and 015's approval cells; GAT-012, 017, 018 end to end). Written before the code, from `docs/design/m4-gate-tql.md`,
// section 12 ("Task 10 in detail").

async fn events(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// The latest event of a command: who made it, and who approved it.
async fn last_event_of(db: &TestDb, command: &str) -> (String, Option<String>) {
    let row = sqlx::query(
        "select a.code, x.code from kernel.event e \
           join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
           left join foundation.actor x on x.business_id = e.business_id and x.id = e.approved_by \
          where e.command = $1 order by e.seq desc limit 1",
    )
    .bind(command)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    (row.get(0), row.get(1))
}

/// The number of the request a held command's reply names.
fn request_of(reply: &Value) -> String {
    reply["error"]["facts"]["request"]
        .as_str()
        .unwrap_or_else(|| panic!("no request in {reply}"))
        .to_string()
}

/// A request's status, read through `tql`.
fn status_of(service: &Service, credential: &str, request: &str) -> String {
    let (code, reply) = tql(
        service,
        credential,
        &["approval", "get", "--request", request],
    );
    assert_eq!(code, 0, "{reply}");
    reply["result"]["status"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn money_journal(amount_minor: i64, key: &str) -> Vec<String> {
    [
        "journal",
        "post",
        "--kind",
        "money",
        "--unit",
        "SHOP-BUGIS",
        "--line",
        &format!("account=CASH,amount_minor={amount_minor},currency=SGD"),
        "--line",
        &format!("account=SALES,amount_minor=-{amount_minor},currency=SGD"),
        "--key",
        key,
    ]
    .map(String::from)
    .to_vec()
}

#[tokio::test]
async fn acc_010_to_015_the_approval_column_through_tql() {
    let (db, service, credentials) = shop_with_people().await;
    let credential = |actor: &str| {
        credentials
            .iter()
            .find(|(who, _)| *who == actor)
            .unwrap()
            .1
            .clone()
    };
    let owner = credential("owner");
    let mgr = credential("mgr");
    let (code, reply) = tql(
        &service,
        &owner,
        &[
            "rule",
            "set",
            "--code",
            "journal.big",
            "--applies-to",
            "group:journal",
            "--effect",
            "approval",
            "--fact",
            "amount_minor",
            "--currency",
            "SGD",
            "--over",
            "50000",
            "--key",
            "r1",
        ],
    );
    assert_eq!(code, 0, "{reply}");

    // the manager's SGD 600.00 is held; no one but a person who may decide it can
    let (code, reply) = tql(&service, &mgr, &words(&money_journal(60000, "m1")));
    assert_eq!(code, 3, "held: {reply}");
    assert_eq!(reply["error"]["rule"]["id"], "journal.big");
    let first = request_of(&reply);
    // ACC-014, 015 "never" (ACC-007): even given a permission to decide, an agent does not decide (added after the
    // first run of the breaks: without it, the permission refused the agents before the rule "agents never decide")
    let (code, reply) = tql(
        &service,
        &owner,
        &[
            "permission",
            "set",
            "--role",
            "back-office-agent",
            "--resource",
            "group:approval",
            "--scope",
            "unit",
            "--key",
            "p0",
        ],
    );
    assert_eq!(code, 0, "{reply}");
    let before = events(&db).await;
    for actor in ["staff", "acct", "agent-a", "agent-b"] {
        for decision in ["approve", "reject"] {
            let (code, reply) = tql(
                &service,
                &credential(actor),
                &[
                    "approval",
                    decision,
                    "--request",
                    &first,
                    "--key",
                    &format!("{actor}-{decision}"),
                ],
            );
            assert_eq!(code, 5, "{actor} may not {decision}: {reply}");
        }
    }
    assert_eq!(events(&db).await, before, "nothing written by a refusal");
    assert_eq!(status_of(&service, &owner, &first), "pending");
    // Owner: decide
    let (code, reply) = tql(
        &service,
        &owner,
        &[
            "approval",
            "approve",
            "--request",
            &first,
            "--key",
            "o-approve-1",
        ],
    );
    assert_eq!(code, 0, "the owner approves: {reply}");
    assert_eq!(status_of(&service, &owner, &first), "committed");
    assert_eq!(
        last_event_of(&db, "journal.post").await,
        ("mgr".to_string(), Some("owner".to_string()))
    );

    // Manager: decide, within its limit (SGD 2,000.00 a journal)
    let (code, reply) = tql(&service, &owner, &words(&money_journal(60000, "o1")));
    assert_eq!(code, 3, "the rule holds the owner's too: {reply}");
    let second = request_of(&reply);
    let (code, reply) = tql(
        &service,
        &mgr,
        &[
            "approval",
            "approve",
            "--request",
            &second,
            "--key",
            "m-approve-2",
        ],
    );
    assert_eq!(code, 0, "the manager approves within its limit: {reply}");
    assert_eq!(
        last_event_of(&db, "journal.post").await,
        ("owner".to_string(), Some("mgr".to_string()))
    );
    let (code, reply) = tql(&service, &owner, &words(&money_journal(300000, "o2")));
    assert_eq!(code, 3, "{reply}");
    let third = request_of(&reply);
    for decision in ["approve", "reject"] {
        let (code, reply) = tql(
            &service,
            &mgr,
            &[
                "approval",
                decision,
                "--request",
                &third,
                "--key",
                &format!("m-{decision}-3"),
            ],
        );
        assert_eq!(
            code, 5,
            "over the manager's limit, it may not {decision}: {reply}"
        );
    }
    assert_eq!(status_of(&service, &owner, &third), "pending");

    // ACC-015: the back-office agent may only propose a change of access; its person may not decide it
    for (role, key) in [("manager", "p1"), ("back-office-agent", "p2")] {
        let (code, reply) = tql(
            &service,
            &owner,
            &[
                "permission",
                "set",
                "--role",
                role,
                "--resource",
                "group:access",
                "--scope",
                "unit",
                "--propose",
                "true",
                "--key",
                key,
            ],
        );
        assert_eq!(code, 0, "{reply}");
    }
    let (code, reply) = tql(
        &service,
        &credential("agent-b"),
        &[
            "role", "add", "--code", "cashier", "--name", "Cashier", "--key", "b1",
        ],
    );
    assert_eq!(code, 3, "proposed: {reply}");
    assert_eq!(reply["error"]["rule"]["id"], "propose-only");
    let proposed = request_of(&reply);
    let (code, reply) = tql(
        &service,
        &mgr,
        &[
            "approval",
            "approve",
            "--request",
            &proposed,
            "--key",
            "m-approve-4",
        ],
    );
    assert_eq!(
        code, 5,
        "its person may only propose, so may not decide: {reply}"
    );
    let (code, reply) = tql(
        &service,
        &owner,
        &[
            "approval",
            "approve",
            "--request",
            &proposed,
            "--key",
            "o-approve-4",
        ],
    );
    assert_eq!(code, 0, "{reply}");
    let roles: i64 = sqlx::query_scalar("select count(*) from control.role where code = 'cashier'")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(roles, 1);
}

/// The quantity of SHOE-38-BLK at LOC-BUGIS, read through `tql`.
fn stock(service: &Service, credential: &str) -> f64 {
    let (code, reply) = tql(
        service,
        credential,
        &["balance", "list", "--account", "LOC-BUGIS"],
    );
    assert_eq!(code, 0, "{reply}");
    reply["result"]["balances"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["sku"] == "SHOE-38-BLK")
        .and_then(|row| row["quantity"].as_str())
        .map(|quantity| quantity.parse().unwrap())
        .unwrap_or(0.0)
}

#[tokio::test]
async fn gat_012_017_018_through_tql_a_held_sale_approved_on_the_state_then_and_one_refused() {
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
    let service = Service::start(&db);
    let owner = db.credential("owner").await;
    for args in [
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
        ][..],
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
            "s2",
        ][..],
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
            "s3",
        ][..],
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
            "s4",
        ][..],
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--key",
            "s5",
            "--line",
            "account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=5",
            "--line",
            "account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-5",
        ][..],
        &[
            "actor", "add", "--code", "mgr", "--kind", "person", "--key", "s6",
        ][..],
        &[
            "role", "grant", "--actor", "mgr", "--role", "manager", "--units", "ROOT", "--key",
            "s7",
        ][..],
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
            "s8",
        ][..],
    ] {
        let (code, reply) = tql(&service, &owner, args);
        assert_eq!(code, 0, "{args:?}: {reply}");
    }
    let (code, reply) = tql(
        &service,
        &owner,
        &["credential", "issue", "--actor", "mgr", "--key", "c1"],
    );
    assert_eq!(code, 0, "{reply}");
    let mgr = reply["result"]["credential"].as_str().unwrap().to_string();
    let sale = |n: &str, key: &str| {
        [
            "journal",
            "post",
            "--kind",
            "quantity",
            "--line",
            &format!("account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-{n}"),
            "--line",
            &format!("account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity={n}"),
            "--key",
            key,
        ]
        .map(String::from)
        .to_vec()
    };

    // GAT-012: two sales of three pairs, each held while five are there; nothing moves
    let (code, reply) = tql(&service, &mgr, &words(&sale("3", "m1")));
    assert_eq!(code, 3, "{reply}");
    assert_eq!(reply["error"]["rule"]["id"], "sale.big");
    let first = request_of(&reply);
    let (code, reply) = tql(&service, &mgr, &words(&sale("3", "m2")));
    assert_eq!(code, 3, "{reply}");
    let second = request_of(&reply);
    assert_eq!(stock(&service, &owner), 5.0, "a held sale moves nothing");

    // GAT-017: the first approved, it commits naming both
    let (code, reply) = tql(
        &service,
        &owner,
        &["approval", "approve", "--request", &first, "--key", "a1"],
    );
    assert_eq!(code, 0, "{reply}");
    assert_eq!(stock(&service, &owner), 2.0);
    assert_eq!(
        last_event_of(&db, "journal.post").await,
        ("mgr".to_string(), Some("owner".to_string()))
    );

    // GAT-018: the second approved on the state as it is now, two pairs, which no longer allows it
    let before = events(&db).await;
    let (code, reply) = tql(
        &service,
        &owner,
        &["approval", "approve", "--request", &second, "--key", "a2"],
    );
    assert_eq!(code, 2, "refused on the stock as it is now: {reply}");
    assert_eq!(
        reply["error"]["rule"]["id"], "account.no-negative",
        "{reply}"
    );
    assert_eq!(stock(&service, &owner), 2.0, "nothing moves");
    assert_eq!(status_of(&service, &owner, &second), "refused");
    assert!(
        events(&db).await <= before + 1,
        "at most the request's closing is written"
    );
}
