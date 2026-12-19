//! An import's apply through `tql` and the running service (milestone M7, task 6d: cases IMP-006, IMP-007, IMP-008,
//! IMP-009 and IMP-011 end to end). Written before the code, from `docs/design/m7-shared-services.md`, "Task 6d in
//! detail".

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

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

/// A count, by a query of the test's own (some name a batch).
async fn count(db: &TestDb, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// A command sent by hand, without an Idempotency-Key: the answer's envelope.
fn post_without_a_key(service: &Service, path: &str, body: &Value) -> Value {
    post_by_hand(service, path, None, body)
}

/// A command sent by hand, with the key given or none: the answer's envelope.
fn post_by_hand(service: &Service, path: &str, key: Option<&str>, body: &Value) -> Value {
    let address = service.url.trim_start_matches("http://").to_string();
    let mut stream = TcpStream::connect(&address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let body = body.to_string();
    let key = key.map_or(String::new(), |key| format!("Idempotency-Key: {key}\r\n"));
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Type: application/json\r\n\
         {key}Authorization: Bearer {}\r\nContent-Length: {}\r\n\r\n{body}",
        service.credential,
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (_, text) = answer.split_once("\r\n\r\n").unwrap_or(("", ""));
    serde_json::from_str(text).unwrap_or(Value::Null)
}

/// A file of the test's own, in a folder of its own.
fn file(name: &str, text: &str) -> String {
    let folder = std::env::temp_dir().join(format!("ledgerd-apply-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{name}.csv"));
    std::fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_string()
}

/// A file uploaded and mapped through `tql`: its batch and the mapping's answer.
fn mapped(service: &Service, path: &str, kind: &str, mapping: &[&str]) -> (String, Value) {
    let batch = tql_ok(service, &["import", "upload", path, "--kind", kind])["batch"]
        .as_str()
        .unwrap()
        .to_string();
    let mut arguments = vec!["import", "map", "--batch", &batch];
    arguments.extend(mapping);
    let answer = tql_ok(service, &arguments);
    (batch, answer)
}

/// IMP-006: the clean file, previewed, applied: forty parties, each its own `party.add` event by the importing person,
/// with the row's key and the import as its source; the batch applied with its counts. IMP-008: the same file again,
/// with the same mapping: every row done before; no new party event; the second batch's own steps are its audit.
#[tokio::test]
async fn imp_006_and_008_a_file_applied_then_the_same_file_again() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let clean = fixture("parties-clean.csv");
    let (batch, mapping) = mapped(
        &service,
        &clean,
        "parties",
        &["--proposed", "--fixed", "roles:customer"],
    );
    tql_ok(&service, &["import", "preview", "--batch", &batch]);
    // the preview is the dry run: apply as a dry run is refused, by tql and by the service
    let (code, said) = tql(
        &service,
        &["import", "apply", "--batch", &batch, "--dry-run"],
    );
    assert_eq!(code, 4, "{said}");
    let (code, said) = tql(
        &service,
        &[
            "import",
            "apply",
            "--batch",
            &batch,
            "--after",
            "0",
            "--dry-run",
        ],
    );
    assert_eq!(code, 4, "{said}");
    assert!(
        said["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("the preview is the dry run"),
        "{said}"
    );
    let adds = "select count(*) from kernel.event where command = 'party.add'";
    assert_eq!(count(&db, adds).await, 0);
    // a commit needs its key: without one, apply is refused before any row is run
    let keyless = post_without_a_key(
        &service,
        "/v1/commands/import.apply",
        &json!({"inputs": {"batch": batch}}),
    );
    assert_eq!(keyless["error"]["code"], "invalid", "{keyless}");
    assert!(
        keyless["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("Idempotency-Key"),
        "{keyless}"
    );
    assert_eq!(count(&db, adds).await, 0);
    // a dry run sent with a key is a dry run still: refused, and no row is run
    let dry = post_by_hand(
        &service,
        "/v1/commands/import.apply?dry_run=true",
        Some("dry-with-a-key"),
        &json!({"inputs": {"batch": batch}}),
    );
    assert!(
        dry["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("the preview is the dry run"),
        "{dry}"
    );
    assert_eq!(count(&db, adds).await, 0);

    let applied = tql_ok(
        &service,
        &["import", "apply", "--batch", &batch, "--key", "ap-1"],
    );
    assert_eq!(
        json!([applied["state"], applied["counts"], applied["rows"]]),
        json!(["applied", {"applied": 40}, []])
    );
    // forty events, each the row's own: its key, its source, its person
    assert_eq!(count(&db, adds).await, 40);
    assert_eq!(count(&db, "select count(*) from kernel.party").await, 40);
    let digest = &mapping["mapping_digest"].as_str().unwrap()[..32];
    let first: (String, Value, String) = {
        let row = sqlx::query(
            "select e.idempotency_key, e.source, a.code from kernel.event e \
               join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
              where e.command = 'party.add' and e.inputs ->> 'code' = 'C-0001'",
        )
        .fetch_one(&db.owner)
        .await
        .unwrap();
        use sqlx::Row;
        (row.get(0), row.get(1), row.get(2))
    };
    assert!(
        first.0.starts_with("import:") && first.0.ends_with(&format!(":{digest}:1")),
        "{}",
        first.0
    );
    assert_eq!(
        first.1,
        json!({"kind": "import", "ref": format!("{batch}:1")})
    );
    assert_eq!(first.2, "owner");
    let aisha = tql_ok(
        &service,
        &["record", "get", "--type", "party", "--code", "C-0001"],
    );
    assert!(aisha.to_string().contains("Aisha Rahman"), "{aisha}");

    // IMP-008: the same file, the same mapping, a second batch
    let (second, again) = mapped(
        &service,
        &clean,
        "parties",
        &["--proposed", "--fixed", "roles:customer"],
    );
    assert_ne!(second, batch);
    assert_eq!(again["mapping_digest"], mapping["mapping_digest"]);
    let preview = tql_ok(&service, &["import", "preview", "--batch", &second]);
    assert_eq!(preview["counts"], json!({"done": 40}));
    let applied = tql_ok(&service, &["import", "apply", "--batch", &second]);
    assert_eq!(
        json!([applied["state"], applied["counts"]]),
        json!(["applied", {"done": 40}])
    );
    assert_eq!(count(&db, adds).await, 40, "no new party event");
    // the first batch is applied: its page sent again with its key (an answer lost, say) is a replay of the record,
    // every row done, nothing run (task 6e's correction)
    let (code, said) = tql(
        &service,
        &[
            "import", "apply", "--batch", &batch, "--after", "0", "--limit", "1000", "--key",
            "ap-1:1",
        ],
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        json!([
            said["replayed"],
            said["result"]["state"],
            said["result"]["counts"]
        ]),
        json!([true, "applied", {"done": 40}])
    );
    assert_eq!(count(&db, adds).await, 40);
    let audit = format!(
        "select count(*) from kernel.event where command like 'import.%' and inputs ->> 'batch' = '{second}'"
    );
    assert!(
        count(&db, &audit).await >= 3,
        "the second import's own steps are kept"
    );
    db.drop().await;
}

/// IMP-007: a file whose row 7 is refused at apply (a grade its field does not take): partly applied, 39 applied and
/// row 7's reason; the mapping fixed, previewed and applied again: applied, the 39 done before and no event of theirs
/// again.
#[tokio::test]
async fn imp_007_a_failing_row_does_not_stop_the_others() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let text = std::fs::read_to_string(fixture("parties-clean.csv")).unwrap();
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    assert!(
        lines[7].starts_with("C-0007,") && lines[7].ends_with(",C"),
        "{}",
        lines[7]
    );
    lines[7] = format!("{}VIP", &lines[7][..lines[7].len() - 1]);
    let path = file("row-7", &(lines.join("\n") + "\n"));
    let (batch, _) = mapped(
        &service,
        &path,
        "parties",
        &[
            "--proposed",
            "--columns",
            "6:grade",
            "--fixed",
            "roles:customer",
            "--new-field",
            "name=grade,data_type=choice,allowed_values=A|B|C",
        ],
    );
    tql_ok(&service, &["import", "preview", "--batch", &batch]);
    let applied = tql_ok(
        &service,
        &["import", "apply", "--batch", &batch, "--key", "ap-7"],
    );
    assert_eq!(
        json!([applied["state"], applied["counts"]]),
        json!(["partly_applied", {"applied": 39, "failed": 1}])
    );
    // the page sent again with its key, while the batch is partly applied: the rows are worked out again (each applied
    // before is done), and the record is a replay
    let (code, said) = tql(
        &service,
        &[
            "import", "apply", "--batch", &batch, "--after", "0", "--limit", "1000", "--key",
            "ap-7:1",
        ],
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        json!([said["replayed"], said["result"]["counts"]]),
        json!([true, {"done": 39, "failed": 1}])
    );
    let row_7 = &applied["rows"][0];
    assert_eq!(
        json!([
            row_7["row"],
            row_7["outcome"],
            row_7["column"],
            row_7["field"]
        ]),
        json!([7, "failed", 6, "grade"])
    );
    assert!(row_7["reason"].as_str().unwrap().contains("VIP"), "{row_7}");
    let adds = "select count(*) from kernel.event where command = 'party.add'";
    assert_eq!(count(&db, adds).await, 39);
    // the fix: the grade column left out
    tql_ok(
        &service,
        &[
            "import",
            "map",
            "--batch",
            &batch,
            "--proposed",
            "--columns",
            "6:-",
            "--fixed",
            "roles:customer",
        ],
    );
    let preview = tql_ok(&service, &["import", "preview", "--batch", &batch]);
    assert_eq!(preview["counts"], json!({"done": 39, "would_be_done": 1}));
    let applied = tql_ok(&service, &["import", "apply", "--batch", &batch]);
    assert_eq!(
        json!([applied["state"], applied["counts"]]),
        json!(["applied", {"done": 39, "applied": 1}])
    );
    assert_eq!(count(&db, adds).await, 40, "row 7 alone was added");
    db.drop().await;
}

/// IMP-009: the dups file applied: the five duplicates skipped and counted. With `update`: the parties the business
/// holds get a new version; the others are added.
#[tokio::test]
async fn imp_009_duplicates_are_skipped_or_update_as_the_batch_says() {
    for (on_duplicate, applied, skipped) in [("skip", 35, 5), ("update", 37, 3)] {
        let db = support::fresh().await;
        business(&db).await;
        let service = service(&db).await;
        for code in ["C-9001", "C-9002"] {
            tql_ok(
                &service,
                &[
                    "party",
                    "add",
                    "--code",
                    code,
                    "--kind",
                    "person",
                    "--name",
                    "Held Already",
                    "--roles",
                    "customer",
                    "--key",
                    &format!("held-{code}"),
                ],
            );
        }
        let (batch, _) = mapped(
            &service,
            &fixture("parties-dups.csv"),
            "parties",
            &[
                "--proposed",
                "--fixed",
                "roles:customer",
                "--on-duplicate",
                on_duplicate,
            ],
        );
        tql_ok(&service, &["import", "preview", "--batch", &batch]);
        let answer = tql_ok(&service, &["import", "apply", "--batch", &batch]);
        assert_eq!(answer["state"], "applied", "{on_duplicate}: {answer}");
        assert_eq!(
            json!([answer["counts"]["applied"], answer["counts"]["skipped"]]),
            json!([applied, skipped]),
            "{on_duplicate}: {answer}"
        );
        let held = tql_ok(
            &service,
            &["record", "get", "--type", "party", "--code", "C-9001"],
        );
        let named = if on_duplicate == "update" {
            "Terence Yeo"
        } else {
            "Held Already"
        };
        assert!(held.to_string().contains(named), "{on_duplicate}: {held}");
        db.drop().await;
    }
}

/// IMP-011 end to end: formula-like text, applied, is read back as the text it was.
#[tokio::test]
async fn imp_011_formula_like_text_stays_text() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let path = file(
        "formulas",
        "code,name,kind,phone\nC-0101,=cmd|' /C calc'!A0,person,+65 8000 0001\nC-0102,@SUM(A1),organisation,\n",
    );
    let (batch, _) = mapped(
        &service,
        &path,
        "parties",
        &["--proposed", "--fixed", "roles:customer"],
    );
    tql_ok(&service, &["import", "preview", "--batch", &batch]);
    let applied = tql_ok(&service, &["import", "apply", "--batch", &batch]);
    assert_eq!(applied["counts"], json!({"applied": 2}));
    let first = tql_ok(
        &service,
        &["record", "get", "--type", "party", "--code", "C-0101"],
    );
    let text = first.to_string();
    assert!(
        text.contains(r#"=cmd|' /C calc'!A0"#) && text.contains("+65 8000 0001"),
        "{first}"
    );
    let second = tql_ok(
        &service,
        &["record", "get", "--type", "party", "--code", "C-0102"],
    );
    assert!(second.to_string().contains("@SUM(A1)"), "{second}");
    db.drop().await;
}

/// An items file applied: each item with its variants, in the file's order.
#[tokio::test]
async fn an_items_file_is_applied_with_its_variants() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let (batch, _) = mapped(
        &service,
        &fixture("items-shoes.csv"),
        "items",
        &[
            "--proposed",
            "--columns",
            "7:attribute.size;8:attribute.colour",
        ],
    );
    tql_ok(&service, &["import", "preview", "--batch", &batch]);
    let applied = tql_ok(&service, &["import", "apply", "--batch", &batch]);
    assert_eq!(
        json!([applied["state"], applied["counts"]]),
        json!(["applied", {"applied": 12}])
    );
    assert_eq!(count(&db, "select count(*) from kernel.item").await, 3);
    assert_eq!(
        count(&db, "select count(*) from kernel.item_variant").await,
        12
    );
    let runner = tql_ok(
        &service,
        &["record", "get", "--type", "item", "--code", "SH-RUN"],
    );
    assert!(runner.to_string().contains("SH-RUN-42-WHT"), "{runner}");
    db.drop().await;
}

/// A row whose command is held for approval is held in the answer, with its request; the batch is partly applied.
#[tokio::test]
async fn a_row_held_for_approval_is_held_in_the_answer() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    tql_ok(
        &service,
        &[
            "party",
            "add",
            "--code",
            "C-9001",
            "--kind",
            "person",
            "--name",
            "Held Already",
            "--roles",
            "customer",
            "--phone",
            "+65 9000 0001",
            "--key",
            "held",
        ],
    );
    tql_ok(
        &service,
        &[
            "rule",
            "set",
            "--code",
            "party.phone-change",
            "--applies-to",
            "command:party.update",
            "--effect",
            "approval",
            "--condition",
            "changed.any(f, f.name == \"phone\")",
            "--roles",
            "manager",
            "--key",
            "rule-phone",
        ],
    );
    // a manager imports (the rule holds a manager's change; the owner is the one who approves)
    for (words, key) in [
        ("actor add --code mgr --kind person", "a-mgr"),
        (
            "role grant --actor mgr --role manager --units ROOT",
            "g-mgr",
        ),
    ] {
        let mut arguments: Vec<&str> = words.split(' ').collect();
        arguments.extend(["--key", key]);
        tql_ok(&service, &arguments);
    }
    let mut service = service;
    service.credential = db.credential("mgr").await;
    let path = file(
        "held",
        "code,name,kind,phone\nC-9001,Terence Yeo,person,+65 8000 0039\nC-0001,Aisha Rahman,person,+65 8000 0001\n",
    );
    let (batch, _) = mapped(
        &service,
        &path,
        "parties",
        &[
            "--proposed",
            "--fixed",
            "roles:customer",
            "--on-duplicate",
            "update",
        ],
    );
    tql_ok(&service, &["import", "preview", "--batch", &batch]);
    let applied = tql_ok(&service, &["import", "apply", "--batch", &batch]);
    assert_eq!(
        json!([applied["state"], applied["counts"]]),
        json!(["partly_applied", {"applied": 1, "held": 1}])
    );
    let held = &applied["rows"][0];
    assert_eq!(
        json!([held["row"], held["outcome"], held["command"]]),
        json!([1, "held", "party.update"])
    );
    assert!(
        held["request"]
            .as_str()
            .unwrap_or_default()
            .starts_with("APR-"),
        "{held}"
    );
    db.drop().await;
}

/// An items file whose first item's row is refused (its barcode is used): that row fails with the command's code and
/// rule, its variants fail too, with `variant.add`'s own reason; the other items are applied.
#[tokio::test]
async fn an_item_row_refused_fails_with_its_variants() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    tql_ok(
        &service,
        &[
            "item",
            "add",
            "--code",
            "SH-OLD",
            "--name",
            "Old Shoe",
            "--variant",
            "sku=SH-OLD-1,barcode=9550000000001",
            "--key",
            "held-old",
        ],
    );
    let (batch, _) = mapped(
        &service,
        &fixture("items-shoes.csv"),
        "items",
        &[
            "--proposed",
            "--columns",
            "7:attribute.size;8:attribute.colour",
        ],
    );
    tql_ok(&service, &["import", "preview", "--batch", &batch]);
    let applied = tql_ok(&service, &["import", "apply", "--batch", &batch]);
    assert_eq!(
        json!([applied["state"], applied["counts"]]),
        json!(["partly_applied", {"applied": 6, "failed": 6}])
    );
    let rows = applied["rows"].as_array().unwrap();
    assert_eq!(
        json!([
            rows[0]["row"],
            rows[0]["command"],
            rows[0]["code"],
            rows[0]["rule"]
        ]),
        json!([1, "item.add", "refused", "record.code-unique"])
    );
    assert_eq!(
        json!([rows[1]["row"], rows[1]["outcome"], rows[1]["command"]]),
        json!([2, "failed", "variant.add"])
    );
    assert!(
        rows[1]["reason"]
            .as_str()
            .unwrap_or_default()
            .contains("SH-RUN"),
        "{}",
        rows[1]
    );
    assert_eq!(count(&db, "select count(*) from kernel.item").await, 3);
    db.drop().await;
}

