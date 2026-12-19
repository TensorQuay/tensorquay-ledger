//! An import's upload through `tql` and the running service (milestone M7, task 6a: cases IMP-001 and IMP-012, and
//! IMP-011 as far as the rows). Written with `tql import upload`, after the reader's and the gate's own tests, which
//! were written first; from `docs/design/m7-shared-services.md`, "Task 6 in detail".

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use sqlx::Row;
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

/// The rows a batch holds, in order.
async fn held(db: &TestDb, batch: &str) -> Vec<(i32, Value)> {
    sqlx::query("select r.row_no, r.cells from control.import_row r where r.batch_code = $1 order by r.row_no")
        .bind(batch)
        .fetch_all(&db.owner)
        .await
        .unwrap()
        .iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect()
}

fn sha512(path: &str) -> String {
    let out = Command::new("sha512sum").arg(path).output().unwrap();
    String::from_utf8_lossy(&out.stdout)[..128].to_string()
}

/// A file of the test's own, in a folder of its own.
fn file(name: &str, text: &[u8]) -> String {
    let folder = std::env::temp_dir().join(format!("ledgerd-import-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{name}.csv"));
    std::fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_string()
}

/// IMP-001: the messy file and the clean one, each uploaded by `tql import upload`: the same forty raw rows, field for
/// field; each batch holds its file's name and SHA-512, never the file. IMP-011 as far as the rows: formula-like text
/// is kept as the text it was.
#[tokio::test]
async fn imp_001_a_messy_file_and_a_clean_one_are_the_same_rows() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let (clean, messy) = (fixture("parties-clean.csv"), fixture("parties-messy.csv"));
    let first = tql_ok(&service, &["import", "upload", &clean, "--kind", "parties"]);
    assert_eq!(
        first,
        json!({"batch": "IMP-000001", "state": "uploaded", "kind": "parties", "file": "parties-clean.csv",
               "digest": sha512(&clean), "columns": 6, "rows": 40, "parts": 1})
    );
    let second = tql_ok(&service, &["import", "upload", &messy, "--kind", "parties"]);
    assert_eq!(
        json!([
            second["batch"],
            second["state"],
            second["rows"],
            second["columns"],
            second["digest"]
        ]),
        json!(["IMP-000002", "uploaded", 40, 6, sha512(&messy)])
    );
    let rows = held(&db, "IMP-000001").await;
    assert_eq!(rows.len(), 40);
    assert_eq!(
        held(&db, "IMP-000002").await,
        rows,
        "the same rows, field for field"
    );
    assert_eq!(
        rows[0],
        (
            1,
            json!([
                "C-0001",
                "Aisha Rahman",
                "person",
                "+65 8000 0001",
                "c0001@example.com",
                "A"
            ])
        )
    );
    assert_eq!(rows[23].1[1], "Harbour Supplies\n(Jurong branch)");
    assert_eq!(
        rows[39].1,
        json!([
            "C-0040",
            "Pasir Ris Pets",
            "organisation",
            "+65 8000 0040",
            "",
            ""
        ])
    );

    // what is kept of each file: its own name and its SHA-512; the header row as it was written
    let listed = tql_ok(&service, &["import", "list"]);
    let batches = listed["batches"].as_array().unwrap();
    assert_eq!(
        batches
            .iter()
            .map(|b| json!([
                b["batch"],
                b["file_name"],
                b["file_digest"],
                b["hash_alg"],
                b["rows_held"],
                b["state"],
                b["uploaded_by"]
            ]))
            .collect::<Vec<_>>(),
        vec![
            json!([
                "IMP-000002",
                "parties-messy.csv",
                sha512(&messy),
                "sha512",
                40,
                "uploaded",
                "owner"
            ]),
            json!([
                "IMP-000001",
                "parties-clean.csv",
                sha512(&clean),
                "sha512",
                40,
                "uploaded",
                "owner"
            ]),
        ]
    );
    let headers: Vec<Value> =
        sqlx::query_scalar("select b.headers from control.import_batch b order by b.code")
            .fetch_all(&db.owner)
            .await
            .unwrap();
    assert_eq!(
        headers,
        vec![
            json!(["code", "name", "kind", "phone", "email", "grade"]),
            json!([
                "Customer no.",
                "Full name",
                "Type",
                "Phone",
                "E-mail",
                "Grade"
            ])
        ]
    );
    // no event holds a cell or a header: only which rows each part carried
    let events: String = sqlx::query_scalar(
        "select coalesce(string_agg(e::text, ' '), '') from kernel.event e where e.command = 'import.upload'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    for cell in ["Aisha", "8000 0001", "example.com", "Full name"] {
        assert!(!events.contains(cell), "an event of an upload holds {cell}");
    }
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where command = 'import.upload'"
        )
        .await,
        2
    );

    // IMP-011, as far as the rows: nothing is made of a value, whatever it begins with
    let tricky = file(
        "tricky",
        b"name,phone,code,when\n=cmd|' /C calc'!A0,+65 8000 0001,00123,1/2\n@SUM(A1),-5,1e5,TRUE\n",
    );
    let third = tql_ok(
        &service,
        &["import", "upload", &tricky, "--kind", "parties"],
    );
    assert_eq!(
        held(&db, third["batch"].as_str().unwrap()).await,
        vec![
            (
                1,
                json!(["=cmd|' /C calc'!A0", "+65 8000 0001", "00123", "1/2"])
            ),
            (2, json!(["@SUM(A1)", "-5", "1e5", "TRUE"])),
        ]
    );

    // a file that cannot be read sends nothing: no batch is made
    let latin = file("latin", b"code,name\nC-1,Ren\xe9\n");
    let (code, said) = tql(&service, &["import", "upload", &latin, "--kind", "parties"]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said["error"]["message"].as_str().unwrap().contains("UTF-8"),
        "{said}"
    );
    // a kind the service does not know is the service's to refuse
    let (code, said) = tql(&service, &["import", "upload", &clean, "--kind", "payroll"]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said["error"]["message"]
            .as_str()
            .unwrap()
            .contains("parties"),
        "{said}"
    );
    assert_eq!(
        count(&db, "select count(*) from control.import_batch").await,
        3
    );
    db.drop().await;
}

