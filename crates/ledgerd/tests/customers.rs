//! M8 task 6a, design section 19. The running service handles every command, including the
//! preview and apply of imports. Each shop gets a fresh database and the real domain pack.
//! The owner checks the stored record and tries to break the guards separately.

use ledger_api::Reply;
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::cell::Cell;
use std::process::{Command, Output};
use std::time::Duration;

mod support;

fn ledgerd(db: &TestDb, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(args)
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap()
}

struct Shop {
    service: support::Service,
    db: TestDb,
    http: ureq::Agent,
    serial: Cell<u32>,
}

impl Shop {
    async fn open() -> Self {
        let db = support::fresh().await;
        let init = ledgerd(
            &db,
            &["init", "--business", "Example Shop", "--time-zone", "UTC"],
        );
        assert!(
            init.status.success(),
            "{}",
            String::from_utf8_lossy(&init.stderr)
        );
        #[cfg(feature = "mod-customers")]
        {
            let pack = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../packs/domain/customers-1.1.toml"
            );
            let install = ledgerd(&db, &["pack", "install", pack]);
            assert!(
                install.status.success(),
                "{}",
                String::from_utf8_lossy(&install.stderr)
            );
        }
        let mut service = support::Service::start(&db);
        service.credential = db.credential("owner").await;
        let http = ureq::Agent::config_builder()
            .proxy(None)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .into();
        Self {
            service,
            db,
            http,
            serial: Cell::new(0),
        }
    }

    fn post_as(&self, token: &str, command: &str, inputs: Value) -> Reply {
        self.post_to(&self.service.url, token, command, inputs)
    }

    fn post_to(&self, url: &str, token: &str, command: &str, inputs: Value) -> Reply {
        let mut body = json!({"inputs": inputs});
        if command == "party.redact" {
            body["reason"] = json!("erasure requested by customer");
        }
        let key = self.serial.get() + 1;
        self.serial.set(key);
        let mut response = self
            .http
            .post(format!("{url}/v1/commands/{command}"))
            .header("Authorization", format!("Bearer {token}"))
            .header("Idempotency-Key", format!("shop-{key}"))
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .unwrap();
        Reply::from_json(&response.body_mut().read_to_string().unwrap()).unwrap()
    }

    fn ok(&self, command: &str, inputs: Value) -> Value {
        result(
            command,
            self.post_as(&self.service.credential, command, inputs),
        )
    }

    fn read_as(&self, token: &str, path: &str) -> Value {
        let mut response = self
            .http
            .get(format!("{}/v1/reads/{path}", self.service.url))
            .header("Authorization", format!("Bearer {token}"))
            .call()
            .unwrap();
        result(
            path,
            Reply::from_json(&response.body_mut().read_to_string().unwrap()).unwrap(),
        )
    }

    fn read(&self, path: &str) -> Value {
        self.read_as(&self.service.credential, path)
    }

    // An existing party can predate the pack. This also exercises the commands independently of customer.add.
    fn party(&self, code: &str) {
        self.ok(
            "party.add",
            json!({"code":code, "name":"Example customer", "kind":"person", "roles":["customer"]}),
        );
    }

    fn merge(&self, duplicate: &str, survivor: &str) {
        self.ok(
            "party.merge",
            json!({"duplicate": duplicate, "survivor": survivor}),
        );
    }
}

fn result(command: &str, reply: Reply) -> Value {
    assert!(reply.is_ok(), "{command} failed: {:?}", reply.error_body());
    reply.result_value().unwrap().clone()
}

/// DEP-003. The kernel still merges and redacts with the other modules wired and no customers schema.
#[cfg(not(feature = "mod-customers"))]
#[tokio::test]
async fn without_the_module() {
    let s = Shop::open().await;
    s.party("C1");
    s.party("C2");
    s.merge("C2", "C1");
    s.ok("party.redact", json!({"code":"C1"}));
    let merged: bool = sqlx::query_scalar(
        "select d.merged_into_id = p.id and p.redacted_at is not null and to_regnamespace('mod_customers') is null \
         from kernel.party d join kernel.party p using (business_id) where d.code = 'C2' and p.code = 'C1'",
    ).fetch_one(&s.db.owner).await.unwrap();
    assert!(merged);
    let record = s.read("record.get?type=party&code=C1");
    assert_eq!(record["record"]["name"], "[redacted]");
    assert_eq!(s.read("audit.verify")["ok"], true);
}

#[cfg(feature = "mod-customers")]
fn refused(reply: Reply, rule: &str) -> String {
    assert_eq!(reply.exit_code(), 2, "{reply:?}");
    let error = reply.error_body().unwrap();
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some(rule),
        "{error:?}"
    );
    error.message.clone()
}

#[cfg(feature = "mod-customers")]
fn consent(channel: &str, status: &str, day: u8) -> Value {
    let mut row = json!({"channel":channel, "status":status, "source":"in-shop form",
                         "at":format!("2026-03-{day:02}T12:00:00Z")});
    if status == "given" {
        row["evidence"] = json!(format!("paper-slip-{channel}-{day}"));
    }
    row
}

#[cfg(feature = "mod-customers")]
fn plan(party: &str, channel: &str, reason: &str) -> Value {
    json!({"party":party, "channel":channel, "reason":reason, "due_on":"2026-03-06"})
}

#[cfg(feature = "mod-customers")]
impl Shop {
    fn refused(&self, command: &str, inputs: Value, rule: &str) -> String {
        refused(
            self.post_as(&self.service.credential, command, inputs),
            rule,
        )
    }

    fn get(&self, party: &str) -> Value {
        self.read(&format!("customer.get?party={party}"))
    }

    fn record(&self, party: &str, channel: &str, status: &str, day: u8) -> Value {
        let mut row = consent(channel, status, day);
        row["party"] = json!(party);
        self.ok("consent.record", row)
    }

    fn tasks(&self) -> Vec<Value> {
        self.read("task.list")["tasks"].as_array().unwrap().clone()
    }

    async fn guarded(&self, sql: &'static str) {
        let error = sqlx::query(sql)
            .execute(&self.db.owner)
            .await
            .expect_err(sql);
        assert_eq!(
            error.as_database_error().and_then(|e| e.code()).as_deref(),
            Some("LG002"),
            "{sql}: {error}"
        );
    }

    async fn closed(&self, contact: &Value, status: &str, command: &str) {
        let row: (String,String,bool,String) = sqlx::query_as(
            "select c.status, t.status, t.closed_event_id = c.closed_event_id, e.command \
             from mod_customers.contact c join control.task t on t.business_id = c.business_id and t.id = c.task_id \
             join kernel.event e on e.business_id = c.business_id and e.id = c.closed_event_id \
             where c.id = $1::uuid",
        ).bind(contact.as_str().unwrap()).fetch_one(&self.db.owner).await.unwrap();
        assert_eq!(row, (status.into(), "closed".into(), true, command.into()));
    }