// ---- M7, task 6e: what guards an import, through `tql` and the running service. Written before the code.

/// An actor of the owner's making, with a role of its own holding exactly these permissions; the service, signed in
/// as that actor.
async fn person_who_may(db: &TestDb, owner: &Service, code: &str, permissions: &[&str]) -> Service {
    let role = format!("role-{code}");
    tql_ok(
        owner,
        &[
            "role",
            "add",
            "--code",
            &role,
            "--name",
            &role,
            "--key",
            &format!("r-{code}"),
        ],
    );
    for (index, resource) in permissions.iter().enumerate() {
        tql_ok(
            owner,
            &[
                "permission",
                "set",
                "--role",
                &role,
                "--resource",
                resource,
                "--key",
                &format!("p-{code}-{index}"),
            ],
        );
    }
    tql_ok(
        owner,
        &[
            "actor",
            "add",
            "--code",
            code,
            "--kind",
            "person",
            "--key",
            &format!("a-{code}"),
        ],
    );
    tql_ok(
        owner,
        &[
            "role",
            "grant",
            "--actor",
            code,
            "--role",
            &role,
            "--key",
            &format!("g-{code}"),
        ],
    );
    let mut service = Service::start(db);
    service.credential = db.credential(code).await;
    service
}

/// IMP-013: a previewed batch cancelled through `tql`; apply is refused, saying so; nothing was written.
#[tokio::test]
async fn imp_013_a_batch_is_cancelled_before_apply() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let (batch, _) = mapped(
        &service,
        &fixture("parties-clean.csv"),
        "parties",
        &["--proposed", "--fixed", "roles:customer"],
    );
    tql_ok(&service, &["import", "preview", "--batch", &batch]);
    let cancelled = tql_ok(
        &service,
        &["import", "cancel", "--batch", &batch, "--key", "c-1"],
    );
    assert_eq!(
        json!([cancelled["state"], cancelled["was"]]),
        json!(["cancelled", "previewed"])
    );
    let (code, said) = tql(&service, &["import", "apply", "--batch", &batch]);
    assert_eq!(code, 4, "{said}");
    assert!(said.to_string().contains("cancelled"), "{said}");
    assert_eq!(count(&db, "select count(*) from kernel.party").await, 0);
    assert_eq!(
        tql_ok(&service, &["import", "list"])["batches"][0]["state"],
        "cancelled"
    );
    db.drop().await;
}

