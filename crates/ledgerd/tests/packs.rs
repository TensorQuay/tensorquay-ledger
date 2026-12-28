//! A pack installed by the installer (milestone M7, task 2; decision 0012). Written before the code, from
//! `docs/design/m7-shared-services.md`, "Task 2 in detail"; cases PCK-003 to PCK-008, PCK-013 and PCK-014 of
//! `docs/design/test-cases/phase-1-first-shop.md`. Everything goes through `ledgerd pack`, signed in as the schema's
//! owner, and through `tql` and the running service.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::Manifest;
use serde_json::{Value, json};
use sqlx::Row;
use std::path::PathBuf;
use std::process::Command;

mod support;
use support::Service;

fn pack(name: &str) -> String {
    format!(
        "{}/../../packs/reference/{name}",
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

/// `ledgerd pack ...` as the operator runs it, signed in as the schema's owner: its exit code and what it said.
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

fn installed_ok(db: &TestDb, file: &str) -> Value {
    let (code, said) = ledgerd_pack(db, &["install", &pack(file)]);
    assert_eq!(code, 0, "{file}: {said}");
    serde_json::from_str(said.lines().next().unwrap_or_default())
        .unwrap_or_else(|_| panic!("{said}"))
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

async fn count(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&db.owner).await.unwrap()
}

/// The events in order: (command, the actor's code).
async fn events(db: &TestDb) -> Vec<(String, String)> {
    sqlx::query(
        "select e.command, a.code from kernel.event e \
           join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id order by e.seq",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|row| (row.get(0), row.get(1)))
    .collect()
}

#[tokio::test]
async fn pck_003_the_dry_run_writes_nothing() {
    let db = support::fresh().await;
    business(&db).await;
    let before = events(&db).await.len();
    let (code, said) = ledgerd_pack(&db, &["install", &pack("ref-domain-1.0.toml"), "--dry-run"]);
    assert_eq!(code, 0, "{said}");
    let plan: Value =
        serde_json::from_str(said.lines().next().unwrap()).unwrap_or_else(|_| panic!("{said}"));
    assert_eq!(plan["pack"], "ref-domain");
    assert_eq!(plan["dry_run"], true);
    let steps = plan["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 11, "{plan}");
    assert_eq!(
        steps[4],
        json!({"object": "field party.grade", "command": "field.add", "key": "pack:ref-domain@1.0:field:party.grade"})
    );
    assert_eq!(events(&db).await.len(), before, "a dry run writes no event");
    assert_eq!(count(&db, "select count(*) from control.pack").await, 0);
    assert_eq!(
        count(&db, "select count(*) from control.pack_object").await,
        0
    );
    db.drop().await;
}

#[tokio::test]
async fn pck_004_and_005_a_pack_installs_as_ordinary_commands_and_again_changes_nothing() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let fields = |reply: &Value| -> Vec<String> {
        reply["result"]["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|i| i["name"].as_str().map(str::to_string))
            .collect()
    };
    assert!(
        !fields(&tql(&service, &["describe", "party", "add"]).1).contains(&"grade".to_string())
    );
    let before = events(&db).await.len();

    let done = installed_ok(&db, "ref-domain-1.0.toml");
    assert_eq!(
        done,
        json!({"pack": "ref-domain", "version": "1.0", "state": "installed", "made": 11, "already": 0})
    );

    // ordinary commands, in order, each by the installer
    let written = events(&db).await.split_off(before);
    let commands: Vec<&str> = written
        .iter()
        .map(|(command, _)| command.as_str())
        .collect();
    assert_eq!(
        commands,
        vec![
            "pack.begin",
            "role.add",
            "permission.set",
            "account.add",
            "account.add",
            "field.add",
            "field.add",
            "ratetable.define",
            "raterow.set",
            "raterow.set",
            "calculation.define",
            "rule.install",
            "pack.finish"
        ]
    );
    assert!(
        written.iter().all(|(_, actor)| actor == "installer"),
        "{written:?}"
    );
    // each event says which pack it came from
    assert_eq!(
        count(&db, "select count(*) from kernel.event where source ->> 'kind' = 'pack' and source ->> 'ref' like 'ref-domain@1.0%'").await,
        13
    );
    // the pack's row and its objects
    let row = sqlx::query("select kind, version, state, encode(manifest_digest, 'hex'), hash_alg from control.pack where code = 'ref-domain'")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let text = std::fs::read_to_string(pack("ref-domain-1.0.toml")).unwrap();
    assert_eq!(
        (
            row.get::<String, _>(0),
            row.get::<String, _>(1),
            row.get::<String, _>(2),
            row.get::<String, _>(3),
            row.get::<String, _>(4)
        ),
        (
            "domain".into(),
            "1.0".into(),
            "installed".into(),
            Manifest::parse(&text).unwrap().digest,
            "sha512".into()
        )
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from control.pack_object where pack_code = 'ref-domain'"
        )
        .await,
        11
    );
    // the running service knows the pack's fields at once, with no restart
    let now = fields(&tql(&service, &["describe", "party", "add"]).1);
    assert!(
        now.contains(&"grade".to_string()) && now.contains(&"joined".to_string()),
        "{now:?}"
    );
    // its rule is a module rule, live
    let rules = tql(&service, &["rule", "list"]).1["result"].to_string();
    assert!(
        rules.contains("ref.journal.lines") && rules.contains("module"),
        "{rules}"
    );
    // the packs are listed, and the status names them
    let listed = tql(&service, &["pack", "list"]).1;
    assert_eq!(
        listed["result"]["packs"][0]["code"], "ref-domain",
        "{listed}"
    );
    assert_eq!(listed["result"]["packs"][0]["state"], "installed");
    assert_eq!(
        listed["result"]["packs"][0]["objects"]
            .as_array()
            .unwrap()
            .len(),
        11
    );
    let status = tql(&service, &["status", "get"]).1;
    assert_eq!(
        status["result"]["packs"],
        json!([{"code": "ref-domain", "version": "1.0", "state": "installed"}]),
        "{status}"
    );
    assert_eq!(tql(&service, &["audit", "verify"]).1["result"]["ok"], true);

    // PCK-005: the same install again
    let after = events(&db).await.len();
    let (code, said) = ledgerd_pack(&db, &["install", &pack("ref-domain-1.0.toml")]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("already installed"), "{said}");
    assert_eq!(events(&db).await.len(), after, "no new event");
    db.drop().await;
}

#[tokio::test]
async fn pck_006_a_missing_requirement_is_refused() {
    let db = support::fresh().await;
    business(&db).await;
    let before = events(&db).await.len();
    let (code, said) = ledgerd_pack(&db, &["install", &pack("ref-country-1.0.toml")]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("ref-domain") && said.contains("1.x") && said.contains("not installed"),
        "{said}"
    );
    assert_eq!(events(&db).await.len(), before);
    assert_eq!(count(&db, "select count(*) from control.pack").await, 0);
    db.drop().await;
}

#[tokio::test]
async fn pck_007_a_trade_pack_cannot_loosen_a_country_rule() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    a_manager(&service);
    installed_ok(&db, "ref-domain-1.0.toml");
    installed_ok(&db, "ref-country-1.0.toml");
    let before = events(&db).await.len();
    // it takes the country rule's code, to put a higher limit in its place: refused at the preview
    let (code, said) = ledgerd_pack(&db, &["install", &pack("ref-trade-loose-1.0.toml")]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("ref.country.journal.limit") && said.contains("country"),
        "{said}"
    );
    assert_eq!(events(&db).await.len(), before, "nothing written");
    assert_eq!(
        count(
            &db,
            "select count(*) from control.pack where code = 'ref-trade-loose'"
        )
        .await,
        0
    );
    // a trade pack that adds its own rule installs, and the limit is tighter
    installed_ok(&db, "ref-trade-1.0.toml");
    for (code, key) in [("CASH", "a1"), ("SALES", "a2")] {
        let (exit, reply) = tql(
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
                "SGD",
                "--allow-negative",
                "true",
                "--key",
                key,
            ],
        );
        assert_eq!(exit, 0, "{reply}");
    }
    let journal = |minor: &str, key: &str| {
        tql(
            &service,
            &[
                "journal",
                "post",
                "--kind",
                "money",
                "--line",
                &format!("account=CASH,currency=SGD,amount_minor={minor}"),
                "--line",
                &format!("account=SALES,currency=SGD,amount_minor=-{minor}"),
                "--key",
                key,
            ],
        )
    };
    assert_eq!(
        journal("200000", "j1").0,
        0,
        "2,000.00 is under every limit"
    );
    let (exit, held) = journal("400000", "j2");
    assert_eq!(exit, 3, "4,000.00 is held by the trade rule: {held}");
    assert_eq!(
        held["error"]["rule"]["id"], "ref.trade.journal.limit",
        "{held}"
    );
    assert_eq!(journal("600000", "j3").0, 3, "6,000.00 is held");
    db.drop().await;
}

