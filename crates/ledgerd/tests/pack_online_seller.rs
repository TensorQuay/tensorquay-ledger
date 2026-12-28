//! The online seller's trade pack, `packs/trade/online-seller-1.0.toml`: the worked example of a contributed pack
//! (docs/PACKS.md, "Sending a pack"). Written before the pack, from cases ONL-001 to ONL-008 of
//! `docs/design/test-cases/phase-1-first-shop.md`. The pack is installed as an operator installs it (`ledgerd pack`),
//! and used as a person uses it (`tql`, through the running service).

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

mod support;
use support::Service;

const PACK: &str = "online-seller-1.0.toml";

fn pack_file() -> String {
    format!("{}/../../packs/trade/{PACK}", env!("CARGO_MANIFEST_DIR"))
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

/// `ledgerd pack ...`, signed in as the schema's owner: its exit code and what it said.
fn ledgerd_pack(db: &TestDb, arguments: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .arg("pack")
        .args(arguments)
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), said)
}

/// `tql ...` as the person whose credential the service holds: its exit code and its JSON answer.
fn tql(service: &Service, arguments: &[&str]) -> (i32, Value) {
    tql_as(service, &service.credential, arguments)
}

/// tql as the person whose credential is given.
fn tql_as(service: &Service, credential: &str, arguments: &[&str]) -> (i32, Value) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .arg("--output")
        .arg("json")
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
    )
}