/// IMP-010: a person who may bring a file in and add parties, not items: every row of an items file fails, forbidden,
/// counted; nothing written. A person who may not apply is refused before any row is run.
#[tokio::test]
async fn imp_010_an_import_cannot_exceed_its_person() {
    let db = support::fresh().await;
    business(&db).await;
    let owner = service(&db).await;
    let clerk = person_who_may(
        &db,
        &owner,
        "clerk",
        &[
            "command:import.upload",
            "command:import.map",
            "command:import.preview",
            "command:import.apply",
            "command:party.add",
        ],
    )
    .await;
    let (batch, _) = mapped(
        &clerk,
        &fixture("items-shoes.csv"),
        "items",
        &[
            "--proposed",
            "--columns",
            "7:attribute.size;8:attribute.colour",
        ],
    );
    let preview = tql_ok(&clerk, &["import", "preview", "--batch", &batch]);
    assert_eq!(preview["counts"], json!({"forbidden": 12}));
    let applied = tql_ok(&clerk, &["import", "apply", "--batch", &batch]);
    assert_eq!(
        json!([applied["state"], applied["counts"]]),
        json!(["partly_applied", {"failed": 12}])
    );
    assert!(
        applied["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["code"] == "forbidden"),
        "{applied}"
    );
    assert_eq!(count(&db, "select count(*) from kernel.item").await, 0);
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where command in ('item.add', 'variant.add')"
        )
        .await,
        0
    );
    // who may preview and may not apply: refused before any row is run
    let viewer = person_who_may(
        &db,
        &owner,
        "viewer",
        &[
            "command:import.upload",
            "command:import.map",
            "command:import.preview",
            "command:party.add",
        ],
    )
    .await;
    let (batch, _) = mapped(
        &viewer,
        &fixture("parties-clean.csv"),
        "parties",
        &["--proposed", "--fixed", "roles:customer"],
    );
    tql_ok(&viewer, &["import", "preview", "--batch", &batch]);
    let (code, said) = tql(&viewer, &["import", "apply", "--batch", &batch]);
    assert_eq!(code, 5, "{said}");
    assert_eq!(count(&db, "select count(*) from kernel.party").await, 0);
    db.drop().await;
}