#[tokio::test]
async fn pck_008_the_service_cannot_install_a_pack() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    a_manager(&service);
    let digest = "0".repeat(128);
    for arguments in [
        vec![
            "pack",
            "begin",
            "--code",
            "sneaky",
            "--kind",
            "domain",
            "--version",
            "1.0",
            "--digest",
            &digest,
            "--key",
            "k1",
        ],
        vec!["pack", "finish", "--code", "sneaky", "--key", "k2"],
        vec![
            "rule",
            "install",
            "--code",
            "sneaky.rule",
            "--applies-to",
            "group:journal",
            "--effect",
            "warn",
            "--condition",
            "lines.count() > 1",
            "--layer",
            "module",
            "--key",
            "k3",
        ],
    ] {
        let (exit, reply) = tql(&service, &arguments);
        assert_eq!(exit, 5, "{arguments:?}: {reply}");
        assert_eq!(reply["error"]["rule"]["id"], "installer.only", "{reply}");
    }
    // and the database refuses their functions to the service's role
    for sql in [
        "select control.begin_pack('{}'::jsonb)",
        "select control.finish_pack('{}'::jsonb)",
        "select control.install_pack_rule('{}'::jsonb)",
        "select control.pack_made('{}'::jsonb)",
    ] {
        let denied = sqlx::query(sql)
            .execute(&db.app)
            .await
            .unwrap_err()
            .to_string();
        assert!(denied.contains("permission denied"), "{sql}: {denied}");
    }
    assert_eq!(count(&db, "select count(*) from control.pack").await, 0);
    db.drop().await;
}

#[tokio::test]
async fn pck_013_a_pack_s_version_cannot_step_back_and_a_higher_one_is_an_upgrade() {
    let db = support::fresh().await;
    business(&db).await;
    installed_ok(&db, "ref-domain-1.1.toml");
    let before = events(&db).await.len();
    let (code, said) = ledgerd_pack(&db, &["install", &pack("ref-domain-1.0.toml")]);
    assert_eq!(code, 4, "{said}");
    assert!(said.contains("1.1 is installed"), "{said}");
    assert_eq!(events(&db).await.len(), before);
    db.drop().await;

    let db = support::fresh().await;
    business(&db).await;
    installed_ok(&db, "ref-domain-1.0.toml");
    let (code, said) = ledgerd_pack(&db, &["install", &pack("ref-domain-1.1.toml")]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("1.0 is installed") && said.contains("pack upgrade"),
        "{said}"
    );
    db.drop().await;
}

#[tokio::test]
async fn pck_014_the_file_installed_is_the_file_as_it_is() {
    let db = support::fresh().await;
    business(&db).await;
    let dir = std::env::temp_dir().join(format!("ledger-pack-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("pack.toml");
    let good = std::fs::read_to_string(pack("ref-domain-1.0.toml")).unwrap();
    std::fs::write(&file, &good).unwrap();
    let path = file.to_str().unwrap();
    assert_eq!(ledgerd_pack(&db, &["install", path, "--dry-run"]).0, 0);
    // changed after its dry run: the plan is made again from the file as it is
    std::fs::write(
        &file,
        good.replacen("kind = \"quantity\"", "kind = \"liquid\"", 1),
    )
    .unwrap();
    let (code, said) = ledgerd_pack(&db, &["install", path]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("accounts [LEAVE-ANNUAL]") && said.contains("liquid"),
        "{said}"
    );
    assert_eq!(count(&db, "select count(*) from control.pack").await, 0);
    std::fs::remove_dir_all(&dir).ok();
    db.drop().await;
}

/// A manifest of the test's own, in a file.
fn manifest(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ledger-pack-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{name}.toml"));
    std::fs::write(&file, text).unwrap();
    file
}

#[tokio::test]
async fn pck_016_two_installs_of_one_file_at_once_make_each_object_once() {
    let db = support::fresh().await;
    business(&db).await;
    let file = pack("ref-domain-1.0.toml");
    let start = || {
        Command::new(env!("CARGO_BIN_EXE_ledgerd"))
            .args(["pack", "install", &file])
            .env_clear()
            .envs(db.env(Role::Owner))
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let (first, second) = (start(), start());
    let mut made = 0;
    for child in [first, second] {
        let out = child.wait_with_output().unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(0), "{said}");
        // the one that came second may find it all done
        if let Ok(done) = serde_json::from_str::<Value>(said.lines().next().unwrap_or_default()) {
            assert_eq!(done["state"], "installed", "{said}");
            assert_eq!(
                done["made"].as_i64().unwrap() + done["already"].as_i64().unwrap(),
                11,
                "{said}"
            );
            made += done["made"].as_i64().unwrap();
        } else {
            assert!(said.contains("already installed"), "{said}");
        }
    }
    assert_eq!(made, 11, "each object made once, by one or the other");
    assert_eq!(
        count(
            &db,
            "select count(*) from control.pack_object where pack_code = 'ref-domain'"
        )
        .await,
        11
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where source ->> 'kind' = 'pack'"
        )
        .await,
        13
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from control.pack where state = 'installed'"
        )
        .await,
        1
    );
    db.drop().await;
}