async fn business(db: &TestDb) {
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Tanjong Pagar Prints",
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

async fn owner(db: &TestDb) -> Service {
    let mut service = Service::start(db);
    service.credential = db.credential("owner").await;
    service
}

async fn event_count(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

async fn last_seq(db: &TestDb) -> i64 {
    sqlx::query_scalar("select coalesce(max(seq), 0) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn onl_001_the_pack_previews_installs_and_installs_again_changing_nothing() {
    let db = support::fresh().await;
    business(&db).await;
    let before = event_count(&db).await;
    let first = last_seq(&db).await;

    // the dry run lists its steps and writes nothing
    let (code, said) = ledgerd_pack(&db, &["install", &pack_file(), "--dry-run"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        event_count(&db).await,
        before,
        "a dry run writes nothing: {said}"
    );

    // the install makes each object, by the installer
    let (code, said) = ledgerd_pack(&db, &["install", &pack_file()]);
    assert_eq!(code, 0, "{said}");
    let done: Value =
        serde_json::from_str(said.lines().next().unwrap_or_default()).unwrap_or(Value::Null);
    assert_eq!(done["pack"], "online-seller", "{said}");
    assert_eq!(done["state"], "installed", "{said}");
    assert!(done["made"].as_i64().unwrap_or(0) > 0, "{said}");
    let installer: i64 = sqlx::query_scalar(
        "select count(*) from kernel.event e join foundation.actor a \
           on a.business_id = e.business_id and a.id = e.actor_id where a.code <> 'installer' and e.seq > $1",
    )
    .bind(first)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        installer, 0,
        "every event of the install is the installer's"
    );

    // installing the same file again changes nothing
    let after = event_count(&db).await;
    let (code, said) = ledgerd_pack(&db, &["install", &pack_file()]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("already installed"), "{said}");
    assert_eq!(event_count(&db).await, after, "{said}");
}

#[tokio::test]
async fn onl_002_a_customer_s_sales_channel_is_one_of_the_list() {
    let db = support::fresh().await;
    business(&db).await;
    let (code, said) = ledgerd_pack(&db, &["install", &pack_file()]);
    assert_eq!(code, 0, "{said}");
    let service = owner(&db).await;

    let add = |code: &str, channel: &str, key: &str| {
        tql(
            &service,
            &[
                "party",
                "add",
                "--code",
                code,
                "--kind",
                "organisation",
                "--name",
                code,
                "--roles",
                "customer",
                "--channel",
                channel,
                "--key",
                key,
            ],
        )
    };
    let (code, kept) = add("C-MARKET", "marketplace", "c1");
    assert_eq!(code, 0, "{kept}");
    let (code, refused) = add("C-FAX", "fax", "c2");
    assert_ne!(code, 0, "a value outside the list is refused: {refused}");
    let words = refused.to_string();
    assert!(
        words.contains("marketplace") && words.contains("website"),
        "it names the allowed values: {words}"
    );
}

/// Two money accounts that may go below zero, as sales and cash do in an entry, so the business can post a cash sale.
fn accounts(service: &Service) {
    for (code, name) in [("CASH", "Cash"), ("SALES", "Sales")] {
        let (exit, said) = tql(
            service,
            &[
                "account",
                "add",
                "--code",
                code,
                "--name",
                name,
                "--kind",
                "money",
                "--currency",
                "SGD",
                "--allow-negative",
                "--key",
                code,
            ],
        );
        assert_eq!(exit, 0, "{said}");
    }
}

/// A cash sale of this many cents, under its own key: tql's exit and its answer.
fn cash_sale(service: &Service, cents: i64, key: &str) -> (i32, Value) {
    tql(
        service,
        &[
            "journal",
            "post",
            "--kind",
            "money",
            "--line",
            &format!("account=CASH,amount_minor={cents},currency=SGD"),
            "--line",
            &format!("account=SALES,amount_minor=-{cents},currency=SGD"),
            "--key",
            key,
        ],
    )
}

/// A manager beside the owner: what waits, waits for somebody. An owner alone isn't held (`ledger-gate/tests/alone.rs`).
fn a_manager(service: &Service) {
    for (words, key) in [
        ("actor add --code mei --kind person", "mei"),
        (
            "role grant --actor mei --role manager --units ROOT",
            "mei-manager",
        ),
    ] {
        let mut arguments: Vec<&str> = words.split(' ').collect();
        arguments.extend(["--key", key]);
        let (exit, reply) = tql(service, &arguments);
        assert_eq!(exit, 0, "{words}: {reply}");
    }
}

#[tokio::test]
async fn onl_003_a_journal_over_two_thousand_dollars_waits_for_the_owner() {
    let db = support::fresh().await;
    business(&db).await;
    let (code, said) = ledgerd_pack(&db, &["install", &pack_file()]);
    assert_eq!(code, 0, "{said}");
    let service = owner(&db).await;
    accounts(&service);
    a_manager(&service);

    let (exit, posted) = cash_sale(&service, 200_000, "s1");
    assert_eq!(exit, 0, "S$2,000.00 posts: {posted}");
    let (exit, held) = cash_sale(&service, 200_001, "s2");
    assert_eq!(exit, 3, "S$2,000.01 waits for approval: {held}");
    assert!(
        held.to_string().contains("online-seller.journal.limit"),
        "it names the pack's rule: {held}"
    );
}

/// The business sets a rule of its own through tql, as an owner would.
fn own_rule(service: &Service, code: &str, condition: &str, key: &str) -> (i32, Value) {
    tql(
        service,
        &[
            "rule",
            "set",
            "--code",
            code,
            "--applies-to",
            "group:journal",
            "--effect",
            "approval",
            "--condition",
            condition,
            "--currency",
            "SGD",
            "--key",
            key,
        ],
    )
}

/// ONL-004: the layers apply together, so the business's own rule only adds to the trade's; and it cannot take the
/// trade rule's code to put a looser rule in its place (docs/PACKS.md, "The layers apply together").
#[tokio::test]
async fn onl_004_the_business_s_own_rule_cannot_loosen_the_trade_s() {
    let db = support::fresh().await;
    business(&db).await;
    let (code, said) = ledgerd_pack(&db, &["install", &pack_file()]);
    assert_eq!(code, 0, "{said}");
    let service = owner(&db).await;
    accounts(&service);
    a_manager(&service);

    let (exit, set) = own_rule(&service, "shop.journal.limit", "amount > 10000.00", "r1");
    assert_eq!(exit, 0, "the business's own, looser rule is set: {set}");
    let (exit, held) = cash_sale(&service, 250_000, "s1");
    assert_eq!(exit, 3, "S$2,500.00 still waits: {held}");
    assert!(
        held.to_string().contains("online-seller.journal.limit"),
        "the trade's rule is the one that holds it: {held}"
    );

    let (exit, taken) = own_rule(
        &service,
        "online-seller.journal.limit",
        "amount > 10000.00",
        "r2",
    );
    assert_eq!(
        exit, 5,
        "the trade rule's code is not the business's: {taken}"
    );
    assert!(
        taken.to_string().contains("trade layer"),
        "the answer names the layer the code belongs to: {taken}"
    );
    let (exit, held) = cash_sale(&service, 250_000, "s2");
    assert_eq!(exit, 3, "S$2,500.00 still waits after the attempt: {held}");
}

/// A cash sale to a customer: both lines name the party, so a report can group the takings by the customer's fields.
fn cash_sale_to(service: &Service, party: &str, cents: i64, key: &str) -> (i32, Value) {
    tql(
        service,
        &[
            "journal",
            "post",
            "--kind",
            "money",
            "--line",
            &format!("account=CASH,amount_minor={cents},currency=SGD,party={party}"),
            "--line",
            &format!("account=SALES,amount_minor=-{cents},currency=SGD,party={party}"),
            "--key",
            key,
        ],
    )
}

/// ONL-005: the pack's saved report gives one row per channel, each that channel's cash takings, equal to a key worked
/// out here from the sales themselves (not read from the ledger).
#[tokio::test]
async fn onl_005_takings_by_channel() {
    let db = support::fresh().await;
    business(&db).await;
    let (code, said) = ledgerd_pack(&db, &["install", &pack_file()]);
    assert_eq!(code, 0, "{said}");
    let service = owner(&db).await;
    accounts(&service);

    let customers = [
        ("C-WEB", "website"),
        ("C-MARKET", "marketplace"),
        ("C-SOCIAL", "social"),
        ("C-STALL", "stall"),
    ];
    for (number, (party, channel)) in customers.iter().enumerate() {
        let (exit, added) = tql(
            &service,
            &[
                "party",
                "add",
                "--code",
                party,
                "--kind",
                "organisation",
                "--name",
                party,
                "--roles",
                "customer",
                "--channel",
                channel,
                "--key",
                &format!("c{number}"),
            ],
        );
        assert_eq!(exit, 0, "{added}");
    }
    // C-STALL buys nothing: a channel with no takings has no row
    let sales = [
        ("C-WEB", 12_000),
        ("C-WEB", 3_000),
        ("C-MARKET", 25_000),
        ("C-SOCIAL", 4_550),
    ];
    let mut key: BTreeMap<String, i64> = BTreeMap::new();
    for (number, (party, cents)) in sales.iter().enumerate() {
        let (exit, posted) = cash_sale_to(&service, party, *cents, &format!("s{number}"));
        assert_eq!(exit, 0, "{posted}");
        let channel = customers.iter().find(|(p, _)| p == party).unwrap().1;
        *key.entry(channel.to_string()).or_default() += cents;
    }

    let (exit, asked) = tql(&service, &["report", "run", "--code", "takings-by-channel"]);
    assert_eq!(exit, 0, "the pack's report runs: {asked}");
    let rows = asked["result"]["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("rows: {asked}"))
        .clone();
    let got: BTreeMap<String, i64> = rows
        .iter()
        .map(|row| {
            (
                row["party.channel"]
                    .as_str()
                    .unwrap_or("(none)")
                    .to_string(),
                row["amount_in"].as_i64().unwrap_or(-1),
            )
        })
        .collect();
    assert_eq!(rows.len(), got.len(), "one row per channel: {asked}");
    assert_eq!(got, key, "each channel's takings equal the key: {asked}");
}

/// ONL-006: a person given only the pack's part-time helper role reads the customers, and is refused a journal.
#[tokio::test]
async fn onl_006_a_part_time_helper_reads_customers_and_posts_nothing() {
    let db = support::fresh().await;
    business(&db).await;
    let (code, said) = ledgerd_pack(&db, &["install", &pack_file()]);
    assert_eq!(code, 0, "{said}");
    let service = owner(&db).await;
    accounts(&service);
    let setup: &[&[&str]] = &[
        &[
            "party",
            "add",
            "--code",
            "C-WEB",
            "--kind",
            "organisation",
            "--name",
            "C-WEB",
            "--roles",
            "customer",
            "--channel",
            "website",
            "--key",
            "h1",
        ],
        &[
            "actor", "add", "--code", "helper", "--kind", "person", "--key", "h2",
        ],
        &[
            "role",
            "grant",
            "--actor",
            "helper",
            "--role",
            "part-time-helper",
            "--units",
            "ROOT",
            "--key",
            "h3",
        ],
    ];
    for arguments in setup {
        let (exit, said) = tql(&service, arguments);
        assert_eq!(exit, 0, "{arguments:?}: {said}");
    }
    let (exit, issued) = tql(
        &service,
        &["credential", "issue", "--actor", "helper", "--key", "h4"],
    );
    assert_eq!(exit, 0, "{issued}");
    let helper = issued["result"]["credential"]
        .as_str()
        .unwrap_or_else(|| panic!("a credential: {issued}"))
        .to_string();

    let (exit, read) = tql_as(&service, &helper, &["record", "list", "--type", "party"]);
    assert_eq!(exit, 0, "the helper reads the customers: {read}");
    assert!(read.to_string().contains("C-WEB"), "{read}");

    let (exit, refused) = tql_as(
        &service,
        &helper,
        &[
            "journal",
            "post",
            "--kind",
            "money",
            "--line",
            "account=CASH,amount_minor=1000,currency=SGD",
            "--line",
            "account=SALES,amount_minor=-1000,currency=SGD",
            "--key",
            "h5",
        ],
    );
    assert_eq!(exit, 5, "the helper posts no journal: {refused}");
    assert_eq!(refused["error"]["code"], "forbidden", "{refused}");
}

/// ONL-007: removal, with no channel set and the role given to no one, retires the rule, the field, the permission
/// and the report; the role is kept, no longer the pack's, and gives nothing now.
#[tokio::test]
async fn onl_007_removal_retires_what_the_pack_made_and_keeps_the_role() {
    let db = support::fresh().await;
    business(&db).await;
    let (code, said) = ledgerd_pack(&db, &["install", &pack_file()]);
    assert_eq!(code, 0, "{said}");
    let service = owner(&db).await;
    accounts(&service);
    a_manager(&service);
    assert_eq!(
        cash_sale(&service, 250_000, "r1").0,
        3,
        "the pack's rule holds S$2,500.00"
    );

    let (exit, said) = ledgerd_pack(&db, &["remove", "online-seller"]);
    assert_eq!(exit, 0, "{said}");
    let done: Value = serde_json::from_str(said.lines().next().unwrap_or_default())
        .unwrap_or_else(|_| panic!("{said}"));
    assert_eq!(
        done,
        json!({"pack": "online-seller", "version": "1.0", "state": "removed", "retired": 4, "kept": 1}),
        "the rule, the field, the permission and the report retire; the role is kept"
    );

    assert_eq!(
        cash_sale(&service, 250_000, "r2").0,
        0,
        "no rule of the pack holds it now"
    );
    let (exit, said) = tql(
        &service,
        &[
            "party",
            "add",
            "--code",
            "C-WEB",
            "--kind",
            "organisation",
            "--name",
            "C-WEB",
            "--roles",
            "customer",
            "--channel",
            "website",
            "--key",
            "r3",
        ],
    );
    assert_ne!(exit, 0, "the field is retired: {said}");
    let (exit, said) = tql(&service, &["report", "run", "--code", "takings-by-channel"]);
    assert_ne!(exit, 0, "the report is retired: {said}");

    // the role is kept: the business may still give it; its permission went with the pack
    for (arguments, what) in [
        (
            vec![
                "actor", "add", "--code", "helper", "--kind", "person", "--key", "r4",
            ],
            "a helper",
        ),
        (
            vec![
                "role",
                "grant",
                "--actor",
                "helper",
                "--role",
                "part-time-helper",
                "--units",
                "ROOT",
                "--key",
                "r5",
            ],
            "the role is kept",
        ),
    ] {
        let (exit, said) = tql(&service, &arguments);
        assert_eq!(exit, 0, "{what}: {said}");
    }
    let (exit, issued) = tql(
        &service,
        &["credential", "issue", "--actor", "helper", "--key", "r6"],
    );
    assert_eq!(exit, 0, "{issued}");
    let helper = issued["result"]["credential"]
        .as_str()
        .unwrap_or_else(|| panic!("a credential: {issued}"))
        .to_string();
    let (exit, said) = tql_as(&service, &helper, &["record", "list", "--type", "party"]);
    assert_eq!(exit, 5, "the role gives nothing now: {said}");
    assert_eq!(said["error"]["code"], "forbidden", "{said}");
}

/// ONL-008: removal is refused while a customer holds a channel and the role is given, naming both; nothing
/// changes.
#[tokio::test]
async fn onl_008_removal_is_refused_while_the_pack_s_field_and_role_are_used() {
    let db = support::fresh().await;
    business(&db).await;
    let (code, said) = ledgerd_pack(&db, &["install", &pack_file()]);
    assert_eq!(code, 0, "{said}");
    let service = owner(&db).await;
    accounts(&service);
    a_manager(&service);
    let setup: &[&[&str]] = &[
        &[
            "party",
            "add",
            "--code",
            "C-WEB",
            "--kind",
            "organisation",
            "--name",
            "C-WEB",
            "--roles",
            "customer",
            "--channel",
            "website",
            "--key",
            "u1",
        ],
        &[
            "actor", "add", "--code", "helper", "--kind", "person", "--key", "u2",
        ],
        &[
            "role",
            "grant",
            "--actor",
            "helper",
            "--role",
            "part-time-helper",
            "--units",
            "ROOT",
            "--key",
            "u3",
        ],
    ];
    for arguments in setup {
        let (exit, said) = tql(&service, arguments);
        assert_eq!(exit, 0, "{arguments:?}: {said}");
    }
    let before = event_count(&db).await;

    let (exit, said) = ledgerd_pack(&db, &["remove", "online-seller"]);
    assert_eq!(exit, 4, "refused: {said}");
    assert!(
        said.contains("party.channel") && said.contains("it holds values in 1 party"),
        "names the field and its values: {said}"
    );
    assert!(
        said.contains("part-time-helper") && said.contains("it is granted 1 time"),
        "names the role and its grant: {said}"
    );

    assert_eq!(event_count(&db).await, before, "nothing is written");
    assert_eq!(
        cash_sale(&service, 250_000, "u4").0,
        3,
        "the pack's rule still holds S$2,500.00"
    );
    let (exit, listed) = tql(&service, &["pack", "list"]);
    assert_eq!(exit, 0, "{listed}");
    assert!(
        listed.to_string().contains("installed"),
        "still installed: {listed}"
    );
}