/// IMP-012: twenty thousand rows go in parts within the request limit; the batch holds every row once, in order; the
/// upload sent again with its key is all replays.
#[tokio::test]
async fn imp_012_a_large_file_goes_in_parts() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    let mut csv = String::from("code;name;kind;phone;email;grade\r\n");
    for n in 1..=20_000 {
        csv.push_str(&format!(
            "C-{n:05};Party number {n};company;+65 8000 {:04};c{n:05}@example.com;A\r\n",
            n % 10_000
        ));
    }
    let large = file("large", csv.as_bytes());
    let done = tql_ok(
        &service,
        &[
            "import", "upload", &large, "--kind", "parties", "--key", "large-1",
        ],
    );
    let parts = done["parts"].as_i64().unwrap();
    assert!(parts >= 3, "{done}");
    assert_eq!(
        json!([done["batch"], done["state"], done["rows"]]),
        json!(["IMP-000001", "uploaded", 20_000])
    );
    // every row once, in the file's order
    let in_order: bool = sqlx::query_scalar(
        "select count(*) = 20000 and bool_and(r.cells ->> 0 = 'C-' || lpad(r.row_no::text, 5, '0')) \
           from control.import_row r where r.batch_code = 'IMP-000001'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(in_order, "every row once, each under its own number");
    assert_eq!(
        count(&db, "select max(row_no)::bigint from control.import_row").await,
        20_000
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where command = 'import.upload'"
        )
        .await,
        parts
    );
    // each part's event says which rows it carried, and they follow one another
    let carried: Vec<(i64, i64)> = sqlx::query(
        "select (e.inputs -> 'rows' ->> 'first')::bigint, (e.inputs -> 'rows' ->> 'last')::bigint \
           from kernel.event e where e.command = 'import.upload' order by e.seq",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|row| (row.get(0), row.get(1)))
    .collect();
    assert_eq!(carried[0].0, 1);
    assert_eq!(carried[carried.len() - 1].1, 20_000);
    assert!(
        carried.windows(2).all(|pair| pair[1].0 == pair[0].1 + 1),
        "{carried:?}"
    );

    // the upload sent again with its key: every part a replay; no new batch, row or event
    let again = tql_ok(
        &service,
        &[
            "import", "upload", &large, "--kind", "parties", "--key", "large-1",
        ],
    );
    assert_eq!(again, done);
    assert_eq!(
        count(&db, "select count(*) from control.import_batch").await,
        1
    );
    assert_eq!(
        count(&db, "select count(*) from control.import_row").await,
        20_000
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where command = 'import.upload'"
        )
        .await,
        parts
    );
    // the same file under another key is another import
    let other = tql_ok(
        &service,
        &[
            "import", "upload", &large, "--kind", "parties", "--key", "large-2",
        ],
    );
    assert_eq!(other["batch"], "IMP-000002");
    db.drop().await;
}