/// IMP-014: two applies of one batch at the same moment, each with its own key: each row recorded once; both answers
/// say the batch is applied, and between them each row is applied once.
#[tokio::test]
async fn imp_014_two_applies_of_one_batch_at_once() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let (batch, _) = mapped(
        &service,
        &fixture("parties-clean.csv"),
        "parties",
        &["--proposed", "--fixed", "roles:customer"],
    );
    tql_ok(&service, &["import", "preview", "--batch", &batch]);
    let answers: Vec<Value> = std::thread::scope(|scope| {
        let runs: Vec<_> = ["at-once-1", "at-once-2"]
            .into_iter()
            .map(|key| {
                let (service, batch) = (&service, &batch);
                scope.spawn(move || {
                    tql_ok(
                        service,
                        &["import", "apply", "--batch", batch, "--key", key],
                    )
                })
            })
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    let number = |answer: &Value, outcome: &str| answer["counts"][outcome].as_i64().unwrap_or(0);
    for answer in &answers {
        assert_eq!(answer["state"], "applied", "{answer}");
        assert_eq!(
            number(answer, "applied") + number(answer, "done"),
            40,
            "{answer}"
        );
    }
    assert_eq!(
        number(&answers[0], "applied") + number(&answers[1], "applied"),
        40,
        "each row applied once, between them: {answers:?}"
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where command = 'party.add'"
        )
        .await,
        40
    );
    assert_eq!(count(&db, "select count(*) from kernel.party").await, 40);
    assert_eq!(
        count(
            &db,
            "select count(*) from control.import_row where outcome = 'applied' and event_id is not null"
        )
        .await,
        40
    );
    db.drop().await;
}