#[tokio::test]
async fn pck_017_an_install_refused_part_way_stops_and_says_where() {
    let db = support::fresh().await;
    business(&db).await;
    // the row does not fit its own table: it needs the table, so it cannot be previewed
    let file = manifest(
        "broken",
        "[pack]\ncode = \"ref-broken\"\nkind = \"domain\"\nversion = \"1.0\"\npublisher = \"TensorQuay\"\n\n\
         [[accounts]]\ncode = \"BROKEN-ACC\"\nname = \"An account\"\nkind = \"quantity\"\n\n\
         [[rate_tables]]\ncode = \"broken_days\"\nname = \"Days\"\nkeys = { grade = \"text\" }\nvalues = { days = \"number\" }\n\n\
         [[rate_rows]]\ntable = \"broken_days\"\nkeys = { level = \"G2\" }\nvalues = { days = \"14\" }\nvalid_from = \"2026-01-01\"\n",
    );
    let path = file.to_str().unwrap();
    let (code, said) = ledgerd_pack(&db, &["install", path]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("rate_row [broken_days/level=G2/2026-01-01]"),
        "{said}"
    );
    assert!(said.contains("left installing"), "{said}");
    let state: String =
        sqlx::query_scalar("select state from control.pack where code = 'ref-broken'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(state, "installing");
    assert_eq!(
        count(
            &db,
            "select count(*) from control.pack_object where pack_code = 'ref-broken'"
        )
        .await,
        2
    );
    // the same install again stops at the same step, and makes nothing more
    let after = events(&db).await.len();
    let (code, said) = ledgerd_pack(&db, &["install", path]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("rate_row [broken_days/level=G2/2026-01-01]"),
        "{said}"
    );
    assert_eq!(events(&db).await.len(), after, "nothing more is written");
    // taken back: what it made is released, and the pack is Removed (task 4)
    let (code, said) = ledgerd_pack(&db, &["remove", "ref-broken"]);
    assert_eq!(code, 0, "{said}");
    let done: Value =
        serde_json::from_str(said.lines().next().unwrap()).unwrap_or_else(|_| panic!("{said}"));
    assert_eq!(
        done,
        json!({"pack": "ref-broken", "version": "1.0", "state": "removed", "retired": 0, "kept": 2})
    );
    std::fs::remove_dir_all(file.parent().unwrap()).ok();
    db.drop().await;
}

#[tokio::test]
async fn pck_018_the_business_s_own_rules_do_not_judge_the_installer() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    a_manager(&service);
    // the business holds every new account for approval
    let (exit, reply) = tql(
        &service,
        &[
            "rule",
            "set",
            "--code",
            "biz.accounts",
            "--applies-to",
            "command:account.add",
            "--effect",
            "approval",
            "--condition",
            "1 == 1",
            "--key",
            "r1",
        ],
    );
    assert_eq!(exit, 0, "{reply}");
    let (exit, held) = tql(
        &service,
        &[
            "account", "add", "--code", "MINE", "--name", "Mine", "--kind", "quantity", "--key",
            "a1",
        ],
    );
    assert_eq!(exit, 3, "the owner's own account is held: {held}");
    // the pack installs all the same: its accounts are made
    installed_ok(&db, "ref-domain-1.0.toml");
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.account where code in ('LEAVE-ANNUAL', 'BND-ENTITLEMENT')"
        )
        .await,
        2
    );
    // a rule of a pack's layer does judge it: a country rule that refuses new accounts
    let id: String = sqlx::query_scalar("select id::text from foundation.business limit 1")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let mut tx = db.owner.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(&id)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("select control.install_rule($1)")
        .bind(json!({"code": "country.no-accounts", "layer": "country", "applies_to": "command:account.add",
                     "effect": "refuse", "condition": "1 == 1"}))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let file = manifest(
        "extra",
        "[pack]\ncode = \"ref-extra\"\nkind = \"trade\"\nversion = \"1.0\"\npublisher = \"TensorQuay\"\n\n\
         [[accounts]]\ncode = \"EXTRA-ACC\"\nname = \"Extra\"\nkind = \"quantity\"\n",
    );
    let before = events(&db).await.len();
    let (code, said) = ledgerd_pack(&db, &["install", file.to_str().unwrap()]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("account [EXTRA-ACC]") && said.contains("country.no-accounts"),
        "{said}"
    );
    assert_eq!(
        events(&db).await.len(),
        before,
        "refused at the preview: nothing written"
    );
    std::fs::remove_dir_all(file.parent().unwrap()).ok();
    db.drop().await;
}

fn removed_ok(db: &TestDb, code: &str) -> Value {
    let (exit, said) = ledgerd_pack(db, &["remove", code]);
    assert_eq!(exit, 0, "{code}: {said}");
    serde_json::from_str(said.lines().next().unwrap_or_default())
        .unwrap_or_else(|_| panic!("{said}"))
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
        tql_ok(service, &arguments);
    }
}

fn tql_ok(service: &Service, arguments: &[&str]) -> Value {
    let (exit, reply) = tql(service, arguments);
    assert_eq!(exit, 0, "{arguments:?}: {reply}");
    reply
}

#[tokio::test]
async fn pck_011_removal_is_refused_while_used_or_required() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    installed_ok(&db, "ref-domain-1.0.toml");
    installed_ok(&db, "ref-country-1.0.toml");
    // the pack's field holds a value, and its account has entry lines
    tql_ok(
        &service,
        &[
            "party", "add", "--code", "P-MEI", "--kind", "person", "--name", "Mei Lin", "--roles",
            "customer", "--grade", "G2", "--key", "p1",
        ],
    );
    tql_ok(
        &service,
        &[
            "item",
            "add",
            "--code",
            "LEAVE",
            "--name",
            "Leave",
            "--kind",
            "day",
            "--variant",
            "sku=LEAVE-DAY",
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
            "--line",
            "account=LEAVE-ANNUAL,sku=LEAVE-DAY,quantity=5",
            "--line",
            "account=BND-ENTITLEMENT,sku=LEAVE-DAY,quantity=-5",
            "--key",
            "j1",
        ],
    );
    let before = events(&db).await.len();
    let (code, said) = ledgerd_pack(&db, &["remove", "ref-domain"]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("ref-country") && said.contains("requires"),
        "DEP-004: {said}"
    );
    assert!(
        said.contains("account [LEAVE-ANNUAL]") && said.contains("1 entry line"),
        "{said}"
    );
    assert!(
        said.contains("field [party.grade]") && said.contains("1 party"),
        "{said}"
    );
    assert_eq!(events(&db).await.len(), before, "nothing written");
    assert_eq!(
        count(
            &db,
            "select count(*) from control.pack where code = 'ref-domain' and state = 'installed'"
        )
        .await,
        1
    );
    db.drop().await;
}

