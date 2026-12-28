//! The installer's five new sections (milestone M8, task 3; design `m8-shop-track.md`, section 20). Written before the
//! code.
//!
//! Each section is a command the installer runs as a step of its pack:
//!   `doctype.define` (numbering: a document type's whole definition: prefix, the status it starts in, its moves),
//!   `linkkind.define`, `taxcode.define`, `template.define`, `setting.define`; and each its retiring command
//!   (`doctype.retire`, `linkkind.retire`, `taxcode.retire`, `template.retire`, `setting.retire`), refused while the
//!   business uses the object. The business's own: `setting.set`, and the reads `setting.get`, `setting.list` and
//!   `document.render`. `account.add` gains `values_stock` and `cost_account` (task 2b's flag).

use ledger_api::{CommandRequest, Reply, Source};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Map, Value, json};
use sqlx::Row;

const PACK: &str = "ref-sections@1.0";
const PACK_1_1: &str = "ref-sections@1.1";

fn request(inputs: Value, source: Option<&str>) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: source.map(|reference| Source {
            kind: "pack".into(),
            reference: reference.into(),
        }),
        state_token: None,
    }
}

async fn ran(g: &Gate, command: &str, inputs: Value, key: &str) -> Reply {
    g.run(command, &request(inputs, None), Some(key), false)
        .await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = ran(g, command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn read(g: &Gate, name: &str, inputs: Value) -> Reply {
    let inputs: Map<String, Value> = inputs.as_object().cloned().unwrap_or_default();
    g.read_as(&Principal::built_in("owner"), name, &inputs)
        .await
}

/// The rule a refusal names, or its code when it names none.
fn refusal(reply: &Reply) -> String {
    let body = reply
        .error_body()
        .unwrap_or_else(|| panic!("expected a refusal: {reply:?}"));
    body.rule
        .as_ref()
        .map(|rule| rule.id.clone())
        .unwrap_or_else(|| format!("{:?}", body.code))
}

fn words(reply: &Reply) -> String {
    reply
        .error_body()
        .map(|body| body.message.clone())
        .unwrap_or_default()
}

/// A command of the installer, as a step of the pack at `pack` (`code@version`).
async fn step(installer: &Gate, pack: &str, command: &str, inputs: Value, key: &str) -> Reply {
    installer
        .run_as(
            &Principal::built_in("installer"),
            command,
            &request(inputs, Some(pack)),
            Some(&format!("pack:{pack}:{key}")),
            false,
        )
        .await
}

async fn step_ok(installer: &Gate, pack: &str, command: &str, inputs: Value, key: &str) -> Value {
    let reply = step(installer, pack, command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// A business with its owner, the pack begun; the service's gate and the installer's.
async fn shop(db: &TestDb) -> (Gate, Gate, String) {
    let id: String = sqlx::query(
        "insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore') returning id::text",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    sqlx::query("insert into foundation.actor (business_id, code, kind) values ($1::uuid, 'owner', 'person')")
        .bind(&id)
        .execute(&db.owner)
        .await
        .unwrap();
    let g = Gate::open(db.app.clone()).await.unwrap();
    let installer = Gate::open_as_installer(db.owner.clone()).await.unwrap();
    begin(&installer, PACK).await;
    (g, installer, id)
}

/// The pack finished at 1.0, and its upgrade to 1.1 begun.
async fn upgrade(installer: &Gate) {
    step_ok(
        installer,
        PACK,
        "pack.finish",
        json!({"code": "ref-sections"}),
        "finish",
    )
    .await;
    begin(installer, PACK_1_1).await;
}

async fn begin(installer: &Gate, pack: &str) {
    let (code, version) = pack.split_once('@').unwrap();
    step_ok(
        installer,
        pack,
        "pack.begin",
        json!({"code": code, "kind": "domain", "version": version, "digest": "0".repeat(128)}),
        "begin",
    )
    .await;
}

/// A document of a type, made as the kernel's `record_*` functions will make one (task 5): in one event, by the
/// kernel's own `make_document`. Its number.
async fn document(
    db: &TestDb,
    business: &str,
    doc_type: &str,
    total_minor: i64,
    day: &str,
    key: &str,
) -> String {
    document_with(db, business, doc_type, total_minor, day, key, None).await
}

/// The same, its one line (`Shoe 38`, one at the total) carrying a tax code. A document with a total is written with
/// its lines in its own event, as the kernel requires (`document_has_lines`).
async fn document_with(
    db: &TestDb,
    business: &str,
    doc_type: &str,
    total_minor: i64,
    day: &str,
    key: &str,
    tax_code: Option<&str>,
) -> String {
    let mut tx = db.owner.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true)")
        .bind(business)
        .execute(&mut *tx)
        .await
        .unwrap();
    let tax_minor = total_minor * 9 / 109;
    let (id, number): (String, String) =
        sqlx::query_as("select d.id::text, d.number from kernel.make_document($1) d")
            .bind(
                json!({"doc_type": doc_type, "effective_at": format!("{day}T10:00:00+08:00"),
                 "total_minor": total_minor, "tax_minor": tax_minor, "currency": "SGD"}),
            )
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    sqlx::query("select kernel.write_document_lines($1::uuid, $2)")
        .bind(&id)
        .bind(
            json!([{"description": "Shoe 38", "quantity": "1", "unit_price_minor": total_minor,
                      "total_minor": total_minor, "tax_minor": tax_minor, "tax_code": tax_code}]),
        )
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("select kernel.append_event($1)")
        .bind(json!({"command": "test.document", "inputs": {}, "result": {"number": number}, "actor": "owner",
                     "idempotency_key": key, "correlation_id": format!("c-{key}")}))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    number
}

/// The stock receipt as a pack defines it.
fn receipt_type(prefix: &str) -> Value {
    json!({"doc_type": "stock_receipt", "prefix": prefix, "first": "posted",
           "moves": [{"from": "posted", "to": "reversed", "by_kernel": true}]})
}

// ---------------------------------------------------------------- numbering

/// 20.2.1: the entry is the type's whole definition. Its prefix numbers the first document; its moves are the type's.
#[tokio::test]
async fn numbering_section_installs_a_type() {
    let db = TestDb::fresh().await;
    let (_g, installer, b) = shop(&db).await;
    step_ok(
        &installer,
        PACK,
        "doctype.define",
        receipt_type("GR-"),
        "doc_type:stock_receipt",
    )
    .await;
    let moves: Vec<(String, String, bool)> = sqlx::query_as(
        "select from_status, to_status, by_kernel from kernel.workflow_move \
          where business_id = $1::uuid and doc_type = 'stock_receipt'",
    )
    .bind(&b)
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(moves, [("posted".into(), "reversed".into(), true)]);
    assert_eq!(
        document(&db, &b, "stock_receipt", 1000, "2083-01-05", "d1").await,
        "GR-000001"
    );
}

/// 20.2.1 and answer 2: an upgrade that changes the prefix leaves the counter where it was. A number is stored whole
/// when it is given, so the three documents before keep theirs.
#[tokio::test]
async fn numbering_upgrade_keeps_the_counter() {
    let db = TestDb::fresh().await;
    let (_g, installer, b) = shop(&db).await;
    step_ok(
        &installer,
        PACK,
        "doctype.define",
        receipt_type("GR-"),
        "doc_type:stock_receipt",
    )
    .await;
    let mut before = Vec::new();
    for n in 1..=3 {
        before.push(
            document(
                &db,
                &b,
                "stock_receipt",
                1000,
                "2083-01-05",
                &format!("d{n}"),
            )
            .await,
        );
    }
    upgrade(&installer).await;
    step_ok(
        &installer,
        PACK_1_1,
        "doctype.define",
        receipt_type("RCV-"),
        "doc_type:stock_receipt",
    )
    .await;
    assert_eq!(
        document(&db, &b, "stock_receipt", 1000, "2083-01-06", "d4").await,
        "RCV-000004",
        "the counter goes on, with the new prefix"
    );
    let numbers: Vec<String> = sqlx::query_scalar(
        "select number from kernel.document where business_id = $1::uuid and doc_type = 'stock_receipt' \
          order by number",
    )
    .bind(&b)
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        numbers,
        ["GR-000001", "GR-000002", "GR-000003", "RCV-000004"]
    );
    assert_eq!(before, ["GR-000001", "GR-000002", "GR-000003"]);
}

/// Removal: refused while a document of the type exists, naming the type and how many.
#[tokio::test]
async fn numbering_removal_refused_while_used() {
    let db = TestDb::fresh().await;
    let (_g, installer, b) = shop(&db).await;
    step_ok(
        &installer,
        PACK,
        "doctype.define",
        receipt_type("GR-"),
        "doc_type:stock_receipt",
    )
    .await;
    document(&db, &b, "stock_receipt", 1000, "2083-01-05", "d1").await;
    document(&db, &b, "stock_receipt", 1000, "2083-01-05", "d2").await;
    let refused = step(
        &installer,
        PACK,
        "doctype.retire",
        json!({"doc_type": "stock_receipt"}),
        "remove:doc_type:stock_receipt",
    )
    .await;
    assert!(
        words(&refused).contains("stock_receipt") && words(&refused).contains('2'),
        "{refused:?}"
    );
}

/// The core's type is the core's: a pack can't define it.
#[tokio::test]
async fn a_pack_cannot_define_a_core_type() {
    let db = TestDb::fresh().await;
    let (_g, installer, _b) = shop(&db).await;
    let refused = step(
        &installer,
        PACK,
        "doctype.define",
        json!({"doc_type": "journal", "prefix": "JX-", "first": "posted"}),
        "doc_type:journal",
    )
    .await;
    assert_eq!(refusal(&refused), "doctype.core", "{refused:?}");
}

// ---------------------------------------------------------------- link kinds

/// A return of `of`, linked to it in its own event, as a module's `record_*` function will link it (a link starts at
/// a document of the current event). Whether the kernel let it commit.
async fn returned(db: &TestDb, business: &str, of: &str, key: &str) -> bool {
    let mut tx = db.owner.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true)")
        .bind(business)
        .execute(&mut *tx)
        .await
        .unwrap();
    let id: String = sqlx::query_scalar("select d.id::text from kernel.make_document($1) d")
        .bind(json!({"doc_type": "stock_return", "effective_at": "2083-01-06T10:00:00+08:00"}))
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    let linked = sqlx::query(
        "select kernel.link_documents($1::uuid, \
           (select id from kernel.document where business_id = $2::uuid and number = $3), 'return_of')",
    )
    .bind(&id)
    .bind(business)
    .bind(of)
    .execute(&mut *tx)
    .await;
    if linked.is_err() {
        return false;
    }
    sqlx::query("select kernel.append_event($1)")
        .bind(
            json!({"command": "test.return", "inputs": {}, "result": {}, "actor": "owner",
                     "idempotency_key": key, "correlation_id": format!("c-{key}")}),
        )
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    true
}

/// 20.2.2: a link of a kind the business doesn't list is refused by the kernel; listed by the section, it is made.
#[tokio::test]
async fn link_kind_section_allows_the_link() {
    let db = TestDb::fresh().await;
    let (_g, installer, b) = shop(&db).await;
    step_ok(
        &installer,
        PACK,
        "doctype.define",
        receipt_type("GR-"),
        "doc_type:stock_receipt",
    )
    .await;
    step_ok(
        &installer,
        PACK,
        "doctype.define",
        json!({"doc_type": "stock_return", "prefix": "RT-", "first": "posted"}),
        "doc_type:stock_return",
    )
    .await;
    let first = document(&db, &b, "stock_receipt", 1000, "2083-01-05", "d1").await;
    assert!(
        !returned(&db, &b, &first, "r1").await,
        "no kind listed: refused"
    );
    step_ok(
        &installer,
        PACK,
        "linkkind.define",
        json!({"kind": "return_of", "from": "stock_return", "to": "stock_receipt"}),
        "link_kind:return_of/stock_return/stock_receipt",
    )
    .await;
    assert!(returned(&db, &b, &first, "r2").await, "listed: made");
}

// ---------------------------------------------------------------- tax codes

/// A GST table, its two rows, and the code `SR` reading it.
async fn gst(installer: &Gate, pack: &str) {
    step_ok(
        installer,
        pack,
        "ratetable.define",
        json!({"code": "gst", "name": "GST", "keys": {"band": "text"}, "values": {"rate": "number"}}),
        "rate_table:gst",
    )
    .await;
    for (from, rate) in [("2023-01-01", "8"), ("2024-01-01", "9")] {
        step_ok(
            installer,
            pack,
            "raterow.set",
            json!({"table": "gst", "keys": {"band": "standard"}, "values": {"rate": rate}, "valid_from": from}),
            &format!("rate_row:gst/band=standard/{from}"),
        )
        .await;
    }
    step_ok(
        installer,
        pack,
        "taxcode.define",
        json!({"code": "SR", "name": "Standard-rated supply", "applies_to": "sale",
               "rate_table": "gst", "rate_keys": {"band": "standard"}, "rate_value": "rate"}),
        "tax_code:SR",
    )
    .await;
}

async fn rate_on(db: &TestDb, business: &str, code: &str, day: &str) -> String {
    let mut tx = db.owner.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(business)
        .execute(&mut *tx)
        .await
        .unwrap();
    // as text, its trailing zeros taken off: 9.0000 is 9
    let rate: String =
        sqlx::query_scalar("select trim_scale(kernel.tax_rate_on($1, $2::date))::text")
            .bind(code)
            .bind(day)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    rate
}

/// 20.2.3: a tax code's rate is read from its table on a date.
#[tokio::test]
async fn tax_code_rate_on_a_date() {
    let db = TestDb::fresh().await;
    let (_g, installer, b) = shop(&db).await;
    gst(&installer, PACK).await;
    assert_eq!(rate_on(&db, &b, "SR", "2023-12-31").await, "8");
    assert_eq!(rate_on(&db, &b, "SR", "2024-01-01").await, "9");
}

/// SGP-010, task 3's part: an upgrade that adds a rate row changes the rate from its date only; a date before keeps
/// its rate, as the rate is never kept on the code.
#[tokio::test]
async fn sgp_010_upgrade_adds_a_rate_row() {
    let db = TestDb::fresh().await;
    let (_g, installer, b) = shop(&db).await;
    gst(&installer, PACK).await;
    upgrade(&installer).await;
    step_ok(
        &installer,
        PACK_1_1,
        "raterow.set",
        json!({"table": "gst", "keys": {"band": "standard"}, "values": {"rate": "10"}, "valid_from": "2083-07-01"}),
        "rate_row:gst/band=standard/2083-07-01",
    )
    .await;
    assert_eq!(
        rate_on(&db, &b, "SR", "2083-06-30").await,
        "9",
        "before its date"
    );
    assert_eq!(
        rate_on(&db, &b, "SR", "2083-07-01").await,
        "10",
        "from its date"
    );
}

/// Removal: refused while a document's line carries the code.
#[tokio::test]
async fn tax_code_removal_refused_while_used() {
    let db = TestDb::fresh().await;
    let (_g, installer, b) = shop(&db).await;
    gst(&installer, PACK).await;
    step_ok(
        &installer,
        PACK,
        "doctype.define",
        receipt_type("GR-"),
        "doc_type:stock_receipt",
    )
    .await;
    document_with(
        &db,
        &b,
        "stock_receipt",
        1090,
        "2083-01-05",
        "d1",
        Some("SR"),
    )
    .await;
    let refused = step(
        &installer,
        PACK,
        "taxcode.retire",
        json!({"code": "SR"}),
        "remove:tax_code:SR",
    )
    .await;
    assert!(words(&refused).contains("SR"), "{refused:?}");
}

// ---------------------------------------------------------------- templates

fn template(code: &str, title: &str, condition: &str, order: i64) -> Value {
    json!({"code": code, "doc_types": ["stock_receipt"], "condition": condition, "order": order, "title": title,
           "header": ["number", "date"], "columns": ["description", "quantity", "line_total"],
           "totals": ["before_tax", "tax_by_rate", "total"], "text": ["Thank you."]})
}

/// 20.2.4: the first template whose condition holds is used: S$999.99 simplified, S$1,000.01 full (SGP-004's shape,
/// with test data). The text form shows the title, the header, the columns and the totals in the template's order.
#[tokio::test]
async fn template_first_whose_condition_holds() {
    let db = TestDb::fresh().await;
    let (g, installer, b) = shop(&db).await;
    step_ok(
        &installer,
        PACK,
        "doctype.define",
        receipt_type("GR-"),
        "doc_type:stock_receipt",
    )
    .await;
    step_ok(
        &installer,
        PACK,
        "template.define",
        template(
            "simplified",
            "Simplified tax invoice",
            "total_with_tax <= 1000.00",
            1,
        ),
        "template:simplified",
    )
    .await;
    step_ok(
        &installer,
        PACK,
        "template.define",
        template("full", "Tax invoice", "total_with_tax > 1000.00", 2),
        "template:full",
    )
    .await;
    let small = document(&db, &b, "stock_receipt", 99_999, "2083-01-05", "d1").await;
    let large = document(&db, &b, "stock_receipt", 100_001, "2083-01-05", "d2").await;
    for (number, title) in [(&small, "Simplified tax invoice"), (&large, "Tax invoice")] {
        let text = rendered(&g, number).await;
        assert!(text.starts_with(title), "{number}: {text}");
    }
}

async fn rendered(g: &Gate, number: &str) -> String {
    let shown = read(
        g,
        "document.render",
        json!({"number": number, "format": "text"}),
    )
    .await;
    assert!(shown.is_ok(), "{number}: {shown:?}");
    shown.result_value().unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string()
}

/// The text form: the title, the header, the columns and the totals, in the template's order, then its text.
#[tokio::test]
async fn document_render_by_template() {
    let db = TestDb::fresh().await;
    let (g, installer, b) = shop(&db).await;
    step_ok(
        &installer,
        PACK,
        "doctype.define",
        receipt_type("GR-"),
        "doc_type:stock_receipt",
    )
    .await;
    step_ok(
        &installer,
        PACK,
        "template.define",
        template("receipt", "Goods received", "true", 1),
        "template:receipt",
    )
    .await;
    let number = document(&db, &b, "stock_receipt", 1090, "2083-01-05", "d1").await;
    let text = rendered(&g, &number).await;
    let at = |what: &str| {
        text.find(what)
            .unwrap_or_else(|| panic!("{what:?} not in {text}"))
    };
    let order = [
        at("Goods received"),
        at(&number),
        at("2083-01-05"),
        at("Shoe 38"),
        at("10.90"),
        at("Thank you."),
    ];
    assert!(
        order.windows(2).all(|w| w[0] < w[1]),
        "out of order: {text}"
    );
}

/// None holds: `template.none`, naming the type.
#[tokio::test]
async fn template_none_holds() {
    let db = TestDb::fresh().await;
    let (g, installer, b) = shop(&db).await;
    step_ok(
        &installer,
        PACK,
        "doctype.define",
        receipt_type("GR-"),
        "doc_type:stock_receipt",
    )
    .await;
    step_ok(
        &installer,
        PACK,
        "template.define",
        template("small-only", "Receipt", "total_with_tax <= 10.00", 1),
        "template:small-only",
    )
    .await;
    let number = document(&db, &b, "stock_receipt", 5000, "2083-01-05", "d1").await;
    let shown = read(
        &g,
        "document.render",
        json!({"number": number, "format": "text"}),
    )
    .await;
    assert_eq!(refusal(&shown), "template.none", "{shown:?}");
    assert!(words(&shown).contains("stock_receipt"), "{shown:?}");
}

// ---------------------------------------------------------------- tax returns

/// The gate refuses a tax return that doesn't hold together, and the database one with a code the business doesn't have; what is right is
/// kept, and goes with an upgrade that leaves it out.
#[tokio::test]
async fn a_tax_return_names_codes_there_are() {
    let db = TestDb::fresh().await;
    let (g, installer, _) = shop(&db).await;
    gst(&installer, PACK).await;
    let definition = |codes: Value, sum: &str| {
        json!({"code": "vat", "name": "Tax return", "tax_name": "VAT", "currency": "SGD", "lines": [
            {"box": "1", "words": "Sold", "side": "sale", "take": "value", "codes": codes},
            {"box": "2", "words": "All", "sum_of": [sum]}]})
    };
    for (codes, sum, said) in [
        (json!(["SR"]), "3", "adds box 3"),
        (json!(["SR", "QQ"]), "1", "QQ is no tax code"),
    ] {
        let given = definition(codes, sum);
        let reply = step(
            &installer,
            PACK,
            "taxreturn.define",
            given,
            "tax_return:vat",
        )
        .await;
        assert!(reply.error_body().is_some(), "{reply:?}");
        assert!(words(&reply).contains(said), "{reply:?}");
    }
    let right = definition(json!(["SR"]), "1");
    step_ok(
        &installer,
        PACK,
        "taxreturn.define",
        right,
        "tax_return:vat",
    )
    .await;
    let kept = async || -> i64 {
        sqlx::query_scalar("select count(*) from control.tax_return where code = 'vat'")
            .fetch_one(&db.owner)
            .await
            .unwrap()
    };
    assert_eq!(kept().await, 1);
    // nobody but the installer changes it
    let reply = ran(&g, "taxreturn.retire", json!({"code": "vat"}), "mine").await;
    assert_eq!(refusal(&reply), "installer.only", "{reply:?}");
    upgrade(&installer).await;
    let gone = json!({"code": "vat"});
    step_ok(
        &installer,
        PACK_1_1,
        "taxreturn.retire",
        gone,
        "remove:tax_return:vat",
    )
    .await;
    assert_eq!(kept().await, 0);
}

// ---------------------------------------------------------------- settings

async fn settings(installer: &Gate) {
    for (entry, key) in [
        (
            json!({"code": "stock.inventory_account", "label": "Stock is valued in", "shape": "account:money",
                   "default": "INVENTORY"}),
            "setting:stock.inventory_account",
        ),
        (
            json!({"code": "gst_rounding", "label": "GST rounding", "shape": "choice:line|invoice",
                   "default": "line", "from_a_date": true}),
            "setting:gst_rounding",
        ),
    ] {
        step_ok(installer, PACK, "setting.define", entry, key).await;
    }
}

/// A value is checked against its setting's shape: an account of another kind, a choice not listed, are refused.
#[tokio::test]
async fn setting_shape_checked() {
    let db = TestDb::fresh().await;
    let (g, installer, _b) = shop(&db).await;
    settings(&installer).await;
    ok(
        &g,
        "account.add",
        json!({"code": "LOC", "name": "Shop", "kind": "quantity"}),
        "a1",
    )
    .await;
    let wrong_kind = ran(
        &g,
        "setting.set",
        json!({"code": "stock.inventory_account", "value": "LOC"}),
        "s1",
    )
    .await;
    assert!(words(&wrong_kind).contains("LOC"), "{wrong_kind:?}");
    let not_listed = ran(
        &g,
        "setting.set",
        json!({"code": "gst_rounding", "value": "nearest", "valid_from": "2099-01-01"}),
        "s2",
    )
    .await;
    assert!(words(&not_listed).contains("nearest"), "{not_listed:?}");
}

/// A setting that changes from a date: `valid_from` is required, never before today; the value on each date is right.
#[tokio::test]
async fn setting_from_a_date_never_backwards() {
    let db = TestDb::fresh().await;
    let (g, installer, _b) = shop(&db).await;
    settings(&installer).await;
    let yesterday = ran(
        &g,
        "setting.set",
        json!({"code": "gst_rounding", "value": "invoice", "valid_from": "2020-01-01"}),
        "s1",
    )
    .await;
    assert!(
        yesterday.error_body().is_some(),
        "never backwards: {yesterday:?}"
    );
    let no_date = ran(
        &g,
        "setting.set",
        json!({"code": "gst_rounding", "value": "invoice"}),
        "s2",
    )
    .await;
    assert!(
        no_date.error_body().is_some(),
        "a date is required: {no_date:?}"
    );
    let tomorrow: String =
        sqlx::query_scalar("select ((now() at time zone 'Asia/Singapore')::date + 1)::text")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    ok(
        &g,
        "setting.set",
        json!({"code": "gst_rounding", "value": "line", "valid_from": tomorrow}),
        "s3",
    )
    .await;
    ok(
        &g,
        "setting.set",
        json!({"code": "gst_rounding", "value": "invoice", "valid_from": "2099-01-01"}),
        "s4",
    )
    .await;
    for (on, value) in [("2098-12-31", "line"), ("2099-01-01", "invoice")] {
        let got = read(&g, "setting.get", json!({"code": "gst_rounding", "on": on})).await;
        assert!(got.is_ok(), "{got:?}");
        assert_eq!(got.result_value().unwrap()["value"], value, "on {on}");
    }
}

/// An upgrade that changes a default leaves the business's own value as it is.
#[tokio::test]
async fn setting_upgrade_keeps_the_business_value() {
    let db = TestDb::fresh().await;
    let (g, installer, _b) = shop(&db).await;
    settings(&installer).await;
    for code in ["INVENTORY", "STOCK"] {
        ok(
            &g,
            "account.add",
            json!({"code": code, "name": code, "kind": "money", "currency": "SGD"}),
            code,
        )
        .await;
    }
    ok(
        &g,
        "setting.set",
        json!({"code": "stock.inventory_account", "value": "STOCK"}),
        "s1",
    )
    .await;
    upgrade(&installer).await;
    step_ok(
        &installer,
        PACK_1_1,
        "setting.define",
        json!({"code": "stock.inventory_account", "label": "Stock is valued in", "shape": "account:money",
               "default": "INVENTORY-2"}),
        "setting:stock.inventory_account",
    )
    .await;
    let got = read(
        &g,
        "setting.get",
        json!({"code": "stock.inventory_account"}),
    )
    .await;
    assert_eq!(got.result_value().unwrap()["value"], "STOCK", "{got:?}");
}

/// Removal: refused while the business has set its own value.
#[tokio::test]
async fn setting_removal_refused_while_set() {
    let db = TestDb::fresh().await;
    let (g, installer, _b) = shop(&db).await;
    settings(&installer).await;
    ok(
        &g,
        "setting.set",
        json!({"code": "gst_rounding", "value": "invoice", "valid_from": "2099-01-01"}),
        "s1",
    )
    .await;
    let refused = step(
        &installer,
        PACK,
        "setting.retire",
        json!({"code": "gst_rounding"}),
        "remove:setting:gst_rounding",
    )
    .await;
    assert!(words(&refused).contains("gst_rounding"), "{refused:?}");
}

/// A day so many days from today, by the business's clock.
async fn day(db: &TestDb, from_today: i32) -> String {
    sqlx::query_scalar("select ((now() at time zone 'Asia/Singapore')::date + $1)::text")
        .bind(from_today)
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

async fn holds(g: &Gate, code: &str, on: &str) -> Value {
    let got = read(g, "setting.get", json!({"code": code, "on": on})).await;
    assert!(got.is_ok(), "{got:?}");
    got.result_value().unwrap().clone()
}

/// A value taken back: the default holds from that day, never backwards; what held before and what is set for later stay.
#[tokio::test]
async fn a_value_is_taken_back_from_a_day_on() {
    let db = TestDb::fresh().await;
    let (g, installer, _b) = shop(&db).await;
    settings(&installer).await;
    ok(
        &g,
        "account.add",
        json!({"code": "STOCK", "name": "Stock", "kind": "money", "currency": "SGD"}),
        "a1",
    )
    .await;
    let none = ran(
        &g,
        "setting.unset",
        json!({"code": "stock.inventory_account"}),
        "u0",
    )
    .await;
    assert_eq!(refusal(&none), "setting.not-set");
    ok(
        &g,
        "setting.set",
        json!({"code": "stock.inventory_account", "value": "STOCK", "valid_from": "2020-01-01"}),
        "s1",
    )
    .await;
    let epoch = listed(&g).await["epoch"].as_i64().unwrap();
    let back = ok(
        &g,
        "setting.unset",
        json!({"code": "stock.inventory_account"}),
        "u1",
    )
    .await;
    assert_eq!(
        (&back["value"], &back["default"]),
        (&json!("INVENTORY"), &json!(true)),
        "{back}"
    );
    assert!(
        listed(&g).await["epoch"].as_i64().unwrap() > epoch,
        "who keeps settings reads them again"
    );
    let (yesterday, today) = (day(&db, -1).await, day(&db, 0).await);
    assert_eq!(
        holds(&g, "stock.inventory_account", &today).await["value"],
        "INVENTORY"
    );
    assert_eq!(
        holds(&g, "stock.inventory_account", &yesterday).await["value"],
        "STOCK",
        "what held is still there to read"
    );
    assert_eq!(
        refusal(
            &ran(
                &g,
                "setting.unset",
                json!({"code": "stock.inventory_account"}),
                "u2"
            )
            .await
        ),
        "setting.not-set"
    );
    // one that changes from a date: its day is required, and never before today
    ok(
        &g,
        "setting.set",
        json!({"code": "gst_rounding", "value": "invoice", "valid_from": today}),
        "s2",
    )
    .await;
    ok(
        &g,
        "setting.set",
        json!({"code": "gst_rounding", "value": "invoice", "valid_from": day(&db, 60).await}),
        "s3",
    )
    .await;
    assert!(
        words(&ran(&g, "setting.unset", json!({"code": "gst_rounding"}), "u3").await)
            .contains("valid_from is required")
    );
    let before = ran(
        &g,
        "setting.unset",
        json!({"code": "gst_rounding", "valid_from": yesterday}),
        "u4",
    )
    .await;
    assert_eq!(refusal(&before), "setting.backdated");
    let back = ok(
        &g,
        "setting.unset",
        json!({"code": "gst_rounding", "valid_from": day(&db, 30).await}),
        "u5",
    )
    .await;
    assert_eq!(back["set_again_from"], json!(day(&db, 60).await), "{back}");
    for (on, value) in [(29, "invoice"), (30, "line"), (59, "line"), (60, "invoice")] {
        assert_eq!(
            holds(&g, "gst_rounding", &day(&db, on).await).await["value"],
            value,
            "in {on} days"
        );
    }
}

/// One without a default has nothing to go back to: the answer says what comes of it. One with a default says nothing of it.
#[tokio::test]
async fn a_value_taken_back_without_a_default_says_so() {
    let db = TestDb::fresh().await;
    let (g, installer, _b) = shop(&db).await;
    settings(&installer).await;
    step_ok(
        &installer,
        PACK,
        "setting.define",
        json!({"code": "sales.sales_account", "label": "Sales go to", "shape": "account:money"}),
        "setting:sales.sales_account",
    )
    .await;
    for (code, account) in [
        ("sales.sales_account", "SALES"),
        ("stock.inventory_account", "STOCK"),
    ] {
        ok(
            &g,
            "account.add",
            json!({"code": account, "name": account, "kind": "money", "currency": "SGD"}),
            account,
        )
        .await;
        ok(
            &g,
            "setting.set",
            json!({"code": code, "value": account}),
            &format!("set:{code}"),
        )
        .await;
    }
    let none = ok(
        &g,
        "setting.unset",
        json!({"code": "sales.sales_account"}),
        "u1",
    )
    .await;
    assert_eq!(
        none["note"], "it has no default: what needs it is refused until it has a value",
        "{none}"
    );
    assert!(none.get("value").is_none(), "{none}");
    let some = ok(
        &g,
        "setting.unset",
        json!({"code": "stock.inventory_account"}),
        "u2",
    )
    .await;
    assert!(some.get("note").is_none(), "{some}");
}

/// A setting goes with its pack once no value holds or will; its history is kept, and another pack may bring it.
#[tokio::test]
async fn a_setting_goes_once_its_value_is_taken_back() {
    let db = TestDb::fresh().await;
    let (g, installer, b) = shop(&db).await;
    settings(&installer).await;
    // an object leaves a pack while the pack goes, or as here in an upgrade that has it no longer
    upgrade(&installer).await;
    let later = day(&db, 30).await;
    ok(
        &g,
        "setting.set",
        json!({"code": "gst_rounding", "value": "invoice", "valid_from": later}),
        "s1",
    )
    .await;
    // the installer tries each step first, as a dry run: a refusal is kept with its key
    let retire = async |dry_run: bool| {
        installer
            .run_as(
                &Principal::built_in("installer"),
                "setting.retire",
                &request(json!({"code": "gst_rounding"}), Some(PACK_1_1)),
                Some(&format!("pack:{PACK_1_1}:remove:setting:gst_rounding")),
                dry_run,
            )
            .await
    };
    assert_eq!(
        refusal(&retire(true).await),
        "setting.in-use",
        "one that is to come holds it too"
    );
    ok(
        &g,
        "setting.unset",
        json!({"code": "gst_rounding", "valid_from": later}),
        "u1",
    )
    .await;
    let gone = retire(false).await;
    assert!(gone.is_ok(), "{gone:?}");
    let left: Vec<String> = listed(&g).await["settings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["code"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(left, ["stock.inventory_account"]);
    assert!(
        words(
            &ran(
                &g,
                "setting.set",
                json!({"code": "gst_rounding", "value": "line", "valid_from": later}),
                "s2"
            )
            .await
        )
        .contains("there is no setting")
    );
    let kept: i64 = sqlx::query_scalar(
        "select count(*) from control.setting_value where code = 'gst_rounding'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(kept, 2, "its history stays");
    let labels: Value = {
        let mut tx = db.owner.begin().await.unwrap();
        sqlx::query("select set_config('ledger.business_id', $1, true)")
            .bind(&b)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query_scalar("select control.setting_labels(array['gst_rounding'])")
            .fetch_one(&mut *tx)
            .await
            .unwrap()
    };
    assert_eq!(labels, json!({}), "and it has no label");
    // another pack brings one of that code, with another shape: no value holds it to the old one
    begin(&installer, "ref-other@1.0").await;
    step_ok(&installer, "ref-other@1.0", "setting.define", json!({"code": "gst_rounding", "label": "GST rounding", "shape": "flag", "default": "true"}), "again:gst_rounding").await;
    assert_eq!(holds(&g, "gst_rounding", &later).await["value"], "true");
}

// ---------------------------------------------------------------- the accounts section

/// 20.2.6: `account.add` sets task 2b's flag: a money account that values stock, with its cost account. On a quantity
/// account it is refused in words.
#[tokio::test]
async fn account_add_values_stock() {
    let db = TestDb::fresh().await;
    let (g, _installer, b) = shop(&db).await;
    ok(
        &g,
        "account.add",
        json!({"code": "COGS", "name": "Cost of goods", "kind": "money", "currency": "SGD"}),
        "a1",
    )
    .await;
    ok(
        &g,
        "account.add",
        json!({"code": "INVENTORY", "name": "Inventory", "kind": "money", "currency": "SGD",
               "values_stock": true, "cost_account": "COGS"}),
        "a2",
    )
    .await;
    let (valued, cost): (bool, Option<String>) = sqlx::query_as(
        "select a.valued_by_variant, c.code from kernel.account a \
           left join kernel.account c on c.business_id = a.business_id and c.id = a.cost_account_id \
          where a.business_id = $1::uuid and a.code = 'INVENTORY'",
    )
    .bind(&b)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!((valued, cost.as_deref()), (true, Some("COGS")));
    let refused = ran(
        &g,
        "account.add",
        json!({"code": "LOC", "name": "Shop", "kind": "quantity", "values_stock": true, "cost_account": "COGS"}),
        "a3",
    )
    .await;
    assert!(
        refused.error_body().is_some() && words(&refused).contains("money"),
        "{refused:?}"
    );
}

async fn listed(g: &Gate) -> Value {
    let reply = read(g, "setting.list", json!({})).await;
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap().clone()
}

/// `setting.set` as a person.
async fn set_as(g: &Gate, code: &str, key: &str) -> Reply {
    g.run_as(
        &Principal {
            actor: code.into(),
            kind: "person".into(),
            on_behalf_of: None,
        },
        "setting.set",
        &request(
            json!({"code": "gst_rounding", "value": "invoice", "valid_from": "2099-01-01"}),
            None,
        ),
        Some(key),
        false,
    )
    .await
}

/// 20.2.5: `setting.list` gives every setting with its value today, and the settings epoch: the installer's
/// `setting.define` and the business's `setting.set` each move it, so a cache of settings (task 4) knows to read again.
#[tokio::test]
async fn setting_list_and_its_epoch() {
    let db = TestDb::fresh().await;
    let (g, installer, _b) = shop(&db).await;
    let before = listed(&g).await;
    assert_eq!(before["settings"], json!([]), "{before}");
    assert_eq!(before["epoch"], 0, "{before}");
    settings(&installer).await;
    let installed = listed(&g).await;
    let values: Vec<(String, String)> = installed["settings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["code"].as_str().unwrap().to_string(),
                s["value"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        values,
        [
            ("gst_rounding".to_string(), "line".to_string()),
            (
                "stock.inventory_account".to_string(),
                "INVENTORY".to_string()
            )
        ]
    );
    let after_install = installed["epoch"].as_i64().unwrap();
    assert!(after_install > 0, "an install moves it: {installed}");
    for code in ["STOCK"] {
        ok(
            &g,
            "account.add",
            json!({"code": code, "name": code, "kind": "money", "currency": "SGD"}),
            code,
        )
        .await;
    }
    ok(
        &g,
        "setting.set",
        json!({"code": "stock.inventory_account", "value": "STOCK"}),
        "s1",
    )
    .await;
    let after_set = listed(&g).await["epoch"].as_i64().unwrap();
    assert!(after_set > after_install, "setting.set moves it");
    step_ok(
        &installer,
        PACK,
        "setting.define",
        json!({"code": "stock.reorder_days", "label": "Days of cover to reorder at", "shape": "amount", "default": "14"}),
        "setting:stock.reorder_days",
    )
    .await;
    let after_define = listed(&g).await["epoch"].as_i64().unwrap();
    assert!(after_define > after_set, "the installer moves it");
}

/// 20.2.5, answer 6: `setting.set` is in the group `settings`: the owner's and the managers' by default; staff don't
/// have it.
#[tokio::test]
async fn a_manager_sets_a_setting_and_staff_cannot() {
    let db = TestDb::fresh().await;
    let (g, installer, _b) = shop(&db).await;
    settings(&installer).await;
    for (code, role) in [("mgr", "manager"), ("clerk", "staff")] {
        ok(
            &g,
            "actor.add",
            json!({"code": code, "kind": "person"}),
            &format!("a-{code}"),
        )
        .await;
        ok(
            &g,
            "role.grant",
            json!({"actor": code, "role": role}),
            &format!("g-{code}"),
        )
        .await;
    }
    let by_manager = set_as(&g, "mgr", "m1").await;
    assert!(by_manager.is_ok(), "{by_manager:?}");
    let by_clerk = set_as(&g, "clerk", "c1").await;
    assert_eq!(
        by_clerk.error_body().map(|body| format!("{:?}", body.code)),
        Some("Forbidden".to_string()),
        "{by_clerk:?}"
    );
}

/// A setting that changes from a date, set with no `valid_from`: refused in words, naming the setting and what it
/// needs, and nothing is kept: the value on any date is what it was (found by T3's break series: the test above
/// only asked for an error, and a write the database refused gave one too).
#[tokio::test]
async fn a_setting_from_a_date_needs_its_date() {
    let db = TestDb::fresh().await;
    let (g, installer, _b) = shop(&db).await;
    settings(&installer).await;
    let no_date = ran(
        &g,
        "setting.set",
        json!({"code": "gst_rounding", "value": "invoice"}),
        "s1",
    )
    .await;
    let said = words(&no_date);
    assert!(
        said.contains("gst_rounding") && said.contains("valid_from"),
        "refused in words, naming the setting and its date: {no_date:?}"
    );
    for on in ["2083-01-01", "2099-01-01"] {
        let got = read(&g, "setting.get", json!({"code": "gst_rounding", "on": on})).await;
        assert_eq!(
            got.result_value().unwrap()["value"],
            "line",
            "on {on}: {got:?}"
        );
    }
}