    async fn events_without(&self, texts: &[&str]) {
        let events: String =
            sqlx::query_scalar("select string_agg(e::text, ' ') from kernel.event e")
                .fetch_one(&self.db.owner)
                .await
                .unwrap();
        for text in texts {
            assert!(!events.contains(text), "personal text reached an event");
        }
        assert_eq!(self.read("audit.verify")["ok"], true);
    }
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn cus_001_consent_then_a_contact() {
    let s = Shop::open().await;
    let added = s.ok(
        "customer.add",
        json!({"code":"C1", "kind":"person", "name":"Example customer",
                     "consent":[consent("sms","given",1)]}),
    );
    assert_eq!(added["party"]["code"], "C1");
    assert_eq!(added["consent"]["sms"]["status"], "given");
    let mut input = plan("C1", "sms", "marketing");
    input["due_on"] = json!("2026-03-02");
    let made = s.ok("contact.plan", input);
    assert_eq!(made["status"], "planned");
    let tasks = s.tasks();
    assert_eq!(tasks.len(), 1);
    let task = &tasks[0];
    assert_eq!(task["kind"], "contact");
    assert_eq!(task["status"], "open");
    assert_eq!(task["id"], made["task"]);
    assert!(made["contact"].is_string());
    assert_eq!(task["subject"]["contact"], made["contact"]);
    assert_eq!(task["subject"]["due_on"], "2026-03-02");
    assert_eq!(task["subject"]["assignee"], "owner");
    let linked: bool = sqlx::query_scalar(
        "select exists (select from kernel.party p join kernel.party_role r \
         on (r.business_id,r.party_id) = (p.business_id,p.id) \
         where p.code='C1' and r.role='customer')",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert!(linked);
    s.events_without(&["Example customer", "paper-slip-sms-1"])
        .await;
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn cus_002_withdrawn_before_done() {
    let s = Shop::open().await;
    s.party("C1");
    s.record("C1", "sms", "given", 1);
    let made = s.ok("contact.plan", plan("C1", "sms", "marketing"));
    s.record("C1", "sms", "withdrawn", 5);
    let stopped = s.ok("contact.done", json!({"contact":made["contact"]}));
    assert_eq!(stopped["status"], "stopped");
    s.closed(&made["contact"], "stopped", "contact.done").await;
    let tasks = s.tasks();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0]["kind"], "flag");
    assert_eq!(tasks[0]["id"], stopped["task"]);
    assert_ne!(stopped["task"], made["task"]);
    assert_eq!(
        tasks[0]["sentence"],
        "consent withdrawn on 2026-03-05; contact not made"
    );
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn cus_003_wrong_channel() {
    let s = Shop::open().await;
    s.party("C1");
    s.record("C1", "email", "given", 1);
    let words = s.refused(
        "contact.plan",
        plan("C1", "sms", "marketing"),
        "contact.needs-consent",
    );
    assert!(words.contains("sms") && words.contains("none"), "{words}");
    assert!(s.tasks().is_empty());
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn cus_004_service_needs_no_consent() {
    let s = Shop::open().await;
    s.party("C1");
    let made = s.ok("contact.plan", plan("C1", "sms", "order_ready"));
    assert_eq!(made["status"], "planned");
    let customer = s.get("C1");
    assert_eq!(customer["contacts"][0]["reason"], "order_ready");
    assert_eq!(customer["contacts"][0]["id"], made["contact"]);
    let reason: String = sqlx::query_scalar("select reason from mod_customers.contact")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    assert_eq!(reason, "order_ready");
    assert_eq!(
        s.ok("contact.done", json!({"contact":made["contact"]}))["status"],
        "done"
    );
    s.closed(&made["contact"], "done", "contact.done").await;
    assert!(s.tasks().is_empty());
}

#[cfg(feature = "mod-customers")]
impl Shop {
    async fn preview(&self, headers: Value, rows: [Value; 2]) -> Value {
        let upload = self.ok("import.upload", json!({
            "kind":"customers", "file_name":"customers.csv", "file_digest":"a".repeat(128),
            "headers":headers, "total_rows":2, "rows":[{"n":1, "cells":rows[0]}, {"n":2, "cells":rows[1]}]
        }));
        let batch = &upload["batch"];
        self.ok("import.map", json!({"batch":batch, "proposed":true}));
        let preview = self.ok("import.preview", json!({"batch":batch}));
        assert_eq!(preview["counts"], json!({"would_be_done":2}), "{preview}");
        let rows = preview["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        for row in rows {
            assert_eq!(row["command"], "customer.add");
        }
        let count: i64 = sqlx::query_scalar("select count(*) from kernel.party")
            .fetch_one(&self.db.owner)
            .await
            .unwrap();
        assert_eq!(count, 0, "a preview creates no parties");
        preview
    }

    async fn apply(&self, preview: &Value) {
        let applied = self.ok("import.apply", json!({"batch":preview["batch"]}));
        assert_eq!(applied["state"], "applied");
        assert_eq!(applied["counts"], json!({"applied":2}));
        let events: i64 = sqlx::query_scalar(
            "select count(*) from kernel.event where command='customer.add' and source->>'kind' = 'import'"
        ).fetch_one(&self.db.owner).await.unwrap();
        assert_eq!(events, 2);
    }
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn cus_005_import_with_no_evidence_column() {
    let s = Shop::open().await;
    let preview = s
        .preview(
            json!(["code", "kind", "name", "marketing email", "SMS opt-in"]),
            [
                json!(["C1", "person", "First customer", "given", "given"]),
                json!(["C2", "person", "Second customer", "withdrawn", "given"]),
            ],
        )
        .await;
    let warnings = preview["warnings"]
        .as_array()
        .expect("a warning for each missing evidence column");
    assert_eq!(warnings.len(), 2);
    for channel in ["email", "sms"] {
        assert!(
            warnings.iter().any(|w| {
                let words = w.to_string().to_lowercase();
                words.contains(channel) && words.contains("evidence") && words.contains("unknown")
            }),
            "{warnings:?}"
        );
    }
    s.apply(&preview).await;
    for code in ["C1", "C2"] {
        let row = s.get(code);
        for channel in ["email", "sms"] {
            let now = &row["consent"][channel];
            assert_eq!(now["status"], "unknown", "{row}");
            assert_eq!(now["history"][0]["source"], "import");
        }
    }
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn import_evidence_must_come_from_the_row() {
    let s = Shop::open().await;
    let upload = s.ok(
        "import.upload",
        json!({
            "kind":"customers", "file_name":"customers.csv", "file_digest":"b".repeat(128),
            "headers":["customer no","type","customer name","marketing email"],
            "total_rows":1, "rows":[{"n":1, "cells":["C1","person","First customer","given"]}]
        }),
    );
    let batch = &upload["batch"];
    let reply = s.post_as(
        &s.service.credential,
        "import.map",
        json!({"batch":batch, "proposed":true, "fixed":{"email.evidence":"one-slip-for-all"}}),
    );
    assert_eq!(reply.exit_code(), 4, "{reply:?}");
    let message = &reply.error_body().unwrap().message;
    assert!(
        message.contains("email.evidence") && message.contains("column"),
        "{message}"
    );
    s.events_without(&["one-slip-for-all"]).await;
    // Remapping without that constant uses the parties aliases and the upload time.
    s.ok("import.map", json!({"batch":batch, "proposed":true}));
    s.ok("import.preview", json!({"batch":batch}));
    let applied = s.ok("import.apply", json!({"batch":batch}));
    assert_eq!(applied["counts"], json!({"applied":1}));
    let recorded: (String, bool) = sqlx::query_as(
        "select c.status, c.at = b.uploaded_at from mod_customers.consent c \
         join control.import_batch b using (business_id) where b.code = $1",
    )
    .bind(batch.as_str().unwrap())
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(recorded, ("unknown".into(), true));
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn import_with_evidence_column() {
    let s = Shop::open().await;
    let preview = s
        .preview(
            json!([
                "code",
                "kind",
                "name",
                "email consent",
                "email evidence",
                "date"
            ]),
            [
                json!([
                    "C1",
                    "person",
                    "First customer",
                    "given",
                    "paper-slip-import",
                    "2026-03-01"
                ]),
                json!([
                    "C2",
                    "person",
                    "Second customer",
                    "given",
                    "   ",
                    "2026-03-02"
                ]),
            ],
        )
        .await;
    let warnings = preview["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1);
    let words = warnings[0].to_string().to_lowercase();
    for word in ["email", "evidence", "unknown"] {
        assert!(words.contains(word), "{words}");
    }
    s.apply(&preview).await;
    let with = s.get("C1");
    let history = &with["consent"]["email"]["history"];
    assert_eq!(with["consent"]["email"]["status"], "given");
    assert_eq!(history[0]["evidence"], "paper-slip-import");
    assert_eq!(history[0]["source"], "import");
    assert!(history[0]["at"].as_str().unwrap().starts_with("2026-03-01"));
    assert_eq!(s.get("C2")["consent"]["email"]["status"], "unknown");
    s.events_without(&["paper-slip-import", "First customer", "Second customer"])
        .await;
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn cus_006_three_changes_three_rows() {
    let s = Shop::open().await;
    s.party("C1");
    for (day, status) in [(1, "given"), (5, "withdrawn"), (9, "given")] {
        s.record("C1", "sms", status, day);
    }
    let customer = s.get("C1");
    let history = customer["consent"]["sms"]["history"].as_array().unwrap();
    assert_eq!(history.len(), 3);
    for (row, (date, status)) in history.iter().zip([
        ("2026-03-01", "given"),
        ("2026-03-05", "withdrawn"),
        ("2026-03-09", "given"),
    ]) {
        assert!(row["at"].as_str().unwrap().starts_with(date), "{row}");
        assert_eq!(row["status"], status);
    }
    s.guarded("update mod_customers.consent set status='unknown' where status='withdrawn'")
        .await;
    s.guarded("update mod_customers.consent set evidence=null where status='given'")
        .await;
    s.guarded("delete from mod_customers.consent where status='withdrawn'")
        .await;
    assert_eq!(s.get("C1"), customer);
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn consent_entered_late_takes_its_place() {
    let s = Shop::open().await;
    s.party("C1");
    s.record("C1", "sms", "withdrawn", 5);
    let late = s.record("C1", "sms", "given", 1);
    assert_eq!(late["now"], "withdrawn");
    let now = &s.get("C1")["consent"]["sms"];
    assert_eq!(now["status"], "withdrawn");
    assert_eq!(now["history"][0]["status"], "given");
    assert_eq!(now["history"][1]["status"], "withdrawn");
    let words = s.refused(
        "contact.plan",
        plan("C1", "sms", "marketing"),
        "contact.needs-consent",
    );
    assert!(words.contains("withdrawn"), "{words}");
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn consent_at_the_same_instant_uses_event_order() {
    let s = Shop::open().await;
    s.party("C1");
    s.record("C1", "email", "given", 1);
    s.record("C1", "email", "withdrawn", 1);
    let book = &s.get("C1")["consent"]["email"];
    assert_eq!(book["status"], "withdrawn");
    assert_eq!(book["history"][0]["status"], "given");
    assert_eq!(book["history"][1]["status"], "withdrawn");
    assert_eq!(book["history"][0]["at"], book["history"][1]["at"]);
    s.refused(
        "contact.plan",
        plan("C1", "email", "marketing"),
        "contact.needs-consent",
    );
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn cus_007_merge_with_a_withdrawal() {
    let s = Shop::open().await;
    for code in ["C1", "C2"] {
        s.party(code);
    }
    // The example, then the opposite date order so "latest wins" cannot pass.
    s.record("C1", "email", "given", 1);
    s.record("C2", "email", "withdrawn", 4);
    s.record("C1", "sms", "given", 9);
    s.record("C2", "sms", "withdrawn", 4);
    let before = s.get("C2");
    s.merge("C2", "C1");
    let survivor = s.get("C1");
    for channel in ["email", "sms"] {
        let current = &survivor["consent"][channel];
        assert_eq!(current["status"], "withdrawn");
        let rows = current["history"].as_array().unwrap();
        let last = rows.last().unwrap();
        assert_eq!(last["source"], "merge");
        assert_eq!(last["status"], "withdrawn");
        let from = &before["consent"][channel]["history"][0]["id"];
        assert!(from.is_string());
        assert_eq!(&last["from_consent_id"], from);
    }
    let written: i64 = sqlx::query_scalar(
        "select count(*) from mod_customers.consent c join kernel.event e on e.id=c.event_id and e.business_id=c.business_id \
         where c.source='merge' and e.command='party.merge' and c.status='withdrawn'"
    ).fetch_one(&s.db.owner).await.unwrap();
    assert_eq!(written, 2);
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn merge_given_and_unknown() {
    let s = Shop::open().await;
    s.party("C1");
    s.party("C2");
    s.record("C1", "email", "unknown", 4);
    s.record("C2", "email", "given", 1);
    s.record("C1", "sms", "given", 1);
    s.record("C2", "sms", "unknown", 4);
    s.merge("C2", "C1");
    let customer = s.get("C1");
    for channel in ["sms", "email"] {
        assert_eq!(customer["consent"][channel]["status"], "given");
    }
    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "select p.code, c.channel, c.source, coalesce(c.evidence, '') from mod_customers.consent c \
         join kernel.party p on p.id=c.party_id and p.business_id=c.business_id \
         where c.source='merge' or coalesce(c.evidence,'')<>'' order by p.code,c.channel",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(
        rows,
        [
            ("C1".into(), "email".into(), "merge".into(), String::new()),
            (
                "C1".into(),
                "sms".into(),
                "in-shop form".into(),
                "paper-slip-sms-1".into()
            ),
            (
                "C2".into(),
                "email".into(),
                "in-shop form".into(),
                "paper-slip-email-1".into()
            )
        ]
    );
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn merge_chain() {
    let s = Shop::open().await;
    for code in ["C1", "C2", "C3"] {
        s.party(code);
    }
    s.record("C1", "sms", "given", 1);
    let made = s.ok("contact.plan", plan("C1", "sms", "marketing"));
    s.merge("C1", "C2");
    s.merge("C2", "C3");
    // The merge stamps the inherited grant at the merge instant. Withdraw afterwards
    // on the same clock, so the withdrawal is a new decision, not a late entry.
    s.ok(
        "consent.record",
        json!({"party":"C3","channel":"sms","status":"withdrawn","source":"shop"}),
    );
    for code in ["C1", "C2"] {
        let customer = s.get(code);
        assert_eq!(customer["party"]["code"], "C3");
        assert_eq!(customer["consent"]["sms"]["status"], "withdrawn");
        let reply = s.post_as(
            &s.service.credential,
            "note.add",
            json!({"party":code,"body":"sample"}),
        );
        assert!(refused(reply, "consent.party-merged").contains("C3"));
    }
    let status: String = sqlx::query_scalar("select status from mod_customers.contact")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    assert_eq!(
        status, "planned",
        "a merge leaves the task in place until completion"
    );
    assert_eq!(
        s.ok("contact.done", json!({"contact":made["contact"]}))["status"],
        "stopped"
    );
    s.closed(&made["contact"], "stopped", "contact.done").await;

    // Since 0062 a public merge flattens the chain. Recreate the older shape
    // in a rolled-back fixture to exercise the module's own recursive lookup.
    let mut tx = s.db.owner.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', business_id::text, true) from kernel.party where code='C1'")
        .execute(&mut *tx)
        .await
        .unwrap();
    let changed = sqlx::query(
        "update kernel.party set merged_into_id=(select id from kernel.party where code='C2')
         where code='C1' and merged_into_id=(select id from kernel.party where code='C3')",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    assert_eq!(changed.rows_affected(), 1);
    let survivor: String = sqlx::query_scalar(
        "select code from kernel.party
         where id=mod_customers.survivor((select id from kernel.party where code='C1'))",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(survivor, "C3");
    tx.rollback().await.unwrap();
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn cus_008_redaction() {
    let s = Shop::open().await;
    s.party("C1");
    s.record("C1", "sms", "given", 1);
    s.ok("note.add", json!({"party":"C1", "body":"sample-note"}));
    let made = s.ok("contact.plan", plan("C1", "sms", "marketing"));
    let retained = "select to_jsonb(c) - 'evidence' from mod_customers.consent c";
    let before: Value = sqlx::query_scalar(retained)
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    assert_eq!(before["status"], "given");
    assert_eq!(before["channel"], "sms");
    assert_eq!(before["source"], "in-shop form");
    assert!(before["at"].is_string());
    let values = "select coalesce(n.body,''), coalesce(c.evidence,'') from mod_customers.note n \
                  join mod_customers.consent c using (business_id,party_id)";
    let personal: (String, String) = sqlx::query_as(values).fetch_one(&s.db.owner).await.unwrap();
    assert_eq!(personal, ("sample-note".into(), "paper-slip-sms-1".into()));
    s.ok("party.redact", json!({"code":"C1"}));
    let blanked: (String, String) = sqlx::query_as(values).fetch_one(&s.db.owner).await.unwrap();
    assert_eq!(blanked, (String::new(), String::new()));
    let after: Value = sqlx::query_scalar(retained)
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    assert_eq!(after, before);
    s.guarded("update mod_customers.consent set evidence=null, status='unknown'")
        .await;
    s.guarded("update mod_customers.consent set evidence='restored'")
        .await;
    s.guarded("delete from mod_customers.consent").await;
    s.closed(&made["contact"], "stopped", "party.redact").await;
    let total: i64 = sqlx::query_scalar("select count(*) from control.task")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    assert_eq!(total, 1);
    assert!(s.tasks().is_empty());
    s.events_without(&["sample-note", "paper-slip-sms-1"]).await;
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn append_only_except_redaction() {
    let s = Shop::open().await;
    s.party("C1");
    s.ok("note.add", json!({"party":"C1","body":"sample-note"}));
    s.guarded("update mod_customers.note set body=null").await;
    s.guarded("update mod_customers.note set body='edited'")
        .await;
    s.guarded("delete from mod_customers.note").await;
    s.ok("party.redact", json!({"code":"C1"}));
    let blank: bool = sqlx::query_scalar("select coalesce(body,'')='' from mod_customers.note")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    assert!(blank);
    s.guarded("update mod_customers.note set body=null, id=uuidv7()")
        .await;
    s.guarded("update mod_customers.note set body='restored'")
        .await;
    s.guarded("delete from mod_customers.note").await;
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn cus_010_the_agent_plans_a_contact() {
    let s = Shop::open().await;
    s.party("C1");
    s.ok("actor.add", json!({"code":"clerk","kind":"person"}));
    s.ok(
        "actor.add",
        json!({"code":"helper","kind":"agent","for":"clerk"}),
    );
    for (actor, role) in [("clerk", "staff"), ("helper", "assistant-agent")] {
        s.ok(
            "role.grant",
            json!({"actor":actor,"role":role,"units":["ROOT"]}),
        );
        s.ok(
            "permission.set",
            json!({"role":role,"resource":"command:contact.plan","scope":"all"}),
        );
    }
    let token = s.db.credential("helper").await;
    s.ok(
        "rule.set",
        json!({"code":"contacts.by-agents", "applies_to":"command:contact.plan",
                           "condition":"actor.kind == \"agent\"", "effect":"refuse"}),
    );
    let input = plan("C1", "sms", "order_ready");
    refused(
        s.post_as(&token, "contact.plan", input.clone()),
        "contacts.by-agents",
    );
    assert!(s.tasks().is_empty());
    s.ok("rule.retire", json!({"code":"contacts.by-agents"}));
    let made = result("contact.plan", s.post_as(&token, "contact.plan", input));
    assert_eq!(made["status"], "planned");
    let tasks = s.tasks();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0]["id"], made["task"]);
    assert_eq!(tasks[0]["subject"]["assignee"], "helper");
    let assignee: String = sqlx::query_scalar(
        "select a.code from mod_customers.contact c join foundation.actor a \
         on a.business_id=c.business_id and a.id=c.assignee_actor_id",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(assignee, "helper");
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn registry_checked_instead_of_consent() {
    let s = Shop::open().await;
    s.party("C1");
    // Plan for today, so the check is the same age at planning and on the due date.
    let (today, recent, boundary, old): (String, String, String, String) = sqlx::query_as(
        "select d::text, (d-10)::text, (d-21)::text, (d-22)::text from \
         (select (now() at time zone time_zone)::date as d from foundation.business) dates",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    let checked = |channel: &str, date: &str| {
        json!({"party":"C1","due_on":today,"channel":channel,
                                                    "reason":"marketing","registry_checked_on":date})
    };
    let off = s.refused(
        "contact.plan",
        checked("voice", &recent),
        "contact.registry-off",
    );
    assert!(
        off.contains("set") && (off.contains("long") || off.contains("days")),
        "{off}"
    );
    s.ok(
        "setting.set",
        json!({"code":"customers.registry_valid_days","value":"21"}),
    );
    assert_eq!(
        s.ok("contact.plan", checked("voice", &recent))["status"],
        "planned"
    );
    for input in [
        checked("voice", &old),
        checked("voice", &boundary),
        checked("email", &recent),
    ] {
        let reply = s.post_as(&s.service.credential, "contact.plan", input);
        assert_eq!(reply.exit_code(), 2, "{reply:?}");
    }
    assert_eq!(s.tasks().len(), 1);
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn contact_closed_once() {
    let s = Shop::open().await;
    s.party("C1");
    let made = s.ok("contact.plan", plan("C1", "email", "order_ready"));
    let id = &made["contact"];
    let done = s.ok(
        "contact.done",
        json!({"contact":id,"note":"sample-completion-note"}),
    );
    assert_eq!(done["status"], "done");
    s.closed(id, "done", "contact.done").await;
    assert_eq!(s.get("C1")["notes"][0]["body"], "sample-completion-note");
    s.events_without(&["sample-completion-note"]).await;
    for (command, inputs) in [
        ("contact.done", json!({"contact":id})),
        (
            "contact.cancel",
            json!({"contact":id,"why":"changed plans"}),
        ),
    ] {
        let words = s.refused(command, inputs, "contact.status");
        assert!(words.contains("done"), "{words}");
    }
    assert!(s.tasks().is_empty());
    s.guarded("update mod_customers.contact set status='cancelled'")
        .await;
    s.guarded("delete from mod_customers.contact").await;
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn a_merged_party_is_named_by_its_survivor() {
    let s = Shop::open().await;
    s.party("C1");
    s.party("C2");
    s.merge("C2", "C1");
    let words = s.refused(
        "consent.record",
        json!({"party":"C2","channel":"email",
                                             "status":"withdrawn","source":"phone"}),
        "consent.party-merged",
    );
    assert!(words.contains("C1"), "{words}");
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn notes_are_personal() {
    let s = Shop::open().await;
    s.party("C1");
    s.record("C1", "sms", "given", 1);
    s.ok("note.add", json!({"party":"C1", "body":"sample-note"}));
    let full = s.get("C1");
    assert_eq!(full["notes"][0]["body"], "sample-note");
    assert_eq!(
        full["consent"]["sms"]["history"][0]["evidence"],
        "paper-slip-sms-1"
    );
    s.ok(
        "role.add",
        json!({"code":"reader","name":"Customer records","for_kind":"person"}),
    );
    s.ok(
        "permission.set",
        json!({"role":"reader","resource":"read:customer.get","scope":"all"}),
    );
    s.ok("actor.add", json!({"code":"viewer","kind":"person"}));
    s.ok("role.grant", json!({"actor":"viewer","role":"reader"}));
    let token = s.db.credential("viewer").await;
    let limited = s.read_as(&token, "customer.get?party=C1");
    let notes = limited["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 1);
    assert!(notes[0]["id"].is_string());
    let row = &limited["consent"]["sms"]["history"][0];
    assert_eq!(row["status"], "given");
    assert_eq!(row["has_evidence"], true);
    for text in ["Example customer", "sample-note", "paper-slip-sms-1"] {
        assert!(
            !limited.to_string().contains(text),
            "the restricted reply included personal text"
        );
    }
    let readers: Vec<String> = sqlx::query_scalar(
        "select distinct a.code from control.access_log l join foundation.actor a \
         on (a.business_id,a.id) = (l.business_id,l.actor_id) \
         where l.what='read-personal' and l.subject like '%C1%' and l.field_classes like '%personal%'",
    ).fetch_all(&s.db.owner).await.unwrap();
    assert_eq!(readers, ["owner"]);
    s.events_without(&["sample-note", "paper-slip-sms-1"]).await;
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn pack_held_while_data() {
    let s = Shop::open().await;
    s.party("C1");
    s.record("C1", "email", "given", 1);
    let remove = || {
        let out = ledgerd(&s.db, &["pack", "remove", "customers"]);
        let words = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(4), "{words}");
        words
    };
    let words = remove();
    assert!(
        words.contains("holds") && words.contains("1 consent"),
        "{words}"
    );
    s.ok("note.add", json!({"party":"C1","body":"sample-note"}));
    s.ok("contact.plan", plan("C1", "email", "marketing"));
    let words = remove();
    for expected in ["1 consent", "1 note", "1 contact"] {
        assert!(words.contains(expected), "{words}");
    }
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn contact_cancel_and_guard() {
    let s = Shop::open().await;
    s.party("C1");
    let made = s.ok("contact.plan", plan("C1", "post", "order_ready"));
    s.guarded("update mod_customers.contact set due_on=due_on+1")
        .await;
    s.guarded("update mod_customers.contact set status='cancelled', reason='marketing', closed_event_id=planned_event_id").await;
    let cancelled = s.ok(
        "contact.cancel",
        json!({"contact":made["contact"],"why":"collected in shop"}),
    );
    assert_eq!(cancelled["status"], "cancelled");
    s.closed(&made["contact"], "cancelled", "contact.cancel")
        .await;
    let words = s.refused(
        "contact.done",
        json!({"contact":made["contact"]}),
        "contact.status",
    );
    assert!(words.contains("cancelled"), "{words}");
    assert!(s.tasks().is_empty());
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn invalid_consent_rolls_back_the_party() {
    let s = Shop::open().await;
    let mut invalid = consent("voice", "given", 1);
    invalid["evidence"] = json!("   ");
    s.refused(
        "customer.add",
        json!({"code":"C1","name":"Example customer","kind":"person",
        "consent":[consent("email","given",1),invalid]}),
        "consent.needs-evidence",
    );
    let count: i64 = sqlx::query_scalar("select count(*) from kernel.party where code='C1'")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    assert_eq!(count, 0);
    s.party("C1");
    let mut unknown = consent("unlisted", "given", 2);
    unknown["party"] = json!("C1");
    s.refused("consent.record", unknown, "consent.channel");
    let empty = s.post_as(
        &s.service.credential,
        "note.add",
        json!({"party":"C1","body":"   "}),
    );
    assert_eq!(empty.exit_code(), 4, "{empty:?}");
    s.refused(
        "contact.plan",
        plan("C1", "email", "unlisted"),
        "contact.reason",
    );
    let mut invalid = plan("C1", "sms", "order_ready");
    invalid["assignee"] = json!("missing");
    s.refused("contact.plan", invalid, "contact.assignee");
    assert!(s.tasks().is_empty());
    s.ok("party.redact", json!({"code":"C1"}));
    s.refused(
        "note.add",
        json!({"party":"C1","body":"sample-note"}),
        "consent.party-redacted",
    );
    s.refused(
        "consent.record",
        json!({"party":"C1","channel":"sms","source":"phone","status":"unknown"}),
        "consent.party-redacted",
    );
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn the_pack_defines_channels_reasons_and_protected_tables() {
    let s = Shop::open().await;
    let channels: Vec<(String, bool)> =
        sqlx::query_as("select code,phone from mod_customers.channel order by code")
            .fetch_all(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(
        channels,
        [
            ("email".into(), false),
            ("post".into(), false),
            ("sms".into(), true),
            ("voice".into(), true),
            ("whatsapp".into(), true)
        ]
    );
    let reasons: Vec<(String,bool)> = sqlx::query_as(
        "select code,service from mod_customers.contact_reason where code in ('marketing','order_ready') order by code"
    ).fetch_all(&s.db.owner).await.unwrap();
    assert_eq!(
        reasons,
        [("marketing".into(), false), ("order_ready".into(), true)]
    );
    let tables: Vec<String> = sqlx::query_scalar(
        "select relname::text from pg_class where relnamespace='mod_customers'::regnamespace \
         and relkind='r' and relrowsecurity and not has_table_privilege('ledger_app',oid,'INSERT,UPDATE,DELETE') \
         order by relname"
    ).fetch_all(&s.db.owner).await.unwrap();
    assert_eq!(
        tables,
        ["channel", "consent", "contact", "contact_reason", "note"]
    );
    for (table, column) in [
        ("mod_customers.note", "body"),
        ("mod_customers.consent", "evidence"),
    ] {
        let can_read: bool = sqlx::query_scalar(
            "select has_column_privilege('ledger_app',$1::text,$2::text,'SELECT')",
        )
        .bind(table)
        .bind(column)
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
        assert!(!can_read, "ledger_app can read {column} directly");
    }
    assert!(s.db.foreign_keys_out_of_order().await.is_empty());
}

/// A second process cannot invalidate an in-memory copy of consent in the first one.
#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn another_service_can_withdraw_consent_before_completion() {
    let shop = Shop::open().await;
    let other = support::Service::start(&shop.db);
    shop.party("C1");
    shop.record("C1", "sms", "given", 1);
    let planned = shop.ok("contact.plan", plan("C1", "sms", "marketing"));
    let mut withdrawal = consent("sms", "withdrawn", 5);
    withdrawal["party"] = json!("C1");
    let reply = shop.post_to(
        &other.url,
        &shop.service.credential,
        "consent.record",
        withdrawal,
    );
    assert_eq!(result("consent.record", reply)["now"], "withdrawn");

    let id = &planned["contact"];
    let stopped = shop.ok("contact.done", json!({"contact": id}));
    assert_eq!(stopped["status"], "stopped");
    shop.closed(id, "stopped", "contact.done").await;
    assert_eq!(shop.get("C1")["consent"]["sms"]["status"], "withdrawn");
    shop.refused(
        "contact.plan",
        plan("C1", "sms", "marketing"),
        "contact.needs-consent",
    );
}

/// An unset value already read in the first process must be refreshed after setting.set elsewhere.
#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn another_service_can_set_the_registry_lifetime() {
    let shop = Shop::open().await;
    let other = support::Service::start(&shop.db);
    shop.party("C1");
    let today: String = sqlx::query_scalar(
        "select (now() at time zone time_zone)::date::text from foundation.business",
    )
    .fetch_one(&shop.db.owner)
    .await
    .unwrap();
    let input = json!({
        "party": "C1", "channel": "voice", "reason": "marketing",
        "registry_checked_on": today, "due_on": today
    });
    shop.refused("contact.plan", input.clone(), "contact.registry-off");
    let reply = shop.post_to(
        &other.url,
        &shop.service.credential,
        "setting.set",
        json!({"code": "customers.registry_valid_days", "value": "21"}),
    );
    result("setting.set", reply);
    assert_eq!(shop.ok("contact.plan", input)["status"], "planned");
    assert_eq!(shop.tasks().len(), 1);
}

/// Exercise the policies as the service role. A table may also deny all direct reads, as
/// the kernel does for personal records. Confirm each table is populated before testing it.
#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn customer_rows_are_visible_only_to_their_business() {
    let shop = Shop::open().await;
    shop.party("C1");
    shop.record("C1", "email", "given", 1);
    shop.ok("note.add", json!({"party": "C1", "body": "sample-note"}));
    shop.ok("contact.plan", plan("C1", "email", "marketing"));
    let business: String = sqlx::query_scalar("select id::text from foundation.business")
        .fetch_one(&shop.db.owner)
        .await
        .unwrap();
    for query in [
        "select count(*) from mod_customers.channel",
        "select count(*) from mod_customers.contact_reason",
        "select count(*) from mod_customers.consent",
        "select count(*) from mod_customers.note",
        "select count(*) from mod_customers.contact",
    ] {
        let stored: i64 = sqlx::query_scalar(query)
            .fetch_one(&shop.db.owner)
            .await
            .unwrap();
        assert!(stored > 0, "{query}");
        let mut tx = shop.db.app.begin().await.unwrap();
        sqlx::query("select set_config('ledger.business_id', $1, true)")
            .bind(&business)
            .execute(&mut *tx)
            .await
            .unwrap();
        match sqlx::query_scalar::<_, i64>(query)
            .fetch_one(&mut *tx)
            .await
        {
            Ok(count) => {
                assert_eq!(count, stored, "{query}");
                sqlx::query("select set_config('ledger.business_id', uuidv7()::text, true)")
                    .execute(&mut *tx)
                    .await
                    .unwrap();
                let foreign: i64 = sqlx::query_scalar(query).fetch_one(&mut *tx).await.unwrap();
                assert_eq!(foreign, 0, "{query} leaked another business's rows");
            }
            Err(error) => assert_eq!(
                error.as_database_error().and_then(|e| e.code()).as_deref(),
                Some("42501"),
                "{query}: {error}"
            ),
        }
        tx.rollback().await.unwrap();
    }
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn customer_add_keeps_party_fields_and_existing_roles() {
    let s = Shop::open().await;
    s.ok(
        "field.add",
        json!({"record_type":"party", "name":"membership_ref",
        "data_type":"text", "field_class":"personal"}),
    );
    s.ok("customer.add", json!({
        "code":"C1", "kind":"person", "name":"Example customer", "roles":["supplier"],
        "membership_ref":"private-reference", "phone":"sample-phone", "email":"sample@example.invalid"
    }));
    let record = s.read("record.get?type=party&code=C1");
    assert_eq!(record["record"]["roles"], json!(["customer", "supplier"]));
    assert_eq!(
        record["record"]["fields"]["membership_ref"],
        "private-reference"
    );
    assert_eq!(s.get("C1")["party"]["fields"], record["record"]["fields"]);
    s.events_without(&[
        "Example customer",
        "private-reference",
        "sample-phone",
        "sample@example.invalid",
    ])
    .await;
}

/// The service stays up while a different process adds a channel and a reason to the pack.
#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn pack_upgrade_refreshes_the_running_services_channels_and_reasons() {
    let shop = Shop::open().await;
    shop.party("C1");
    let mut initial = consent("other", "given", 1);
    initial["party"] = json!("C1");
    shop.refused("consent.record", initial.clone(), "consent.channel");
    shop.refused(
        "contact.plan",
        plan("C1", "email", "pickup"),
        "contact.reason",
    );

    let mut pack = include_str!("../../../packs/domain/customers-1.1.toml")
        .replace("version = \"1.1\"", "version = \"1.2\"");
    pack.push_str(
        r#"
[[customers.channels]]
code = "other"
phone = false

[[customers.contact_reasons]]
code = "pickup"
service = true
"#,
    );
    let file = std::env::temp_dir().join(format!("ledger-customers-{}.toml", std::process::id()));
    std::fs::write(&file, pack).unwrap();
    let upgrade = ledgerd(&shop.db, &["pack", "upgrade", file.to_str().unwrap()]);
    std::fs::remove_file(file).unwrap();
    assert!(
        upgrade.status.success(),
        "{}",
        String::from_utf8_lossy(&upgrade.stderr)
    );
    assert_eq!(shop.ok("consent.record", initial)["now"], "given");
    assert_eq!(
        shop.ok("contact.plan", plan("C1", "other", "pickup"))["status"],
        "planned"
    );
    assert_eq!(shop.read("audit.verify")["ok"], true);
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn null_assignee_defaults_to_the_caller() {
    let s = Shop::open().await;
    s.party("C1");
    let mut input = plan("C1", "email", "order_ready");
    input["assignee"] = Value::Null;
    let made = s.ok("contact.plan", input);
    assert_eq!(made["status"], "planned");
    assert_eq!(s.tasks()[0]["subject"]["assignee"], "owner");
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn null_note_finishes_without_a_note() {
    let s = Shop::open().await;
    s.party("C1");
    let made = s.ok("contact.plan", plan("C1", "email", "order_ready"));
    let done = s.ok(
        "contact.done",
        json!({"contact":made["contact"], "note":null}),
    );
    assert_eq!(done["status"], "done");
    assert_eq!(s.get("C1")["notes"], json!([]));
    s.closed(&made["contact"], "done", "contact.done").await;
}

/// Check again at completion even if the original permission was a registry check.
#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn registry_checked_contact_can_finish_and_a_later_withdrawal_stops_it() {
    let s = Shop::open().await;
    s.party("C1");
    let today: String = sqlx::query_scalar(
        "select (now() at time zone time_zone)::date::text from foundation.business",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    s.ok(
        "setting.set",
        json!({"code":"customers.registry_valid_days","value":"21"}),
    );
    let plan = json!({"party":"C1","channel":"voice","reason":"marketing",
                      "registry_checked_on":today, "due_on":today});
    let first = s.ok("contact.plan", plan.clone());
    let done = s.ok("contact.done", json!({"contact":first["contact"]}));
    assert_eq!(done["status"], "done");
    s.closed(&first["contact"], "done", "contact.done").await;
    let second = s.ok("contact.plan", plan);
    s.ok(
        "consent.record",
        json!({"party":"C1","channel":"voice","status":"withdrawn","source":"shop"}),
    );
    let stopped = s.ok("contact.done", json!({"contact":second["contact"]}));
    assert_eq!(stopped["status"], "stopped");
    s.closed(&second["contact"], "stopped", "contact.done")
        .await;
    assert_eq!(s.tasks().len(), 1);
    assert_eq!(s.tasks()[0]["kind"], "flag");
}

#[cfg(feature = "mod-customers")]
impl Shop {
    fn registry_days(&self, days: &str) {
        self.ok(
            "setting.set",
            json!({"code":"customers.registry_valid_days", "value":days}),
        );
    }

    async fn day(&self, offset: i32) -> String {
        sqlx::query_scalar(
            "select ((now() at time zone time_zone)::date + $1::int)::text from foundation.business",
        )
        .bind(offset)
        .fetch_one(&self.db.owner)
        .await
        .unwrap()
    }
}

#[cfg(feature = "mod-customers")]
fn voice_plan(checked: &str, due: &str) -> Value {
    json!({"party":"C1","channel":"voice","reason":"marketing",
           "registry_checked_on":checked,"due_on":due})
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn withdrawn_beats_a_registry_check() {
    let s = Shop::open().await;
    s.party("C1");
    s.record("C1", "voice", "withdrawn", 1);
    let today = s.day(0).await;
    let plan = voice_plan(&today, &today);
    // Even when there is no lifetime, the withdrawal is the reason for refusing.
    for days in [None, Some("21")] {
        if let Some(days) = days {
            s.registry_days(days);
        }
        let message = s.refused("contact.plan", plan.clone(), "contact.needs-consent");
        assert!(
            message.contains("voice") && message.contains("withdrawn"),
            "{message}"
        );
    }
    assert!(s.tasks().is_empty());
    s.record("C1", "voice", "unknown", 2);
    assert_eq!(s.ok("contact.plan", plan)["status"], "planned");
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn registry_check_must_last_until_due_on() {
    let s = Shop::open().await;
    s.party("C1");
    s.registry_days("21");
    let expired = s.refused(
        "contact.plan",
        voice_plan(&s.day(-15).await, &s.day(10).await),
        "contact.registry-expired",
    );
    assert!(expired.contains(&s.day(5).await), "{expired}");
    let checked = s.day(-10).await;
    let last = s.day(10).await;
    let expired = s.refused(
        "contact.plan",
        voice_plan(&checked, &s.day(11).await),
        "contact.registry-expired",
    );
    assert!(expired.contains(&last), "{expired}");
    assert_eq!(
        s.ok("contact.plan", voice_plan(&checked, &last))["status"],
        "planned"
    );
    // If the check is too old already, an earlier appointment cannot revive it.
    let expired = s.refused(
        "contact.plan",
        voice_plan(&s.day(-21).await, &s.day(-1).await),
        "contact.registry-expired",
    );
    assert!(expired.contains(&s.day(-1).await), "{expired}");
    assert_eq!(s.tasks().len(), 1);
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn registry_check_expired_before_done() {
    let s = Shop::open().await;
    s.party("C1");
    s.registry_days("21");
    let checked = s.day(-10).await;
    let today = s.day(0).await;
    let made = s.ok("contact.plan", voice_plan(&checked, &today));
    // Shorten the lifetime through the public command to exercise expiry without a clock override.
    s.registry_days("10");
    let stopped = s.ok("contact.done", json!({"contact":made["contact"]}));
    assert_eq!(stopped["status"], "stopped");
    s.closed(&made["contact"], "stopped", "contact.done").await;
    let tasks = s.tasks();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0]["kind"], "flag");
    assert_eq!(tasks[0]["id"], stopped["task"]);
    assert_eq!(
        tasks[0]["sentence"],
        format!("registry check of {checked} expired on {today}; contact not made")
    );
    s.refused(
        "contact.done",
        json!({"contact":made["contact"]}),
        "contact.status",
    );
    assert_eq!(s.tasks().len(), 1);
    assert_eq!(s.read("audit.verify")["ok"], true);
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn redaction_reaches_merged_duplicates() {
    let s = Shop::open().await;
    for code in ["C1", "C2", "C3"] {
        s.party(code);
    }
    s.record("C1", "sms", "given", 1);
    s.ok(
        "note.add",
        json!({"party":"C1","body":"note before the merge"}),
    );
    let made = s.ok("contact.plan", plan("C1", "sms", "marketing"));
    s.merge("C1", "C2");
    s.merge("C2", "C3");
    let state = "select n.body is null, c.evidence is null, p.redacted_at is not null
                   from kernel.party p join mod_customers.note n
                     on n.business_id=p.business_id and n.party_id=p.id
                   join mod_customers.consent c on c.business_id=n.business_id and c.party_id=n.party_id
                  where p.code='C1'";
    let before: (bool, bool, bool) = sqlx::query_as(state).fetch_one(&s.db.owner).await.unwrap();
    assert_eq!(before, (false, false, false));
    s.ok("party.redact", json!({"code":"C3"}));
    let after: (bool, bool, bool) = sqlx::query_as(state).fetch_one(&s.db.owner).await.unwrap();
    assert_eq!(
        after,
        (true, true, true),
        "the duplicate must be redacted with the survivor"
    );
    s.closed(&made["contact"], "stopped", "party.redact").await;
    assert!(s.tasks().is_empty());
    s.events_without(&["note before the merge", "paper-slip-sms-1"])
        .await;
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn contact_task_closed_only_by_its_commands() {
    let s = Shop::open().await;
    s.party("C1");
    s.record("C1", "sms", "given", 1);
    let made = s.ok("contact.plan", plan("C1", "sms", "marketing"));
    let close = |id: &Value| json!({"task":id, "note":"checked"});
    let message = s.refused("task.close", close(&made["task"]), "contact.task-owned");
    for word in [
        made["contact"].as_str().unwrap(),
        "contact.done",
        "contact.cancel",
    ] {
        assert!(message.contains(word), "{message}");
    }
    assert_eq!(s.tasks()[0]["id"], made["task"]);
    s.record("C1", "sms", "withdrawn", 2);
    let stopped = s.ok("contact.done", json!({"contact":made["contact"]}));
    s.closed(&made["contact"], "stopped", "contact.done").await;
    // The follow-up flag is an ordinary task, which a person may close directly.
    assert_eq!(
        s.ok("task.close", close(&stopped["task"]))["status"],
        "closed"
    );
    assert!(s.tasks().is_empty());
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn consent_at_in_the_future_refused() {
    let s = Shop::open().await;
    s.party("C1");
    s.record("C1", "sms", "withdrawn", 1);
    let at = format!("{}T00:00:00Z", s.day(1).await);
    let mut statement = consent("sms", "given", 2);
    statement["party"] = json!("C1");
    statement["at"] = json!(at);
    let message = s.refused("consent.record", statement, "consent.at-future");
    assert!(message.contains(&at), "{message}");
    let sms = &s.get("C1")["consent"]["sms"];
    assert_eq!(sms["status"], "withdrawn");
    assert_eq!(sms["history"].as_array().unwrap().len(), 1);
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn future_consent_is_refused_on_its_import_row() {
    let s = Shop::open().await;
    let tomorrow = s.day(1).await;
    let upload = s.ok("import.upload", json!({
        "kind":"customers", "file_name":"customers.csv", "file_digest":"a".repeat(128),
        "headers":["code","kind","name","email consent","email evidence","date"], "total_rows":2,
        "rows":[{"n":1,"cells":["C1","person","First customer","given","proof one","2026-03-01"]},
                {"n":2,"cells":["C2","person","Second customer","given","proof two",tomorrow]}]
    }));
    let batch = &upload["batch"];
    s.ok("import.map", json!({"batch":batch, "proposed":true}));
    let preview = s.ok("import.preview", json!({"batch":batch}));
    assert_eq!(
        preview["counts"],
        json!({"would_be_done":1,"refused":1}),
        "{preview}"
    );
    let row = &preview["rows"][1];
    assert_eq!(row["row"], 2);
    assert_eq!(row["outcome"], "refused");
    assert_eq!(row["rule"], "consent.at-future");
    assert!(row["reason"].as_str().unwrap().contains(&tomorrow));
    assert_eq!(s.get("C2")["found"], false);
}

#[cfg(feature = "mod-customers")]
#[tokio::test]
async fn registry_check_uses_the_setting_effective_on_due_on() {
    let s = Shop::open().await;
    s.party("C1");
    s.registry_days("21");
    let today = s.day(0).await;
    let tomorrow = s.day(1).await;
    s.ok(
        "setting.set",
        json!({"code":"customers.registry_valid_days","value":"1","valid_from":tomorrow}),
    );
    let words = s.refused(
        "contact.plan",
        voice_plan(&today, &tomorrow),
        "contact.registry-expired",
    );
    assert!(words.contains(&today), "{words}");
    assert_eq!(
        s.ok("contact.plan", voice_plan(&today, &today))["status"],
        "planned"
    );
}