#[tokio::test]
async fn pck_012_and_021_removal_retires_history_stays_and_a_removed_pack_is_not_installed_again() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    a_manager(&service);
    for file in [
        "ref-domain-1.0.toml",
        "ref-country-1.0.toml",
        "ref-trade-1.0.toml",
    ] {
        installed_ok(&db, file);
    }
    for (code, key) in [("CASH", "a1"), ("SALES", "a2")] {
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
                "SGD",
                "--allow-negative",
                "true",
                "--key",
                key,
            ],
        );
    }
    let journal = |key: &str| {
        tql(
            &service,
            &[
                "journal",
                "post",
                "--kind",
                "money",
                "--line",
                "account=CASH,currency=SGD,amount_minor=400000",
                "--line",
                "account=SALES,currency=SGD,amount_minor=-400000",
                "--key",
                key,
            ],
        )
    };
    assert_eq!(journal("j1").0, 3, "4,000.00 is held by the trade rule");
    let before = events(&db).await.len();

    let done = removed_ok(&db, "ref-trade");
    assert_eq!(
        done,
        json!({"pack": "ref-trade", "version": "1.0", "state": "removed", "retired": 1, "kept": 0})
    );
    let written = events(&db).await.split_off(before);
    assert_eq!(
        written,
        vec![
            ("pack.retire".to_string(), "installer".to_string()),
            ("rule.uninstall".to_string(), "installer".to_string()),
            ("pack.finish".to_string(), "installer".to_string()),
        ]
    );
    // its rule no longer applies; the pack is Removed and the rule no longer its own
    assert_eq!(journal("j2").0, 0, "4,000.00 is recorded again");
    assert_eq!(
        count(
            &db,
            "select count(*) from control.pack where code = 'ref-trade' and state = 'removed'"
        )
        .await,
        1
    );
    assert_eq!(count(&db, "select count(*) from control.pack_object where pack_code = 'ref-trade' and retired_event_id is null").await, 0);
    let listed = tql(&service, &["pack", "list"]).1;
    let trade = listed["result"]["packs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["code"] == "ref-trade")
        .unwrap()
        .clone();
    assert_eq!(
        (
            trade["state"].as_str(),
            trade["objects"].as_array().map(Vec::len)
        ),
        (Some("removed"), Some(0)),
        "{trade}"
    );
    // history stays: every earlier event still verifies
    assert_eq!(tql(&service, &["audit", "verify"]).1["result"]["ok"], true);
    // again: nothing to do
    let after = events(&db).await.len();
    let (code, said) = ledgerd_pack(&db, &["remove", "ref-trade"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("already removed"), "{said}");
    // PCK-021: a removed pack is not installed again
    let (code, said) = ledgerd_pack(&db, &["install", &pack("ref-trade-1.0.toml")]);
    assert_eq!(code, 4, "{said}");
    assert!(said.contains("removed"), "{said}");
    assert_eq!(events(&db).await.len(), after, "nothing written by either");
    // a pack that is not there
    let (code, said) = ledgerd_pack(&db, &["remove", "no-such-pack"]);
    assert_eq!(code, 4, "{said}");
    assert!(said.contains("no-such-pack"), "{said}");
    db.drop().await;
}

#[tokio::test]
async fn pck_020_what_has_no_retiring_command_is_kept_and_said_so() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    installed_ok(&db, "ref-domain-1.0.toml");
    let before = events(&db).await.len();
    let done = removed_ok(&db, "ref-domain");
    assert_eq!(
        done,
        json!({"pack": "ref-domain", "version": "1.0", "state": "removed", "retired": 5, "kept": 6})
    );
    // in the reverse of the order they were made
    let written: Vec<String> = events(&db)
        .await
        .split_off(before)
        .into_iter()
        .map(|(command, _)| command)
        .collect();
    assert_eq!(
        written,
        vec![
            "pack.retire",
            "rule.uninstall",
            "calculation.retire",
            "pack.release",
            "pack.release",
            "pack.release",
            "field.retire",
            "field.retire",
            "pack.release",
            "pack.release",
            "permission.set",
            "pack.release",
            "pack.finish"
        ]
    );
    // retired: the rule, the calculation, the fields, the permission
    let fields: Vec<String> = tql(&service, &["describe", "party", "add"]).1["result"]["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["name"].as_str().map(str::to_string))
        .collect();
    assert!(!fields.contains(&"grade".to_string()), "{fields:?}");
    assert!(
        !tql(&service, &["rule", "list"]).1["result"]
            .to_string()
            .contains("ref.journal.lines")
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from control.permission where role_code = 'people-clerk'"
        )
        .await,
        0
    );
    // kept as they are: the accounts, the role, the rate table and its rows
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.account where code in ('LEAVE-ANNUAL', 'BND-ENTITLEMENT')"
        )
        .await,
        2
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from control.role where code = 'people-clerk'"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from control.rate_row where table_code = 'leave_days'"
        )
        .await,
        2
    );
    assert_eq!(count(&db, "select count(*) from control.pack_object where pack_code = 'ref-domain' and retired_event_id is null").await, 0);
    assert_eq!(tql(&service, &["audit", "verify"]).1["result"]["ok"], true);
    db.drop().await;
}

fn upgraded_ok(db: &TestDb, file: &str) -> Value {
    let (exit, said) = ledgerd_pack(db, &["upgrade", file]);
    assert_eq!(exit, 0, "{file}: {said}");
    serde_json::from_str(said.lines().next().unwrap_or_default())
        .unwrap_or_else(|_| panic!("{said}"))
}

#[tokio::test]
async fn pck_009_an_upgrade_adds_and_never_rewrites() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    installed_ok(&db, "ref-domain-1.0.toml");
    tql_ok(
        &service,
        &[
            "party", "add", "--code", "P-MEI", "--kind", "person", "--name", "Mei Lin", "--roles",
            "customer", "--grade", "G2", "--key", "p1",
        ],
    );
    let before = events(&db).await;

    let done = upgraded_ok(&db, &pack("ref-domain-1.1.toml"));
    assert_eq!(
        done,
        json!({"pack": "ref-domain", "from": "1.0", "version": "1.1", "state": "installed",
                            "made": 3, "retired": 0})
    );
    // only what is new is sent, under the new version's keys, by the installer
    let all = events(&db).await;
    let written = all[before.len()..].to_vec();
    let commands: Vec<&str> = written
        .iter()
        .map(|(command, _)| command.as_str())
        .collect();
    assert_eq!(
        commands,
        vec![
            "pack.begin",
            "field.add",
            "raterow.set",
            "rule.install",
            "pack.finish"
        ]
    );
    assert!(written.iter().all(|(_, actor)| actor == "installer"));
    assert_eq!(
        all[..before.len()],
        before[..],
        "every earlier event is as it was"
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where source ->> 'ref' = 'ref-domain@1.1'"
        )
        .await,
        5
    );
    // the pack: Installed at 1.1, from the new file; its objects, each with the version that made it
    let row = sqlx::query("select version, state, encode(manifest_digest, 'hex') from control.pack where code = 'ref-domain'")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let text = std::fs::read_to_string(pack("ref-domain-1.1.toml")).unwrap();
    assert_eq!(
        (
            row.get::<String, _>(0),
            row.get::<String, _>(1),
            row.get::<String, _>(2)
        ),
        (
            "1.1".into(),
            "installed".into(),
            Manifest::parse(&text).unwrap().digest
        )
    );
    assert_eq!(count(&db, "select count(*) from control.pack_object where pack_code = 'ref-domain' and made_by_version = '1.0'").await, 11);
    assert_eq!(count(&db, "select count(*) from control.pack_object where pack_code = 'ref-domain' and made_by_version = '1.1'").await, 3);
    // what was there is as it was: the party's grade; the earlier rate row ends where the later one begins
    let party = tql_ok(
        &service,
        &["record", "get", "--type", "party", "--code", "P-MEI"],
    );
    assert_eq!(
        party["result"]["record"]["fields"]["grade"], "G2",
        "{party}"
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from control.rate_row where table_code = 'leave_days'"
        )
        .await,
        3
    );
    let fields: Vec<String> = tql(&service, &["describe", "party", "add"]).1["result"]["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["name"].as_str().map(str::to_string))
        .collect();
    assert!(fields.contains(&"contract_end".to_string()), "{fields:?}");
    assert_eq!(tql(&service, &["audit", "verify"]).1["result"]["ok"], true);
    // again: nothing to do; and an install of the new file says the same
    let after = events(&db).await.len();
    let (code, said) = ledgerd_pack(&db, &["upgrade", &pack("ref-domain-1.1.toml")]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("already installed"), "{said}");
    assert_eq!(events(&db).await.len(), after);
    db.drop().await;
}

