//! The papers a shop gives its customer (milestone M8, task 7b, first part; design `m8-shop-track.md`, section 28): an
//! invoice, a receipt and a refund for every shop, from the Sales pack, with the seller's name, what was sold in words
//! and the day an invoice is due; a country's own templates before them. Through `tql` and the running service, as text
//! and as a page. Written before the code.
#![cfg(all(
    feature = "mod-stock",
    feature = "mod-sales",
    feature = "mod-customers"
))]

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

mod support;
use support::{Service, service_command};

#[path = "../../ledger-services/src/exports/read_back.rs"]
mod read_back;

// `cashier` on purpose: the word of before 25 December 2026 is read as `staff`
const ANSWERS: &str = r#"
[setup]
format = 1
currency = "SGD"
first_day = "2026-12-14"
money = ["CASH", "BANK"]
roles = ["manager", "cashier"]

[[locations]]
code = "BUGIS"
name = "Bugis shop"
"#;

/// What no plain paper says: a business that isn't registered charges no GST and issues no tax invoice.
const FORBIDDEN: [&str; 4] = ["tax invoice", "gst", "reg. no", "tax"];

struct Shop {
    db: TestDb,
    service: Service,
    folder: PathBuf,
}

fn repository(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn pack(db: &TestDb, arguments: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .arg("pack")
        .args(arguments)
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{arguments:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn installed(db: &TestDb, path: &str) {
    pack(
        db,
        &["install", repository(path).to_str().expect("a plain path")],
    );
}

/// `tql` with these words, by the owner; its result.
fn tql(s: &Shop, words: &[&str]) -> Value {
    tql_as(s, &s.service.credential, words)
}

fn tql_as(s: &Shop, credential: &str, words: &[&str]) -> Value {
    let program = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name("tql");
    assert!(
        program.exists(),
        "tql is not built: run the whole check first"
    );
    let out = Command::new(program)
        .args(words)
        .args(["--output", "json"])
        .current_dir(&s.folder)
        .env_clear()
        .env("LEDGER_URL", &s.service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{words:?}: {said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_str::<Value>(&said).unwrap()["result"].clone()
}

/// A command with its inputs as they are, by the owner; its result.
fn run(s: &Shop, command: &str, inputs: Value, key: &str) -> Value {
    run_as(s, &s.service.credential, command, inputs, key)
}

fn run_as(s: &Shop, credential: &str, command: &str, inputs: Value, key: &str) -> Value {
    let address = s.service.url.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).unwrap();
    let body = json!({"inputs": inputs, "reason": "a test"}).to_string();
    let request = format!(
        "POST /v1/commands/{command} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nAuthorization: Bearer {credential}\r\n\
         Idempotency-Key: {key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    assert!(
        head.starts_with("HTTP/1.1 200"),
        "{command} {key}: {answer}"
    );
    serde_json::from_str::<Value>(body).unwrap()["result"].clone()
}

/// A shop with the packs, a shirt in two sizes and Amy, a customer.
async fn shop() -> Shop {
    shop_drawn_with(repository("crates/ledger-services/tests/fixtures/fonts")).await
}

async fn shop_drawn_with(fonts: PathBuf) -> Shop {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Bugis Shirts",
            "--time-zone",
            "Asia/Singapore",
        ])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(init.status.success());
    let mut command = service_command(&db);
    command.env("LEDGER_FONTS_DIR", fonts);
    let mut service = Service::start_from(command, Stdio::null());
    service.credential = db.credential("owner").await;
    let folder = std::env::temp_dir().join(format!(
        "ledger-papers-{}-{}",
        std::process::id(),
        service.url.replace(['/', ':'], "")
    ));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("answers.toml"), ANSWERS).unwrap();
    for path in [
        "packs/reference/ref-stock-country-1.0.toml",
        "packs/reference/ref-sales-country-1.0.toml",
        "packs/domain/stock-1.1.toml",
        "packs/domain/sales-1.5.toml",
        "packs/domain/customers-1.1.toml",
        "packs/trade/fashion-retail-1.0.toml",
    ] {
        installed(&db, path);
    }
    let s = Shop {
        db,
        service,
        folder,
    };
    tql(&s, &["setup", "--answers", "answers.toml"]);
    for (n, (command, inputs)) in [
        (
            "setting.set",
            json!({"code": "tax.rounding", "value": "line"}),
        ),
        (
            "setting.set",
            json!({"code": "sales.receivable_account", "value": "RECEIVABLE"}),
        ),
        (
            "item.add",
            json!({"code": "SHIRT", "name": "Linen shirt", "kind": "good", "variants": [
                {"sku": "SHIRT-M", "attributes": {"size": "M", "colour": "navy"}},
                {"sku": "SHIRT-L", "attributes": {"size": "L", "colour": "navy"}}]}),
        ),
        (
            "party.add",
            json!({"code": "P-SUPPLY", "kind": "organisation", "name": "Supply", "roles": ["supplier"]}),
        ),
        (
            "party.add",
            json!({"code": "P-AMY", "kind": "person", "name": "Amy Tan", "roles": ["customer"]}),
        ),
        (
            "stock.receive",
            json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY", "lines": [
                {"sku": "SHIRT-M", "quantity": "20", "unit_cost": "20.00"},
                {"sku": "SHIRT-L", "quantity": "20", "unit_cost": "20.00"}]}),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        run(&s, command, inputs, &format!("shop-{n}"));
    }
    s
}