/// A row held for approval, approved by another person, then the batch applied again: the batch is applied, and the
/// held row is done, by the approval's event.
#[tokio::test]
async fn a_held_row_approved_then_the_batch_applied_again() {
    let db = support::fresh().await;
    business(&db).await;
    let owner = service(&db).await;
    tql_ok(
        &owner,
        &[
            "party",
            "add",
            "--code",
            "C-9001",
            "--kind",
            "person",
            "--name",
            "Held Already",
            "--roles",
            "customer",
            "--phone",
            "+65 9000 0001",
            "--key",
            "held",
        ],
    );
    tql_ok(
        &owner,
        &[
            "rule",
            "set",
            "--code",
            "party.phone-change",
            "--applies-to",
            "command:party.update",
            "--effect",
            "approval",
            "--condition",
            "changed.any(f, f.name == \"phone\")",
            "--roles",
            "manager",
            "--key",
            "rule-phone",
        ],
    );
    for (words, key) in [
        ("actor add --code mgr --kind person", "a-mgr"),
        (
            "role grant --actor mgr --role manager --units ROOT",
            "g-mgr",
        ),
    ] {
        let mut arguments: Vec<&str> = words.split(' ').collect();
        arguments.extend(["--key", key]);
        tql_ok(&owner, &arguments);
    }
    let mut manager = Service::start(&db);
    manager.credential = db.credential("mgr").await;
    let path = file(
        "approved",
        "code,name,kind,phone\nC-9001,Terence Yeo,person,+65 8000 0039\nC-0001,Aisha Rahman,person,+65 8000 0001\n",
    );
    let (batch, _) = mapped(
        &manager,
        &path,
        "parties",
        &[
            "--proposed",
            "--fixed",
            "roles:customer",
            "--on-duplicate",
            "update",
        ],
    );
    tql_ok(&manager, &["import", "preview", "--batch", &batch]);
    let first = tql_ok(&manager, &["import", "apply", "--batch", &batch]);
    let request = first["rows"][0]["request"].as_str().unwrap().to_string();
    // the owner approves the manager's change
    tql_ok(
        &owner,
        &[
            "approval",
            "approve",
            "--request",
            &request,
            "--key",
            "approve-1",
        ],
    );
    let again = tql_ok(&manager, &["import", "apply", "--batch", &batch]);
    assert_eq!(
        json!([again["state"], again["counts"]]),
        json!(["applied", {"done": 2}])
    );
    let updated = tql_ok(
        &owner,
        &["record", "get", "--type", "party", "--code", "C-9001"],
    );
    assert!(updated.to_string().contains("Terence Yeo"), "{updated}");
    db.drop().await;
}