#[tokio::test]
async fn pck_010_an_upgrade_that_would_drop_a_field_in_use_is_refused() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    installed_ok(&db, "ref-domain-1.0.toml");
    tql_ok(
        &service,
        &[
            "party", "add", "--code", "P-MEI", "--kind", "person", "--name", "Mei Lin", "--roles",
            "customer", "--grade", "G2", "--key", "p1",
        ],
    );
    // 1.2, without the field grade
    let text = std::fs::read_to_string(pack("ref-domain-1.0.toml")).unwrap();
    let from = text
        .find("[[fields]]\nrecord_type = \"party\"\nname = \"grade\"")
        .unwrap();
    let to = from
        + text[from..]
            .find("[[fields]]\nrecord_type = \"party\"\nname = \"joined\"")
            .unwrap();
    let dropped = format!("{}{}", &text[..from], &text[to..]).replacen(
        "version = \"1.0\"",
        "version = \"1.2\"",
        1,
    );
    let file = manifest("drops-grade", &dropped);
    let before = events(&db).await.len();
    let (code, said) = ledgerd_pack(&db, &["upgrade", file.to_str().unwrap()]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("field [party.grade]") && said.contains("drop") && said.contains("1 party"),
        "{said}"
    );
    assert_eq!(events(&db).await.len(), before, "nothing written");
    assert_eq!(count(&db, "select count(*) from control.pack where code = 'ref-domain' and version = '1.0' and state = 'installed'").await, 1);
    // a pack that is not installed is not upgraded; a lower version is not an upgrade
    let (code, said) = ledgerd_pack(&db, &["upgrade", &pack("ref-country-1.0.toml")]);
    assert_eq!(code, 4, "{said}");
    assert!(said.contains("not installed"), "{said}");
    std::fs::remove_dir_all(file.parent().unwrap()).ok();
    db.drop().await;
}