/// One of a sku at a price under a tax code: `ES` charges none.
fn one(sku: &str, price: &str, code: &str) -> Value {
    json!({"sku": sku, "quantity": "1", "unit_price": price, "tax_code": code})
}

fn sale(s: &Shop, lines: Vec<Value>, paid: &str, key: &str) -> String {
    let done = run(
        s,
        "sale.record",
        json!({"location": "LOC-BUGIS", "lines": lines, "payments": [{"method": "cash", "amount": paid}]}),
        key,
    );
    done["document"].as_str().unwrap().to_string()
}

fn invoice(s: &Shop, more: Value, key: &str) -> String {
    let mut inputs = json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [one("SHIRT-M", "100.00", "ES")]});
    for (name, value) in more.as_object().unwrap() {
        inputs[name] = value.clone();
    }
    run(s, "invoice.issue", inputs, key)["document"]
        .as_str()
        .unwrap()
        .to_string()
}

/// A paper as text; a plain one is added up on the way.
fn text(s: &Shop, number: &str) -> String {
    let drawn = tql(s, &["document", "render", number, "--format", "text"]);
    let text = drawn["text"].as_str().unwrap().to_string();
    if !text.starts_with("Tax invoice") {
        adds_up(&text);
    }
    text
}

/// A figure of a paper in hundredths of a cent, so that a quantity's four places are whole too.
fn figure(written: &str) -> i128 {
    let (sign, digits) = match written.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, written),
    };
    let (whole, places) = digits.split_once('.').unwrap_or((digits, ""));
    sign * format!("{whole}{places:0<4}").parse::<i128>().unwrap()
}

/// What whoever holds the paper does, from its words alone, knowing nothing of the books: quantity x unit price, less what is
/// said under the line, is the line's total; the lines the subtotal, where there is one; that with what follows it the total;
/// and what was paid the total too.
fn adds_up(text: &str) {
    let mut parts = text.split("\n\n").skip(1);
    let (table, below) = (parts.next().unwrap(), parts.next().unwrap());
    let mut rows = table.lines().peekable();
    assert_eq!(
        rows.next(),
        Some("Description | SKU | Qty | Unit price | Total"),
        "{text}"
    );
    let mut sum = 0;
    while let Some(row) = rows.next() {
        let cells: Vec<&str> = row.split(" | ").collect();
        let value = (figure(cells[2]) * figure(cells[3]) + 500_000) / 1_000_000 * 100;
        let off = match rows.next_if(|next| next.starts_with("  ")) {
            Some(note) => match note.trim().split_once(": ").unwrap() {
                ("Discount", off) => figure(off),
                ("Rounding", more) => -figure(more),
                other => panic!("{other:?}: {text}"),
            },
            None => 0,
        };
        let shown = figure(cells[4]);
        assert_eq!(value - off, shown, "{row}: {text}");
        sum += shown;
    }
    let mut paid = None;
    let mut total = None;
    for line in below.lines() {
        let (label, written) = line.split_once(": ").unwrap();
        let amount = figure(written);
        match label {
            "Subtotal" if total.is_none() => assert_eq!(amount, sum, "the subtotal: {text}"),
            // above the total stands only what makes it, under it only what doesn't
            "Discount" | "Tax" if total.is_none() => sum += amount,
            "Tax included" if total.is_some() => {}
            "Total, SGD" => {
                assert_eq!(amount, sum, "the total: {text}");
                total = Some(amount);
            }
            of if of.starts_with("Paid, ") && total.is_some() => {
                paid = Some(paid.unwrap_or(0) + amount)
            }
            other => panic!("{other}: {text}"),
        }
    }
    assert!(total.is_some(), "{text}");
    assert!(paid.is_none() || paid == total, "what was paid: {text}");
}