/// The events in order: (command, the actor's code, the key).
async fn events(db: &TestDb) -> Vec<(String, String, String)> {
    sqlx::query(
        "select e.command, a.code, e.idempotency_key from kernel.event e \
           join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id order by e.seq",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|row| (row.get(0), row.get(1), row.get(2)))
    .collect()
}

/// IMP-002, IMP-003 and IMP-004 through `tql` and the running service: the proposal; a mapping checked against the
/// dictionary; a new field added by `field.add`, its own event, before the mapping that uses it.
#[tokio::test]
async fn imp_002_to_004_a_file_is_mapped_through_tql() {
    let db = support::fresh().await;
    business(&db).await;
    let mut service = service(&db).await;
    let messy = fixture("parties-messy.csv");
    let batch = tql_ok(&service, &["import", "upload", &messy, "--kind", "parties"])["batch"]
        .as_str()
        .unwrap()
        .to_string();

    // IMP-002: the headers, three sample rows and the proposal; an unmatched header is left for the person
    let proposal = tql_ok(&service, &["describe", "import", &batch]);
    assert_eq!(
        proposal["columns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| json!([c["header"], c["proposed"], c["by"]]))
            .collect::<Vec<_>>(),
        vec![
            json!(["Customer no.", "code", "synonym"]),
            json!(["Full name", "name", "synonym"]),
            json!(["Type", "kind", "synonym"]),
            json!(["Phone", "phone", "name"]),
            json!(["E-mail", "email", "name"]),
            json!(["Grade", null, null]),
        ]
    );
    assert_eq!(
        proposal["columns"][1]["samples"],
        json!(["Aisha Rahman", "Bugis Bakery", "Ben Koh"])
    );
    assert_eq!(proposal["missing"], json!(["roles"]));

    // IMP-003: a field that does not exist: exit 4, naming the column and the field; the batch stays Uploaded
    let (code, said) = tql(
        &service,
        &[
            "import",
            "map",
            "--batch",
            &batch,
            "--proposed",
            "--columns",
            "6:grade",
            "--fixed",
            "roles:customer",
        ],
    );
    assert_eq!(code, 4, "{said}");
    let message = said["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("column 6") && message.contains("Grade") && message.contains("grade"),
        "{message}"
    );
    assert_eq!(
        tql_ok(&service, &["import", "list"])["batches"][0]["state"],
        "uploaded"
    );

    // a mapping with a fault and a new field: refused, and the field is not added
    let before = events(&db).await.len();
    let (code, said) = tql(
        &service,
        &[
            "import",
            "map",
            "--batch",
            &batch,
            "--proposed",
            "--columns",
            "6:grade;5:phone",
            "--fixed",
            "roles:customer",
            "--new-field",
            "name=grade,data_type=choice,allowed_values=A|B|C",
            "--key",
            "bad-1",
        ],
    );
    assert_eq!(code, 4, "{said}");
    assert!(
        said["error"]["message"].as_str().unwrap().contains("phone"),
        "{said}"
    );
    assert_eq!(events(&db).await.len(), before, "no field was added");
    // as a preview: the mapping would stand with its field; nothing is written
    let (code, said) = tql(
        &service,
        &[
            "import",
            "map",
            "--batch",
            &batch,
            "--proposed",
            "--columns",
            "6:grade",
            "--fixed",
            "roles:customer",
            "--new-field",
            "name=grade,data_type=choice,allowed_values=A|B|C",
            "--dry-run",
        ],
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(said["result"]["fields_added"], json!(["grade"]));
    assert_eq!(events(&db).await.len(), before);

    // who may not add a field cannot add one through an import: `clerk` may bring master data in, and nothing else
    // (a manager may add fields, by the "fields only" rule of ACC-011)
    tql_ok(
        &service,
        &[
            "role", "add", "--code", "importer", "--name", "Importer", "--key", "r-imp",
        ],
    );
    tql_ok(
        &service,
        &[
            "permission",
            "set",
            "--role",
            "importer",
            "--resource",
            "group:master-data",
            "--key",
            "p-imp",
        ],
    );
    tql_ok(
        &service,
        &[
            "actor", "add", "--code", "clerk", "--kind", "person", "--key", "a-clerk",
        ],
    );
    tql_ok(
        &service,
        &[
            "role", "grant", "--actor", "clerk", "--role", "importer", "--key", "g-clerk",
        ],
    );
    let owner = std::mem::replace(&mut service.credential, db.credential("clerk").await);
    let before = events(&db).await.len();
    let (code, said) = tql(
        &service,
        &[
            "import",
            "map",
            "--batch",
            &batch,
            "--proposed",
            "--columns",
            "6:grade",
            "--fixed",
            "roles:customer",
            "--new-field",
            "name=grade,data_type=choice,allowed_values=A|B|C",
            "--key",
            "clerk-1",
        ],
    );
    assert_eq!(code, 5, "{said}");
    assert_eq!(events(&db).await.len(), before);
    // without the field, the same person's mapping stands: mapping is theirs to do
    let (code, said) = tql(
        &service,
        &[
            "import",
            "map",
            "--batch",
            &batch,
            "--proposed",
            "--fixed",
            "roles:customer",
            "--dry-run",
        ],
    );
    assert_eq!(code, 0, "{said}");
    service.credential = owner;
    assert_eq!(
        tql_ok(&service, &["import", "list"])["batches"][0]["state"],
        "uploaded"
    );

    // IMP-004: the field is added by field.add, its own event, by the person; then the mapping, which uses it
    let mapped = tql_ok(
        &service,
        &[
            "import",
            "map",
            "--batch",
            &batch,
            "--proposed",
            "--columns",
            "6:grade",
            "--fixed",
            "roles:customer",
            "--new-field",
            "name=grade,data_type=choice,allowed_values=A|B|C",
            "--key",
            "map-1",
        ],
    );
    assert_eq!(
        json!([
            mapped["state"],
            mapped["fields_added"],
            mapped["mapping"]["columns"]["6"],
            mapped["mapping"]["fixed"]
        ]),
        json!(["mapped", ["grade"], "grade", {"roles": "customer"}])
    );
    let all = events(&db).await;
    assert_eq!(
        all[all.len() - 2..],
        [
            (
                "field.add".to_string(),
                "owner".to_string(),
                "map-1:field:grade".to_string()
            ),
            (
                "import.map".to_string(),
                "owner".to_string(),
                "map-1".to_string()
            ),
        ]
    );
    let fields = tql_ok(&service, &["field", "list", "--record-type", "party"]);
    let grade = fields["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|field| field["name"] == "grade")
        .unwrap_or_else(|| panic!("{fields}"))
        .clone();
    assert_eq!(
        json!([grade["data_type"], grade["allowed_values"]]),
        json!(["choice", ["A", "B", "C"]])
    );
    assert_eq!(
        tql_ok(&service, &["import", "list"])["batches"][0]["state"],
        "mapped"
    );
    let proposal = tql_ok(&service, &["describe", "import", &batch]);
    assert_eq!(
        proposal["columns"][5]["proposed"], "grade",
        "the field is a target now"
    );
    assert_eq!(proposal["mapping"], mapped["mapping"]);

    // sent again with its key: every step is a replay
    let before = events(&db).await.len();
    let (code, again) = tql(
        &service,
        &[
            "import",
            "map",
            "--batch",
            &batch,
            "--proposed",
            "--columns",
            "6:grade",
            "--fixed",
            "roles:customer",
            "--new-field",
            "name=grade,data_type=choice,allowed_values=A|B|C",
            "--key",
            "map-1",
        ],
    );
    assert_eq!(code, 0, "{again}");
    assert_eq!(again["replayed"], true, "{again}");
    assert_eq!(again["result"], mapped);
    assert_eq!(events(&db).await.len(), before);
    db.drop().await;
}

// ---- M7, task 6c: the preview through `tql` and the running service (IMP-005). Written before the code.

/// The dups file of section 5 with row 7's kind changed to one its field does not take.
fn dups_with_a_wrong_kind() -> String {
    let text = std::fs::read_to_string(fixture("parties-dups.csv")).unwrap();
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    assert!(
        lines[7].starts_with("C-0007,") && lines[7].contains(",person,"),
        "{}",
        lines[7]
    );
    lines[7] = lines[7].replacen(",person,", ",company,", 1);
    file("dups-company", (lines.join("\n") + "\n").as_bytes())
}

/// IMP-005: the dups file, mapped, previewed through `tql`: per row, would be done; invalid, naming the column;
/// duplicate of row n; duplicate of the record. Nothing is written but the preview's own mark: no party exists yet.
#[tokio::test]
async fn imp_005_a_file_is_previewed_through_tql() {
    let db = support::fresh().await;
    business(&db).await;
    let mut service = service(&db).await;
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
    let path = dups_with_a_wrong_kind();
    let batch = tql_ok(&service, &["import", "upload", &path, "--kind", "parties"])["batch"]
        .as_str()
        .unwrap()
        .to_string();
    let mapped = tql_ok(
        &service,
        &[
            "import",
            "map",
            "--batch",
            &batch,
            "--proposed",
            "--fixed",
            "roles:customer",
            "--key",
            "map-1",
        ],
    );
    let parties = "select count(*) from kernel.party";
    let marks = "select count(*) from kernel.event where command = 'import.preview'";
    let others = "select count(*) from kernel.event where command <> 'import.preview'";
    let written = count(&db, others).await;

    // as a dry run first: the same answer, and the batch is not marked
    let (code, said) = tql(
        &service,
        &["import", "preview", "--batch", &batch, "--dry-run"],
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(said["type"], "preview", "{said}");
    assert_eq!(said["result"]["state"], "mapped");
    assert_eq!(count(&db, marks).await, 0);
    // the service's own answer to a page asked as a dry run is a preview too, not a commit
    let (code, said) = tql(
        &service,
        &[
            "import",
            "preview",
            "--batch",
            &batch,
            "--after",
            "30",
            "--limit",
            "15",
            "--dry-run",
        ],
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        json!([
            said["type"],
            said["result"]["through"],
            said["result"]["state"]
        ]),
        json!(["preview", 40, "mapped"])
    );
    assert_eq!(count(&db, marks).await, 0);

    // the preview: the counts, and the rows that would not be done
    let preview = tql_ok(
        &service,
        &["import", "preview", "--batch", &batch, "--key", "pv-1"],
    );
    assert_eq!(
        json!([
            preview["batch"],
            preview["kind"],
            preview["state"],
            preview["mapping_digest"],
            preview["total_rows"],
            preview["note"]
        ]),
        json!([
            batch,
            "parties",
            "previewed",
            mapped["mapping_digest"],
            40,
            null
        ])
    );
    assert_eq!(
        preview["counts"],
        json!({"would_be_done": 34, "invalid": 1, "duplicate_of_row": 3, "duplicate_of_record": 2})
    );
    let rows = preview["rows"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| row["row"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        vec![7, 11, 22, 33, 39, 40]
    );
    assert_eq!(
        json!([
            rows[0]["outcome"],
            rows[0]["column"],
            rows[0]["header"],
            rows[0]["field"]
        ]),
        json!(["invalid", 3, "kind", "kind"])
    );
    assert!(
        rows[0]["reason"].as_str().unwrap().contains("company"),
        "{}",
        rows[0]
    );
    assert_eq!(
        rows[1],
        json!({"row": 11, "outcome": "duplicate_of_row", "of": 1})
    );
    assert_eq!(
        rows[4],
        json!({"row": 39, "outcome": "duplicate_of_record", "of": "C-9001"})
    );
    // nothing was written but the mark: no party but the two held before
    assert_eq!(count(&db, parties).await, 2);
    assert_eq!(count(&db, others).await, written);
    assert_eq!(count(&db, marks).await, 1);

    // the command itself, a page at a time: three pages of 15 mark the batch at the last only
    tql_ok(
        &service,
        &[
            "import",
            "map",
            "--batch",
            &batch,
            "--proposed",
            "--fixed",
            "roles:customer",
            "--columns",
            "5:-",
            "--key",
            "map-2",
        ],
    );
    let written = count(&db, others).await;
    for (after, more) in [("0", true), ("15", true)] {
        let page = tql_ok(
            &service,
            &[
                "import",
                "preview",
                "--batch",
                &batch,
                "--after",
                after,
                "--limit",
                "15",
                "--key",
                &format!("page-{after}"),
            ],
        );
        assert_eq!(
            json!([page["more"], page["state"]]),
            json!([more, "mapped"]),
            "{page}"
        );
        assert_eq!(
            count(&db, marks).await,
            1,
            "a page before the last marks nothing"
        );
    }
    let last = tql_ok(
        &service,
        &[
            "import", "preview", "--batch", &batch, "--after", "30", "--limit", "15", "--key",
            "page-30",
        ],
    );
    assert_eq!(
        json!([last["from"], last["through"], last["more"], last["state"]]),
        json!([31, 40, false, "previewed"])
    );
    assert_eq!(count(&db, marks).await, 2);
    assert_eq!(count(&db, others).await, written);
    // the last page sent again with its key: the mark is a replay, and the answer says so
    let (code, again) = tql(
        &service,
        &[
            "import", "preview", "--batch", &batch, "--after", "30", "--limit", "15", "--key",
            "page-30",
        ],
    );
    assert_eq!(code, 0, "{again}");
    assert_eq!(
        json!([
            again["replayed"],
            again["idempotency_key"],
            again["result"]["state"]
        ]),
        json!([true, "page-30", "previewed"])
    );
    assert_eq!(count(&db, marks).await, 2);

    // the reasons of a parties file are personal: given to who holds the class, and the read is logged
    let logged = "select count(*) from control.access_log where what = 'read-personal' and subject like 'import %'";
    let read = count(&db, logged).await;
    assert!(read >= 2, "the owner's previews were logged: {read}");
    for (word, key) in [
        ("role add --code importer --name Importer", "r-imp"),
        (
            "permission set --role importer --resource group:master-data",
            "p-imp",
        ),
        ("actor add --code clerk --kind person", "a-clerk"),
        ("role grant --actor clerk --role importer", "g-clerk"),
    ] {
        let mut arguments: Vec<&str> = word.split(' ').collect();
        arguments.extend(["--key", key]);
        tql_ok(&service, &arguments);
    }
    service.credential = db.credential("clerk").await;
    let clerk = tql_ok(
        &service,
        &["import", "preview", "--batch", &batch, "--key", "pv-clerk"],
    );
    let invalid = &clerk["rows"][0];
    assert_eq!(
        json!([
            invalid["row"],
            invalid["outcome"],
            invalid["column"],
            invalid["field"],
            invalid["reason"]
        ]),
        json!([7, "invalid", 3, "kind", null])
    );
    assert!(
        clerk["note"].as_str().unwrap().contains("personal"),
        "{clerk}"
    );
    assert!(!clerk.to_string().contains("company"), "{clerk}");
    assert_eq!(count(&db, logged).await, read, "nothing personal was read");
    db.drop().await;
}

/// IMP-005 for items, through `tql` and the running service: each row's command is run as a dry run, as the caller.
/// A row whose command is refused says so, with the command's own code and rule; a variant of an earlier row's item
/// is checked as that item with this variant alone.
#[tokio::test]
async fn imp_005_an_items_file_is_previewed_through_tql() {
    let db = support::fresh().await;
    business(&db).await;
    let service = service(&db).await;
    // row 1's barcode is already used, by a variant of another item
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
    let shoes = fixture("items-shoes.csv");
    let batch = tql_ok(&service, &["import", "upload", &shoes, "--kind", "items"])["batch"]
        .as_str()
        .unwrap()
        .to_string();
    tql_ok(
        &service,
        &[
            "import",
            "map",
            "--batch",
            &batch,
            "--proposed",
            "--columns",
            "7:attribute.size;8:attribute.colour",
            "--key",
            "map-shoes",
        ],
    );
    let items = "select count(*) from kernel.item";
    // one page, the command itself: every row with its outcome
    let page = tql_ok(
        &service,
        &[
            "import", "preview", "--batch", &batch, "--after", "0", "--limit", "12", "--key",
            "pv-shoes",
        ],
    );
    assert_eq!(
        page["counts"],
        json!({"would_be_done": 11, "refused": 1}),
        "{page}"
    );
    let rows = page["rows"].as_array().unwrap();
    assert_eq!(
        json!([
            rows[0]["row"],
            rows[0]["outcome"],
            rows[0]["command"],
            rows[0]["rule"]
        ]),
        json!([1, "refused", "item.add", "record.code-unique"])
    );
    assert!(
        rows[0]["reason"]
            .as_str()
            .unwrap()
            .contains("9550000000001"),
        "{}",
        rows[0]
    );
    assert_eq!(
        rows[1],
        json!({"row": 2, "outcome": "would_be_done", "command": "variant.add", "item_of_row": 1})
    );
    assert_eq!(
        json!([rows[6]["outcome"], rows[6]["command"]]),
        json!(["would_be_done", "item.add"])
    );
    assert_eq!(
        page["note"],
        Value::Null,
        "an items file is no one's personal data"
    );
    assert_eq!(page["state"], "previewed");
    // nothing was added: the one item held before
    assert_eq!(count(&db, items).await, 1);
    db.drop().await;
}