#[tokio::test]
async fn pck_019_an_upgrade_changes_a_rule_and_drops_one() {
    let db = support::fresh().await;
    business(&db).await;
    let head = |version: &str| {
        format!(
            "[pack]\ncode = \"ref-rules\"\nkind = \"domain\"\nversion = \"{version}\"\npublisher = \"TensorQuay\"\n\n"
        )
    };
    let rule = |code: &str, over: u32| {
        format!(
            "[[rules]]\ncode = \"{code}\"\napplies_to = \"group:journal\"\neffect = \"warn\"\ncondition = \"lines.count() > {over}\"\n\n"
        )
    };
    let one = manifest(
        "rules-1-0",
        &format!(
            "{}{}{}",
            head("1.0"),
            rule("ref.rules.a", 10),
            rule("ref.rules.b", 20)
        ),
    );
    let two = manifest(
        "rules-1-1",
        &format!("{}{}", head("1.1"), rule("ref.rules.a", 15)),
    );
    let (code, said) = ledgerd_pack(&db, &["install", one.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    let before = events(&db).await.len();

    let done = upgraded_ok(&db, two.to_str().unwrap());
    assert_eq!(
        done,
        json!({"pack": "ref-rules", "from": "1.0", "version": "1.1", "state": "installed", "made": 1, "retired": 1})
    );
    let written: Vec<String> = events(&db)
        .await
        .split_off(before)
        .into_iter()
        .map(|(command, _)| command)
        .collect();
    assert_eq!(
        written,
        vec![
            "pack.begin",
            "rule.install",
            "rule.uninstall",
            "pack.finish"
        ]
    );
    // the changed rule: a new version, the old one retired by the same event
    let versions: Vec<(String, bool, bool)> = sqlx::query(
        "select r.condition ->> 'text', r.retired_event_id is null, \
                r.retired_event_id = (select n.created_event_id from control.rule n where n.code = r.code and n.retired_event_id is null) \
           from control.rule r where r.code = 'ref.rules.a' order by r.created_event_id",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|row| (row.get(0), row.get(1), row.get::<Option<bool>, _>(2).unwrap_or(false)))
    .collect();
    assert_eq!(
        versions,
        vec![
            ("lines.count() > 10".to_string(), false, true),
            ("lines.count() > 15".to_string(), true, false)
        ]
    );
    // the dropped rule: retired, and no longer the pack's
    assert_eq!(count(&db, "select count(*) from control.rule where code = 'ref.rules.b' and retired_event_id is null").await, 0);
    assert_eq!(count(&db, "select count(*) from control.pack_object where pack_code = 'ref-rules' and retired_event_id is null").await, 1);
    for file in [one, two] {
        std::fs::remove_dir_all(file.parent().unwrap()).ok();
    }
    db.drop().await;
}

#[tokio::test]
async fn pck_022_an_upgrade_in_place_is_refused_before_anything_is_written() {
    let db = support::fresh().await;
    business(&db).await;
    installed_ok(&db, "ref-domain-1.0.toml");
    // a 1.1 that changes a field's type
    let text = std::fs::read_to_string(pack("ref-domain-1.1.toml")).unwrap();
    let changing = manifest(
        "changes-a-field",
        &text.replacen("data_type = \"choice\"", "data_type = \"text\"", 1),
    );
    let before = events(&db).await.len();
    let (code, said) = ledgerd_pack(&db, &["upgrade", changing.to_str().unwrap()]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("field [party.grade]") && said.contains("in place"),
        "{said}"
    );
    assert_eq!(events(&db).await.len(), before, "nothing written");
    assert_eq!(count(&db, "select count(*) from control.pack where code = 'ref-domain' and version = '1.0' and state = 'installed'").await, 1);
    std::fs::remove_dir_all(changing.parent().unwrap()).ok();
    db.drop().await;
}

/// RPT-006 through `ledgerd pack` and `tql` (milestone M7, task 5e): a pack brings a field of the class cost and a
/// base measure over it. The owner is answered; one who reads the journal without the class is refused, exit 5. The
/// pack's measure follows its pack: a new version on upgrade, retired on removal.
#[tokio::test]
async fn rpt_006_a_pack_s_measure_over_a_cost_field_through_ledgerd_and_tql() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let done = installed_ok(&db, "ref-cost-1.0.toml");
    assert_eq!(done["made"], 2, "{done}");
    for code in ["CASH", "SALES"] {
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
                "SGD",
                "--allow-negative",
                "true",
                "--key",
                code,
            ],
        );
    }
    for (key, amount, cost) in [("s1", "6000", "35.50"), ("s2", "4000", "20.25")] {
        tql_ok(
            &service,
            &[
                "journal",
                "post",
                "--kind",
                "money",
                "--effective-at",
                "2083-01-05T10:00:00+08:00",
                "--key",
                key,
                "--line",
                &format!("account=CASH,amount_minor={amount},currency=SGD"),
                "--line",
                &format!("account=SALES,amount_minor=-{amount},currency=SGD,unit_cost={cost}"),
            ],
        );
    }
    // the owner asks for the pack's measure, and for a margin over it
    let cost = tql_ok(
        &service,
        &[
            "report",
            "query",
            "--measures",
            "cost_total",
            "--group-by",
            "account",
        ],
    );
    assert_eq!(
        cost["result"]["rows"],
        json!([{"account": "SALES", "cost_total": "55.75"}]),
        "{cost}"
    );
    tql_ok(
        &service,
        &[
            "measure",
            "define",
            "--code",
            "margin",
            "--expression",
            // money enters a business measure in its currency's major units (task 5g): no hundred written into it
            "amount_out - cost_total",
            "--key",
            "m1",
        ],
    );
    let margin = tql_ok(
        &service,
        &[
            "report",
            "query",
            "--measures",
            "margin",
            "--where",
            "account = SALES",
        ],
    );
    assert_eq!(
        margin["result"]["rows"],
        json!([{"currency": "SGD", "margin": "44.25"}]),
        "{margin}"
    );
    // the list shows it as a base measure of a pack
    let listed = tql_ok(&service, &["measure", "list"]);
    let measures = listed["result"]["subjects"][0]["measures"]
        .as_array()
        .unwrap();
    let mine = measures
        .iter()
        .find(|m| m["code"] == "cost_total")
        .unwrap_or_else(|| panic!("{listed}"));
    assert_eq!(
        mine,
        &json!({"code": "cost_total", "version": 1, "kind": "base", "definition": "the sum of line.unit_cost", "value": "number", "origin": "pack"})
    );

    // one who reads the journal and holds no class: refused, exit 5, naming the measure, the field and the class
    tql_ok(
        &service,
        &[
            "role",
            "add",
            "--code",
            "clerk",
            "--name",
            "Clerk",
            "--for-kind",
            "person",
            "--key",
            "c1",
        ],
    );
    tql_ok(
        &service,
        &[
            "permission",
            "set",
            "--role",
            "clerk",
            "--resource",
            "group:journal-read",
            "--scope",
            "all",
            "--key",
            "c2",
        ],
    );
    tql_ok(
        &service,
        &[
            "actor", "add", "--code", "clerk", "--kind", "person", "--key", "c3",
        ],
    );
    tql_ok(
        &service,
        &[
            "role", "grant", "--actor", "clerk", "--role", "clerk", "--key", "c4",
        ],
    );
    let clerk = db.credential("clerk").await;
    for measure in ["cost_total", "margin"] {
        let out = Command::new(program("tql"))
            .args(["report", "query", "--measures", measure, "--output", "json"])
            .env_clear()
            .env("LEDGER_URL", &service.url)
            .env("LEDGER_CREDENTIAL", &clerk)
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(5), "{measure}: {said}");
        assert!(
            said.contains("cost_total") && said.contains("line.unit_cost") && said.contains("cost"),
            "{said}"
        );
        assert!(
            !said.contains("55.75") && !said.contains("44.25"),
            "no figure comes back: {said}"
        );
    }

    // upgraded: the changed measure is version 2, a new one comes; only what changed was sent
    let before = events(&db).await.len();
    let done = upgraded_ok(&db, &pack("ref-cost-1.1.toml"));
    assert_eq!(
        (done["made"].as_i64(), done["retired"].as_i64()),
        (Some(2), Some(0)),
        "{done}"
    );
    let written: Vec<String> = events(&db)
        .await
        .split_off(before)
        .into_iter()
        .map(|(command, _)| command)
        .collect();
    assert_eq!(
        written,
        vec![
            "pack.begin",
            "measure.install",
            "measure.install",
            "pack.finish"
        ]
    );
    let both = tql_ok(
        &service,
        &["report", "query", "--measures", "cost_total,costed_lines"],
    );
    assert_eq!(
        both["result"]["rows"],
        json!([{"cost_total": "55.75", "costed_lines": 2}]),
        "{both}"
    );
    assert_eq!(both["result"]["measures"][0]["version"], 2, "{both}");
    assert_eq!(
        both["result"]["measures"][0]["definition"],
        "the sum of line.unit_cost above zero"
    );

    // removed: refused while the field holds values, which is what the measure reads; said plainly
    let (code, said) = ledgerd_pack(&db, &["remove", "ref-cost"]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("line.unit_cost") && said.contains("2 lines"),
        "{said}"
    );
    // and while a measure of the business's own reads the pack's measure
    assert!(
        said.contains("cost_total") && said.contains("margin"),
        "{said}"
    );
    assert_eq!(count(&db, "select count(*) from control.report_measure where origin = 'pack' and retired_event_id is null").await, 2);
    assert_eq!(
        count(
            &db,
            "select count(*) from control.pack where code = 'ref-cost' and state = 'installed'"
        )
        .await,
        1
    );
    db.drop().await;
}