/// The page, read back in rows.
fn page(s: &Shop, number: &str) -> Vec<String> {
    let file = s.folder.join(format!("{number}.pdf"));
    tql(
        s,
        &[
            "document",
            "render",
            number,
            "--file",
            file.to_str().unwrap(),
        ],
    );
    read_back::text_of(&std::fs::read(file).unwrap())
}

/// A sale, an invoice and a refund each print, as text and as a page, with the seller's name and what it was; and a shop
/// that charges no tax says nothing of any.
#[tokio::test]
async fn a_shop_without_a_country_pack() {
    let s = shop().await;
    let sold = sale(&s, vec![one("SHIRT-M", "50.00", "ES")], "50.00", "s1");
    let owed = invoice(&s, json!({}), "i1");
    let back = run(
        &s,
        "refund.record",
        json!({"of": sold, "lines": [{"sku": "SHIRT-M", "quantity": "1"}], "restock": true,
               "payments": [{"method": "cash", "amount": "50.00"}]}),
        "r1",
    )["document"]
        .as_str()
        .unwrap()
        .to_string();
    for (number, title, amount, customer) in [
        (&sold, "Receipt", "50.00", false),
        (&owed, "Invoice", "100.00", true),
        (&back, "Refund", "50.00", false),
    ] {
        let text = text(&s, number);
        assert!(text.starts_with(&format!("{title}\n")), "{text}");
        for said in [
            "Seller: Bugis Shirts".to_string(),
            format!("Number: {number}"),
            format!("Linen shirt, M, navy | SHIRT-M | 1 | {amount} | {amount}"),
            format!("Total, SGD: {amount}"),
        ] {
            assert!(text.contains(&said), "{said}: {text}");
        }
        assert_eq!(text.contains("Customer: Amy Tan"), customer, "{text}");
        let page = page(&s, number).join("\n");
        for said in [
            format!("Bugis Shirts {title}"),
            format!("Number: {number}"),
            format!("Linen shirt, M, navy SHIRT-M 1 {amount} {amount}"),
            format!("Total, SGD {amount}"),
        ] {
            assert!(page.contains(&said), "{said}: {page}");
        }
        for word in FORBIDDEN {
            assert!(!text.to_lowercase().contains(word), "{word}: {text}");
            assert!(!page.to_lowercase().contains(word), "{word}: {page}");
        }
    }
}