/// RPT-012 through `tql` and `ledgerd pack` (milestone M7, task 5f): a report saved by the business and one brought by
/// a pack run as saved; the answer names the report and its version; the pack's report leaves with its pack.
#[tokio::test]
async fn rpt_012_saved_reports_through_tql_and_a_pack() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    for code in ["CASH", "SALES"] {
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
                "SGD",
                "--allow-negative",
                "true",
                "--key",
                code,
            ],
        );
    }
    for (key, amount, at) in [
        ("s1", "6000", "2083-01-05T10:00:00+08:00"),
        ("s2", "4000", "2083-01-20T10:00:00+08:00"),
        ("s3", "2500", "2083-02-03T10:00:00+08:00"),
    ] {
        tql_ok(
            &service,
            &[
                "journal",
                "post",
                "--kind",
                "money",
                "--effective-at",
                at,
                "--key",
                key,
                "--line",
                &format!("account=CASH,amount_minor={amount},currency=SGD"),
                "--line",
                &format!("account=SALES,amount_minor=-{amount},currency=SGD"),
            ],
        );
    }
    // saved by the business, in the words of the question itself
    let saved = tql_ok(
        &service,
        &[
            "report",
            "save",
            "--code",
            "cash-by-month",
            "--name",
            "Cash in, by month",
            "--measures",
            "amount_in,line_count",
            "--group-by",
            "month",
            "--where",
            "account = CASH",
            "--key",
            "r1",
        ],
    );
    assert_eq!(
        saved["result"],
        json!({"kind": "report", "code": "cash-by-month", "version": 1}),
        "{saved}"
    );
    let direct = tql_ok(
        &service,
        &[
            "report",
            "query",
            "--measures",
            "amount_in,line_count",
            "--group-by",
            "month",
            "--where",
            "account = CASH",
        ],
    );
    let run = tql_ok(&service, &["report", "run", "--code", "cash-by-month"]);
    assert_eq!(run["result"]["rows"], direct["result"]["rows"], "{run}");
    assert_eq!(
        run["result"]["rows"],
        json!([{"month": "2083-01", "currency": "SGD", "amount_in": 10000, "line_count": 2},
               {"month": "2083-02", "currency": "SGD", "amount_in": 2500, "line_count": 1}])
    );
    assert_eq!(
        run["result"]["report"],
        json!({"code": "cash-by-month", "version": 1, "name": "Cash in, by month"})
    );
    assert_eq!(run["result"]["measures"], direct["result"]["measures"]);
    // a period given at the run
    let january = tql_ok(
        &service,
        &[
            "report",
            "run",
            "--code",
            "cash-by-month",
            "--period",
            "2083-01",
        ],
    );
    assert_eq!(
        january["result"]["rows"].as_array().unwrap().len(),
        1,
        "{january}"
    );
    // a question that could not be asked is not saved
    let (code, said) = tql(
        &service,
        &[
            "report",
            "save",
            "--code",
            "bad",
            "--measures",
            "profit",
            "--key",
            "r2",
        ],
    );
    assert_eq!(code, 4, "{said}");
    assert!(said.to_string().contains("measure profit"), "{said}");

    // a pack brings a report: it runs as the business's own does, and the list tells them apart
    let done = installed_ok(&db, "ref-reports-1.0.toml");
    assert_eq!(done["made"], 1, "{done}");
    let packed = tql_ok(
        &service,
        &[
            "report",
            "run",
            "--code",
            "money-by-account",
            "--period",
            "2083-01",
        ],
    );
    assert_eq!(
        packed["result"]["rows"],
        json!([{"account": "CASH", "currency": "SGD", "amount_total": 10000, "line_count": 2},
               {"account": "SALES", "currency": "SGD", "amount_total": -10000, "line_count": 2}])
    );
    assert_eq!(
        packed["result"]["report"],
        json!({"code": "money-by-account", "version": 1, "name": "Money, by account"})
    );
    let listed = tql_ok(&service, &["report", "list"]);
    let reports: Vec<(String, String)> = listed["result"]["reports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["code"].as_str().unwrap().to_string(),
                r["origin"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        reports,
        vec![
            ("cash-by-month".to_string(), "business".to_string()),
            ("money-by-account".to_string(), "pack".to_string())
        ]
    );
    assert_eq!(
        listed["result"]["reports"][0]["question"],
        json!({"measures": ["amount_in", "line_count"], "group_by": ["month"], "where": "account = CASH"})
    );
    // the pack removed: its report is retired, the business's own stays
    let (exit, said) = ledgerd_pack(&db, &["remove", "ref-reports"]);
    assert_eq!(exit, 0, "{said}");
    let removed: Value = serde_json::from_str(said.lines().next().unwrap_or_default()).unwrap();
    assert_eq!(
        (removed["retired"].as_i64(), removed["kept"].as_i64()),
        (Some(1), Some(0)),
        "{said}"
    );
    let (code, said) = tql(&service, &["report", "run", "--code", "money-by-account"]);
    assert_eq!(code, 4, "{said}");
    tql_ok(&service, &["report", "run", "--code", "cash-by-month"]);
    // retired by the business: it no longer runs
    tql_ok(
        &service,
        &["report", "retire", "--code", "cash-by-month", "--key", "r3"],
    );
    let (code, said) = tql(&service, &["report", "run", "--code", "cash-by-month"]);
    assert_eq!(code, 4, "{said}");
    assert!(said.to_string().contains("cash-by-month"), "{said}");
    db.drop().await;
}

/// A pack's business measures through `ledgerd pack` (M8, task 8b-1): installed after the measures they read, changed
/// in place by an upgrade, and removed with their pack, before what they read. The pack's own business measures read
/// its base measures: that holds nothing back. A measure of the business's own that reads one does.
#[tokio::test]
async fn a_pack_s_business_measures_install_upgrade_and_go_with_it() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let done = installed_ok(&db, "ref-stock-1.0.toml");
    assert_eq!(done["made"], 5, "{done}");
    let listed = tql_ok(&service, &["measure", "list"]);
    let measures = listed["result"]["subjects"][0]["measures"]
        .as_array()
        .unwrap();
    let sell_through = measures
        .iter()
        .find(|m| m["code"] == "sell_through")
        .unwrap_or_else(|| panic!("{listed}"));
    assert_eq!(
        (
            &sell_through["kind"],
            &sell_through["origin"],
            &sell_through["version"]
        ),
        (&json!("business"), &json!("pack"), &json!(1)),
        "{listed}"
    );

    let before = events(&db).await.len();
    let done = upgraded_ok(&db, &pack("ref-stock-1.1.toml"));
    assert_eq!(
        (done["made"].as_i64(), done["retired"].as_i64()),
        (Some(2), Some(0)),
        "{done}"
    );
    let written: Vec<String> = events(&db)
        .await
        .split_off(before)
        .into_iter()
        .map(|(command, _)| command)
        .collect();
    assert_eq!(
        written,
        vec![
            "pack.begin",
            "measure.define",
            "measure.define",
            "pack.finish"
        ]
    );
    let listed = tql_ok(&service, &["measure", "list"]);
    let measures = listed["result"]["subjects"][0]["measures"]
        .as_array()
        .unwrap();
    let versions: Vec<(String, i64)> = measures
        .iter()
        .filter(|m| m["origin"] == "pack")
        .map(|m| {
            (
                m["code"].as_str().unwrap().to_string(),
                m["version"].as_i64().unwrap(),
            )
        })
        .collect();
    for (code, version) in [
        ("sell_through", 2),
        ("lines_per_unit", 1),
        ("on_hand_end", 1),
    ] {
        assert!(
            versions.contains(&(code.to_string(), version)),
            "{code} {version}: {versions:?}"
        );
    }

    // a measure of the business's own over the pack's units_sold holds the pack back, named
    tql_ok(
        &service,
        &[
            "measure",
            "define",
            "--code",
            "half_sold",
            "--expression",
            "units_sold / 2",
            "--key",
            "d1",
        ],
    );
    let (code, said) = ledgerd_pack(&db, &["remove", "ref-stock"]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("units_sold") && said.contains("half_sold"),
        "{said}"
    );
    assert!(
        !said.contains("sell_through"),
        "the pack's own measures hold nothing back: {said}"
    );
    tql_ok(
        &service,
        &["measure", "retire", "--code", "half_sold", "--key", "r1"],
    );

    let done = removed_ok(&db, "ref-stock");
    assert_eq!(
        (done["state"].as_str(), done["retired"].as_i64()),
        (Some("removed"), Some(6)),
        "{done}"
    );
    let listed = tql_ok(&service, &["measure", "list"]);
    assert!(
        !listed.to_string().contains("\"origin\":\"pack\""),
        "{listed}"
    );
    db.drop().await;
}

/// A pack's variant fields through `ledgerd pack` and `tql` (M8, task 8b-2; FSH-005): installed as fields of the
/// dictionary, they check a new variant's attributes, and a season put on a variant is refused by the pack's item
/// field. Variants holding one of its variant fields hold the pack back, counted.
#[tokio::test]
async fn a_pack_s_variant_fields_check_variants_and_hold_back_its_removal() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let done = installed_ok(&db, "ref-variants-1.0.toml");
    assert_eq!(done["made"], 3, "{done}");
    let listed = tql_ok(&service, &["field", "list", "--record-type", "variant"]);
    let names: Vec<&str> = listed["result"]["fields"]
        .as_array()
        .unwrap_or_else(|| panic!("{listed}"))
        .iter()
        .map(|field| field["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["colour", "size"], "{listed}");

    tql_ok(
        &service,
        &[
            "item",
            "add",
            "--code",
            "SHOE",
            "--name",
            "Shoe",
            "--season",
            "SS27",
            "--variant",
            "sku=SHOE-38,attributes=size:38;colour:black",
            "--key",
            "i1",
        ],
    );
    // FSH-005: a season put on a variant
    let (code, said) = tql(
        &service,
        &[
            "variant",
            "add",
            "--item",
            "SHOE",
            "--sku",
            "SHOE-39",
            "--attributes",
            "size:39;season:SS27",
            "--key",
            "v1",
        ],
    );
    assert_eq!(code, 4, "{said}");
    assert!(
        said.to_string()
            .contains("season is a field of the item, not of a variant"),
        "{said}"
    );
    let (code, said) = tql(
        &service,
        &[
            "variant",
            "add",
            "--item",
            "SHOE",
            "--sku",
            "SHOE-43",
            "--attributes",
            "size:43",
            "--key",
            "v2",
        ],
    );
    assert_eq!(code, 4, "{said}");
    assert!(said.to_string().contains("43"), "{said}");
    tql_ok(
        &service,
        &[
            "variant",
            "add",
            "--item",
            "SHOE",
            "--sku",
            "SHOE-39",
            "--attributes",
            "size:39",
            "--key",
            "v3",
        ],
    );

    let (code, said) = ledgerd_pack(&db, &["remove", "ref-variants"]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("variant.size") && said.contains("it holds values in 2 variants"),
        "{said}"
    );
    assert!(
        said.contains("variant.colour") && said.contains("it holds values in 1 variant"),
        "{said}"
    );
    db.drop().await;
}

/// The installer's five new sections through `ledgerd pack` (M8, task 3; design section 20): installed, then held back
/// from removal at the plan, named and counted, by what uses them: a document of the pack's type, and a line that
/// carries its tax code.
#[tokio::test]
async fn a_pack_s_sections_hold_back_its_removal_while_used() {
    let db = support::fresh().await;
    business(&db).await;
    let done = installed_ok(&db, "ref-sections-1.0.toml");
    assert_eq!(done["made"], 9, "{done}");
    // a goods receipt with one line at SR, made as the kernel's record_* functions will make one (task 5)
    let mut tx = db.owner.begin().await.unwrap();
    sqlx::query(
        "select set_config('ledger.business_id', (select id::text from foundation.business), true), \
                set_config('ledger.scope', 'all', true)",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let id: String = sqlx::query_scalar("select d.id::text from kernel.make_document($1) d")
        .bind(
            json!({"doc_type": "stock_receipt", "effective_at": "2083-01-05T10:00:00+08:00",
                     "total_minor": 1090, "tax_minor": 90, "currency": "SGD"}),
        )
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    sqlx::query("select kernel.write_document_lines($1::uuid, $2)")
        .bind(&id)
        .bind(
            json!([{"description": "Shoe 38", "quantity": "1", "total_minor": 1090, "tax_minor": 90,
                      "tax_code": "SR", "tax_rate": "9"}]),
        )
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("select kernel.append_event($1)")
        .bind(
            json!({"command": "test.receipt", "inputs": {}, "result": {}, "actor": "owner",
                     "idempotency_key": "r1", "correlation_id": "c-r1"}),
        )
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let (code, said) = ledgerd_pack(&db, &["remove", "ref-sections"]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("stock_receipt") && said.contains("it has 1 document"),
        "{said}"
    );
    assert!(
        said.contains("SR") && said.contains("it is on 1 line"),
        "{said}"
    );
    db.drop().await;
}

/// What a pack made goes with it, its calculation too; and what the business made keeps the pack while it names one of its
/// fields. A calculation that names a field that is gone could compute nothing, and stopped a profile in the next business.
#[tokio::test]
async fn a_removal_leaves_nothing_that_names_what_is_gone() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    installed_ok(&db, "ref-domain-1.0.toml");
    let line = |text: &str| tql(&service, &text.split_whitespace().collect::<Vec<_>>());
    let (code, reply) = line(
        "calculation define --code bonus --formula record.grade==\"G3\"?2:1 --record-type party --fields grade \
         --period year --output-scale 0 --on-input-change keep --valid-from 2026-01-01 --key own-calc",
    );
    assert_eq!(code, 0, "{reply}");
    let (exit, said) = ledgerd_pack(&db, &["remove", "ref-domain"]);
    assert_eq!(exit, 4, "{said}");
    assert!(
        said.contains("party.grade") && said.contains("the business's calculation bonus names it"),
        "{said}"
    );
    // the business has no command that takes its own calculation back: as if it had never made it
    sqlx::query("delete from control.calculation where code = 'bonus'")
        .execute(&db.owner)
        .await
        .unwrap();
    removed_ok(&db, "ref-domain");
    assert_eq!(
        count(&db, "select count(*) from control.calculation").await,
        0
    );
    let exported = tql_ok(&service, &["profile", "export"]);
    assert!(
        exported["result"]["profile"]["calculations"].is_null(),
        "{exported}"
    );
}

/// A removal of before left such a calculation: a profile leaves it out, names it, and goes to another business whole.
#[tokio::test]
async fn a_profile_leaves_out_what_names_a_retired_field() {
    let db = support::fresh().await;
    business(&db).await;
    let service_of = service(&db).await;
    let line = |text: &str| {
        let (code, reply) = tql(&service_of, &text.split_whitespace().collect::<Vec<_>>());
        assert_eq!(code, 0, "{text}: {reply}");
        reply["result"].clone()
    };
    line("field add --record-type party --name level --data-type text --key f1");
    line(
        "calculation define --code bonus --formula record.level==\"G3\"?2:1 --record-type party --fields level \
         --period year --output-scale 0 --on-input-change keep --valid-from 2026-01-01 --key c1",
    );
    line("field retire --record-type party --name level --key f2");
    let folder = std::env::temp_dir().join(format!("ledger-left-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("profile.toml").display().to_string();
    let exported = line(&format!("profile export --file {file}"));
    assert_eq!(
        exported["left_out"][0],
        json!({"kind": "calculation", "code": "bonus", "why": "it names party.level, which is retired"}),
        "{exported}"
    );
    let other_db = support::fresh().await;
    business(&other_db).await;
    let other = service(&other_db).await;
    tql_ok(&other, &["profile", "apply", &file]);
    std::fs::remove_dir_all(&folder).ok();
}