/// Every line says what it is, on every paper: the item's name of the document's day, what tells the variant apart, and
/// for a day before the item was written down, its first name. A field not everybody may read stays off the paper.
#[tokio::test]
async fn every_line_says_what_it_is() {
    let s = shop().await;
    let first = sale(&s, vec![one("SHIRT-L", "50.00", "ES")], "50.00", "s1");
    let yesterday: String = sqlx::query_scalar(
        "select to_char((now() - interval '1 day') at time zone 'Asia/Singapore', 'YYYY-MM-DD') || 'T10:00:00+08:00'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    let before = invoice(&s, json!({}), "i1");
    let early = run(
        &s,
        "sale.record",
        json!({"location": "LOC-BUGIS", "lines": [one("SHIRT-M", "50.00", "ES")], "effective_at": yesterday,
               "payments": [{"method": "cash", "amount": "50.00"}]}),
        "s0",
    )["document"]
        .as_str()
        .unwrap()
        .to_string();
    run(
        &s,
        "item.update",
        json!({"code": "SHIRT", "name": "Summer shirt"}),
        "u1",
    );
    let after = sale(
        &s,
        vec![one("SHIRT-M", "50.00", "ES"), one("SHIRT-L", "50.00", "ES")],
        "100.00",
        "s2",
    );
    let swapped = run(
        &s,
        "exchange.record",
        json!({"of": after, "returns": [{"sku": "SHIRT-M", "quantity": "1"}],
               "lines": [one("SHIRT-L", "50.00", "ES")], "payments": [{"method": "cash", "amount": "0.00"}]}),
        "x1",
    );
    let (given_back, taken) = (
        swapped["refund"].as_str().unwrap(),
        swapped["sale"].as_str().unwrap(),
    );
    for (number, lines) in [
        (first.as_str(), vec!["Linen shirt, L, navy"]),
        (&before, vec!["Linen shirt, M, navy"]),
        (&early, vec!["Linen shirt, M, navy"]),
        (
            &after,
            vec!["Summer shirt, M, navy", "Summer shirt, L, navy"],
        ),
        (given_back, vec!["Summer shirt, M, navy"]),
        (taken, vec!["Summer shirt, L, navy"]),
    ] {
        let text = text(&s, number);
        let said: Vec<&str> = text
            .lines()
            .filter(|line| line.contains(" | SHIRT-"))
            .map(|line| line.split(" | ").next().unwrap())
            .collect();
        assert_eq!(said, lines, "{number}: {text}");
    }
    run(
        &s,
        "field.update",
        json!({"record_type": "variant", "name": "colour", "field_class": "internal"}),
        "f1",
    );
    assert!(text(&s, &first).contains("Linen shirt, L | SHIRT-L"));
}

/// A country's template that holds comes before the plain one; its pack removed, the plain one again.
#[tokio::test]
async fn the_country_comes_first() {
    let s = shop().await;
    let number = invoice(&s, json!({}), "i1");
    installed(&s.db, "packs/reference/ref-sales-templates-1.0.toml");
    assert!(text(&s, &number).starts_with("Tax invoice\n"));
    pack(&s.db, &["remove", "ref-sales-templates"]);
    assert!(text(&s, &number).starts_with("Invoice\n"));
}

/// The day an invoice is due: the one given, else by the business's terms, and no line of it where there is neither.
#[tokio::test]
async fn due_on_is_printed() {
    let s = shop().await;
    let without = invoice(&s, json!({}), "i1");
    let given = invoice(&s, json!({"due_on": "2099-01-31"}), "i2");
    run(
        &s,
        "setting.set",
        json!({"code": "sales.invoice_terms_days", "value": "30"}),
        "t1",
    );
    let by_terms = invoice(&s, json!({}), "i3");
    let in_thirty: String = sqlx::query_scalar(
        "select to_char((now() at time zone 'Asia/Singapore')::date + 30, 'YYYY-MM-DD')",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert!(!text(&s, &without).contains("Due"));
    assert!(text(&s, &given).contains("Due: 2099-01-31"));
    assert!(text(&s, &by_terms).contains(&format!("Due: {in_thirty}")));
    assert!(page(&s, &given).contains(&"Due: 2099-01-31".to_string()));
    let receipt = sale(&s, vec![one("SHIRT-M", "50.00", "ES")], "50.00", "s1");
    assert!(!text(&s, &receipt).contains("Due"));
}

/// Whoever holds a paper can add it up (every paper of these tests is, in `text`): a line's own discount at the line, the
/// order's under the subtotal, on prices with tax and before it. 100.00 less 5.00 less 10.00 is 85.00, and 7.65 of tax
/// makes 92.65.
#[tokio::test]
async fn the_figures_of_a_paper_add_up() {
    let s = shop().await;
    let mut line = one("SHIRT-M", "100.00", "SR");
    line["discount"] = json!("5.00");
    let mut said = Vec::new();
    for (n, with_tax) in [false, true].into_iter().enumerate() {
        let number = invoice(
            &s,
            json!({"lines": [line.clone()], "order_discount": "10.00", "prices_include_tax": with_tax}),
            &format!("i{n}"),
        );
        let text = text(&s, &number);
        assert!(!text.to_lowercase().contains("tax invoice"), "{text}");
        let page = page(&s, &number).join("\n");
        assert!(
            page.contains("Discount 5.00") && page.contains("Discount -10.00"),
            "{page}"
        );
        said.push(text);
    }
    let row = "Linen shirt, M, navy | SHIRT-M | 1 | 100.00 | 95.00\n  Discount: 5.00\n\n\
               Subtotal: 95.00\nDiscount: -10.00\n";
    assert!(
        said[0].contains(&format!("{row}Tax: 7.65\nTotal, SGD: 92.65")),
        "{}",
        said[0]
    );
    assert!(
        said[1].contains(&format!("{row}Total, SGD: 85.00\nTax included: 7.02")),
        "{}",
        said[1]
    );
    // without an order's discount, neither it nor a subtotal; prices before tax still show the way to the total
    let plain = text(
        &s,
        &invoice(&s, json!({"lines": [one("SHIRT-M", "100.00", "SR")]}), "i2"),
    );
    assert!(
        !plain.contains("Subtotal") && !plain.contains("Discount"),
        "{plain}"
    );
    let before = text(
        &s,
        &invoice(
            &s,
            json!({"lines": [one("SHIRT-M", "100.00", "SR")], "prices_include_tax": false}),
            "i3",
        ),
    );
    assert!(
        before.contains("Subtotal: 100.00\nTax: 9.00\nTotal, SGD: 109.00"),
        "{before}"
    );
}

/// The order's discount over many lines, and what is given back of them bit by bit: each refund's paper adds up by itself,
/// with prices before tax and with tax.
#[tokio::test]
async fn every_refund_of_a_discounted_order_adds_up() {
    let s = shop().await;
    for with_tax in [true, false] {
        let of = invoice(
            &s,
            json!({"lines": [
                       {"sku": "SHIRT-M", "quantity": "3", "unit_price": "39.90", "tax_code": "SR", "discount": "1.00"},
                       {"sku": "SHIRT-L", "quantity": "2", "unit_price": "46.90", "tax_code": "SR"}],
                   "order_discount": "7.77", "prices_include_tax": with_tax}),
            &format!("i-{with_tax}"),
        );
        assert!(text(&s, &of).contains("Subtotal: 212.50\nDiscount: -7.77\n"));
        for (n, sku) in ["SHIRT-M", "SHIRT-M", "SHIRT-L", "SHIRT-M", "SHIRT-L"]
            .into_iter()
            .enumerate()
        {
            let back = run(
                &s,
                "refund.record",
                json!({"of": of, "lines": [{"sku": sku, "quantity": "1"}], "restock": true}),
                &format!("r-{with_tax}-{n}"),
            );
            let paper = text(&s, back["document"].as_str().unwrap());
            assert!(paper.contains("\n  Discount: "), "{paper}");
            assert!(!paper.contains("Discount: -"), "{paper}");
        }
    }
}

/// A receipt says how it was paid, one line for each payment; an invoice and a refund don't, nor an exchange's sale, which was
/// paid with goods too.
#[tokio::test]
async fn a_receipt_says_how_it_was_paid() {
    let s = shop().await;
    let sold = run(
        &s,
        "sale.record",
        json!({"location": "LOC-BUGIS", "lines": [one("SHIRT-M", "1500.00", "SR")],
               "payments": [{"method": "cash", "amount": "300.00"}, {"method": "cash", "amount": "1200.00"}]}),
        "s1",
    )["document"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(text(&s, &sold).ends_with(
        "Total, SGD: 1500.00\nTax included: 123.85\nPaid, cash: 300.00\nPaid, cash: 1200.00"
    ));
    let page = page(&s, &sold);
    assert!(
        page.contains(&"Paid, cash 1,200.00".to_string()),
        "{page:?}"
    );
    let swapped = run(
        &s,
        "exchange.record",
        json!({"of": sold, "returns": [{"sku": "SHIRT-M", "quantity": "1"}],
               "lines": [one("SHIRT-L", "1600.00", "ES")], "payments": [{"method": "cash", "amount": "100.00"}]}),
        "x1",
    );
    let owed = invoice(&s, json!({}), "i1");
    for number in [
        swapped["sale"].as_str().unwrap(),
        swapped["refund"].as_str().unwrap(),
        &owed,
    ] {
        let text = text(&s, number);
        assert!(!text.contains("Paid"), "{text}");
    }
}

/// A voided invoice and a refund undone keep their numbers and say that they no longer stand, with the day.
#[tokio::test]
async fn a_voided_invoice_says_so() {
    let s = shop().await;
    let number = invoice(&s, json!({}), "i1");
    assert!(!text(&s, &number).contains("VOID"));
    run(&s, "invoice.void", json!({"invoice": number}), "v1");
    let today: String =
        sqlx::query_scalar("select to_char(now() at time zone 'Asia/Singapore', 'YYYY-MM-DD')")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    let mark = format!("VOID {today}");
    let text = text(&s, &number);
    assert!(text.contains(&mark) && text.contains(&number), "{text}");
    assert!(page(&s, &number).contains(&mark));
}

/// What a refund gives back stands on its paper, with its day: on both refunds of one sale, on an invoice's, and for
/// whoever may see the refund, also where they would no longer find the sale. A sale names none.
#[tokio::test]
async fn a_refund_names_what_it_gives_back() {
    let s = shop().await;
    let day: String =
        sqlx::query_scalar("select to_char(now() at time zone 'Asia/Singapore', 'YYYY-MM-DD')")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    run(
        &s,
        "actor.add",
        json!({"code": "sam", "kind": "person"}),
        "p-sam",
    );
    let staff = run(
        &s,
        "role.grant",
        json!({"actor": "sam", "role": "staff", "units": ["ROOT"]}),
        "p-staff",
    );
    for (n, (command, inputs)) in [
        (
            "role.add",
            json!({"code": "mine", "name": "Their own", "for_kind": "person"}),
        ),
        (
            "permission.set",
            json!({"role": "mine", "resource": "group:journal-read", "scope": "own"}),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        run(&s, command, inputs, &format!("p{n}"));
    }
    let sam = s.db.credential("sam").await;
    let two = json!([{"sku": "SHIRT-M", "quantity": "2", "unit_price": "50.00", "tax_code": "ES"}]);
    let sold = sale(&s, two.as_array().unwrap().clone(), "100.00", "s1");
    let half = |key: &str| {
        run_as(
            &s,
            &sam,
            "refund.record",
            json!({"of": sold, "lines": [{"sku": "SHIRT-M", "quantity": "1"}], "restock": true,
                   "payments": [{"method": "cash", "amount": "50.00"}]}),
            key,
        )["document"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let refunds = [half("r1"), half("r2")];
    let said = format!("Refund of: {sold} of {day}");
    for refund in &refunds {
        assert!(text(&s, refund).contains(&said), "{refund}");
        assert!(page(&s, refund).contains(&said), "{refund}");
    }
    let owed = invoice(&s, json!({}), "i1");
    let credited = run(
        &s,
        "refund.record",
        json!({"of": owed, "lines": [{"sku": "SHIRT-M", "quantity": "1"}], "restock": true}),
        "r3",
    );
    let credited = text(&s, credited["document"].as_str().unwrap());
    assert!(
        credited.contains(&format!("Refund of: {owed} of {day}")),
        "{credited}"
    );
    assert!(!text(&s, &sold).contains("Refund of"));
    // sam keeps the sight of their own work only: the refund is theirs, the sale the owner's
    run(&s, "role.revoke", json!({"grant": staff["grant"]}), "p8");
    run(
        &s,
        "role.grant",
        json!({"actor": "sam", "role": "mine"}),
        "p9",
    );
    let render = |number: &str| {
        tql_as(
            &s,
            &sam,
            &["document", "render", number, "--format", "text"],
        )
    };
    assert_eq!(render(&sold)["found"], false, "the sale is out of reach");
    let theirs = render(&refunds[0]);
    assert!(theirs["text"].as_str().unwrap().contains(&said), "{theirs}");
}

/// Not a check but papers to look at, on the fonts an install takes: into the folder of `LEDGER_PAPERS_TO`, with the fonts
/// of `LEDGER_PAPERS_FONTS`. `cargo test -p ledgerd --test papers -- --ignored`, both set.
#[tokio::test]
#[ignore]
async fn papers_to_look_at() {
    let to = PathBuf::from(std::env::var("LEDGER_PAPERS_TO").expect("a folder to write to"));
    let s = shop_drawn_with(std::env::var("LEDGER_PAPERS_FONTS").expect("fonts").into()).await;
    let keep = |number: &str, name: &str| {
        text(&s, number);
        let file = to.join(name);
        tql(
            &s,
            &[
                "document",
                "render",
                number,
                "--file",
                file.to_str().unwrap(),
            ],
        );
    };
    keep(
        &sale(&s, vec![one("SHIRT-M", "50.00", "ES")], "50.00", "s1"),
        "receipt-of-one-line.pdf",
    );
    let long = "Hand-made linen shirt with mother-of-pearl buttons, a double cuff and a second collar in the box";
    let mut lines = Vec::new();
    for n in 0..40 {
        let name = if n % 4 == 0 {
            format!("{long}, style {n}")
        } else {
            format!("Cotton shirt, style {n}")
        };
        let sku = format!("STYLE-{n:02}");
        run(
            &s,
            "item.add",
            json!({"code": format!("STYLE{n}"), "name": name, "kind": "good",
                   "variants": [{"sku": sku, "attributes": {"size": "M", "colour": "white"}}]}),
            &format!("item-{n}"),
        );
        run(
            &s,
            "stock.receive",
            json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
                   "lines": [{"sku": sku, "quantity": "20", "unit_cost": "20.00"}]}),
            &format!("stock-{n}"),
        );
        lines.push(json!({"sku": sku, "quantity": (n % 5 + 1).to_string(),
                          "unit_price": format!("{}.90", 39 + n * 7), "tax_code": "ES"}));
    }
    let many = invoice(
        &s,
        json!({"lines": lines, "order_discount": "250.00", "due_on": "2099-01-31"}),
        "i-many",
    );
    keep(&many, "invoice-of-forty-lines.pdf");
    let mut own = one("SHIRT-M", "50.00", "SR");
    own["discount"] = json!("5.00");
    let own = run(
        &s,
        "sale.record",
        json!({"location": "LOC-BUGIS", "lines": [own, one("SHIRT-L", "50.00", "SR")], "order_discount": "4.00",
               "payments": [{"method": "cash", "amount": "91.00"}]}),
        "s-own",
    );
    keep(
        own["document"].as_str().unwrap(),
        "receipt-with-discounts.pdf",
    );
    let voided = invoice(&s, json!({}), "i-void");
    run(&s, "invoice.void", json!({"invoice": voided}), "void");
    keep(&voided, "invoice-voided.pdf");
    for (n, (code, name, shirt)) in [
        ("P-CHEN", "陈大文", "亚麻衬衫"),
        ("P-KUMAR", "குமார் செல்வம்", "பருத்தி சட்டை"),
    ]
    .into_iter()
    .enumerate()
    {
        run(
            &s,
            "party.add",
            json!({"code": code, "kind": "person", "name": name, "roles": ["customer"]}),
            &format!("party-{n}"),
        );
        run(
            &s,
            "item.add",
            json!({"code": format!("NAMED{n}"), "name": shirt, "kind": "good",
                   "variants": [{"sku": format!("NAMED-{n}"), "attributes": {"size": "M", "colour": "navy"}}]}),
            &format!("named-{n}"),
        );
        run(
            &s,
            "stock.receive",
            json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
                   "lines": [{"sku": format!("NAMED-{n}"), "quantity": "20", "unit_cost": "20.00"}]}),
            &format!("named-stock-{n}"),
        );
        let number = invoice(
            &s,
            json!({"party": code, "lines": [one(&format!("NAMED-{n}"), "1280.00", "ES")]}),
            &format!("i-named-{n}"),
        );
        keep(&number, ["invoice-chinese.pdf", "invoice-tamil.pdf"][n]);
    }
}
