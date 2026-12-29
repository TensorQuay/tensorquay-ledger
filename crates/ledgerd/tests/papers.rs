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

/// `ledgerd pack` with a pack of the repository: whether it was done, and what it said.
fn pack_said(db: &TestDb, words: &[&str]) -> (bool, String) {
    let path = repository(words[1]);
    let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(["pack", words[0], path.to_str().unwrap()])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    let said = [out.stdout, out.stderr].map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    (out.status.success(), said.concat())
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
    let (status, answer) = answered(s, credential, command, inputs, key);
    assert_eq!(status, "200", "{command} {key}: {answer}");
    answer["result"].clone()
}

/// The status and the whole answer of a command, its warnings too; `<command>?dry_run=true` tries it.
fn answered(
    s: &Shop,
    credential: &str,
    command: &str,
    inputs: Value,
    key: &str,
) -> (String, Value) {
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
    let status = head.split(' ').nth(1).unwrap_or_default().to_string();
    (status, serde_json::from_str(body).unwrap())
}

/// A shop with the packs, a shirt in two sizes and Amy, a customer.
async fn shop() -> Shop {
    shop_drawn_with(repository("crates/ledger-services/tests/fixtures/fonts")).await
}

async fn shop_drawn_with(fonts: PathBuf) -> Shop {
    let s = business(
        fonts,
        &[
            "packs/reference/ref-stock-country-1.0.toml",
            "packs/reference/ref-sales-country-1.0.toml",
            "packs/domain/stock-1.1.toml",
            "packs/domain/sales-1.5.toml",
            "packs/domain/customers-1.1.toml",
            "packs/trade/fashion-retail-1.0.toml",
        ],
    )
    .await;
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
    ]
    .into_iter()
    .chain(goods())
    .enumerate()
    {
        run(&s, command, inputs, &format!("shop-{n}"));
    }
    s
}

/// A shirt in two sizes, forty of them, and Amy, a customer.
fn goods() -> Vec<(&'static str, Value)> {
    vec![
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
}

/// A business with these packs and nothing else, and the service it runs on.
async fn business(fonts: PathBuf, packs: &[&str]) -> Shop {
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
    for path in packs {
        installed(&db, path);
    }
    Shop {
        db,
        service,
        folder,
    }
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
    // on a tax invoice and a credit note each line says its GST too, and whether its total holds it
    let heads = rows.next().unwrap();
    assert!(
        [
            "Description | SKU | Qty | Unit price | Total",
            "Description | SKU | Qty | Unit price | GST | Total incl. GST",
            "Description | SKU | Qty | Unit price | GST | Total excl. GST"
        ]
        .contains(&heads),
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
        assert_eq!(cells.len(), heads.split(" | ").count(), "{row}: {text}");
        let shown = figure(cells[cells.len() - 1]);
        assert_eq!(value - off, shown, "{row}: {text}");
        sum += shown;
    }
    let mut paid = None;
    let mut total = None;
    // said under a total that has the tax in its lines: without the tax, and the tax
    let (mut without, mut tax) = (None, 0);
    for line in below.lines() {
        let (label, written) = line.split_once(": ").unwrap();
        let amount = figure(written);
        match label {
            "Subtotal" if total.is_none() => assert_eq!(amount, sum, "the subtotal: {text}"),
            // above the total stands only what makes it, under it only what doesn't
            "Total excluding GST" if total.is_none() => {
                assert_eq!(amount, sum, "without the tax: {text}")
            }
            "Total excluding GST" => without = Some(amount),
            "Discount" | "Tax" | "GST" | "GST 8%" | "GST 9%" if total.is_none() => sum += amount,
            "GST 8%" | "GST 9%" => tax += amount,
            "Tax included" | "GST included" if total.is_some() => {}
            "Zero-rated supply, GST 0%" | "Exempt supply" | "Out-of-scope supply"
                if total.is_some_and(|total| amount <= total) => {}
            "Total, SGD" | "Total including GST, SGD" => {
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
    if heads.contains(" | GST | ") {
        // the sum without GST stands under the total where the lines hold it, above it where they don't
        assert_eq!(heads.ends_with("incl. GST"), without.is_some(), "{text}");
    }
    assert!(
        without.is_none_or(|without| Some(without + tax) == total),
        "without the tax, and the tax: {text}"
    );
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

// ---------------------------------------------------------------- a shop registered for GST in Singapore (28.2 to 28.7)

const ADDRESS: &str = "1 Bugis Street, #01-02, Singapore 188024";
const NUMBER: &str = "M21234567K";
const PAPERS: &str = "packs/country/sg-papers-1.1.toml";

/// A shop on Singapore's packs, in the order our guides give, and nothing said of GST yet.
async fn in_singapore_with(fonts: PathBuf, more: &[&str]) -> Shop {
    let packs = [
        "packs/country/sg-1.1.toml",
        "packs/domain/stock-1.4.toml",
        "packs/domain/customers-1.2.toml",
        "packs/domain/sales-1.5.toml",
        "packs/trade/fashion-retail-1.1.toml",
    ];
    let s = business(fonts, &[&packs[..], more].concat()).await;
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.receivable_account", "RECEIVABLE"),
        ("sales.method.cash", "CASH"),
    ] {
        set(&s, code, value, "2022-01-01");
    }
    run(
        &s,
        "location.add",
        json!({"code": "LOC-BUGIS", "name": "Bugis", "kind": "shop"}),
        "bugis",
    );
    for (n, (command, inputs)) in goods().into_iter().enumerate() {
        run(&s, command, inputs, &format!("goods-{n}"));
    }
    s
}

async fn in_singapore() -> Shop {
    let fonts = repository("crates/ledger-services/tests/fixtures/fonts");
    in_singapore_with(fonts, &[PAPERS]).await
}

fn set(s: &Shop, code: &str, value: &str, from: &str) {
    run(
        s,
        "setting.set",
        json!({"code": code, "value": value, "valid_from": from}),
        &format!("set-{code}-{from}"),
    );
}

/// Registered since 2022, with its number and its address.
fn registers(s: &Shop) {
    set(s, "tax.business_address", ADDRESS, "2022-01-01");
    set(s, "tax.registration_no", NUMBER, "2022-01-01");
    set(s, "tax.registered", "true", "2022-01-01");
}

async fn registered() -> Shop {
    let s = in_singapore().await;
    registers(&s);
    s
}

fn lives_at(s: &Shop, party: &str, address: &str, key: &str) {
    run(
        s,
        "party.update",
        json!({"code": party, "address": address}),
        key,
    );
}

/// The registered shop, and Amy's address: every paper has all it asks for.
async fn complete() -> Shop {
    let s = registered().await;
    lives_at(&s, "P-AMY", "8 Queen Street, Singapore 188535", "amy");
    s
}

/// An invoice to Amy for one shirt at this price, GST in it.
fn billed(s: &Shop, price: &str, key: &str) -> String {
    invoice(s, json!({"lines": [one("SHIRT-M", price, "SR")]}), key)
}

/// A sale at the till, with what else it says.
fn till(s: &Shop, price: &str, more: Value, key: &str) -> String {
    let mut inputs = json!({"location": "LOC-BUGIS", "lines": [one("SHIRT-M", price, "SR")],
                            "payments": [{"method": "cash", "amount": price}]});
    for (name, value) in more.as_object().unwrap() {
        inputs[name] = value.clone();
    }
    run(s, "sale.record", inputs, key)["document"]
        .as_str()
        .unwrap()
        .to_string()
}

fn given_back(s: &Shop, of: &str, paid: Option<&str>, key: &str) -> String {
    let mut inputs =
        json!({"of": of, "lines": [{"sku": "SHIRT-M", "quantity": "1"}], "restock": true});
    if let Some(paid) = paid {
        inputs["payments"] = json!([{"method": "cash", "amount": paid}]);
    }
    run(s, "refund.record", inputs, key)["document"]
        .as_str()
        .unwrap()
        .to_string()
}

/// Which template draws it.
fn drawn_by(s: &Shop, number: &str) -> String {
    let drawn = tql(s, &["document", "render", number, "--format", "text"]);
    drawn["template"].as_str().unwrap().to_string()
}

/// What the answer says beside a paper: the same as text and as a page.
fn warned(s: &Shop, number: &str) -> Vec<String> {
    let of = |answer: Value| -> Vec<String> {
        let all = answer["warnings"].as_array().cloned().unwrap_or_default();
        all.iter()
            .map(|one| one["message"].as_str().unwrap().to_string())
            .collect()
    };
    let said = of(tql(s, &["document", "render", number, "--format", "text"]));
    let paged = of(tql(s, &["document", "render", number]));
    assert_eq!(said, paged);
    said
}

/// A paper that is refused to this reader: the refusal, the same as text and as a page.
fn not_drawn(s: &Shop, credential: &str, number: &str) -> Value {
    let program = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name("tql");
    let asked = |more: &[&str]| -> Value {
        let out = Command::new(&program)
            .args(["document", "render", number])
            .args(more)
            .args(["--output", "json"])
            .current_dir(&s.folder)
            .env_clear()
            .env("LEDGER_URL", &s.service.url)
            .env("LEDGER_CREDENTIAL", credential)
            .output()
            .unwrap();
        assert!(!out.status.success(), "{number} is drawn");
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["error"].clone()
    };
    let refused = asked(&["--format", "text"]);
    let page = asked(&["--file", "refused.pdf"]);
    assert_eq!(page["message"], refused["message"]);
    assert!(
        !s.folder.join("refused.pdf").exists(),
        "a page all the same"
    );
    refused
}

fn has(text: &str, all: &[&str]) {
    for said in all {
        assert!(text.contains(said), "{said}: {text}");
    }
}

/// "You may issue a simplified tax invoice … if the total amount payable for your supply (including GST) does not exceed $1,000."
#[tokio::test]
async fn sgp_004_simplified_then_full() {
    let s = complete().await;
    for (price, template) in [
        ("999.99", "sg-simplified"),
        ("1000.00", "sg-simplified"),
        ("1000.01", "sg-tax-invoice"),
    ] {
        let number = billed(&s, price, price);
        assert_eq!(drawn_by(&s, &number), template, "{price}");
        assert!(text(&s, &number).starts_with("Tax Invoice\n"));
    }
    // 950.00 before GST is 1,035.50 to pay
    let more = invoice(
        &s,
        json!({"lines": [one("SHIRT-M", "950.00", "SR")], "prices_include_tax": false}),
        "950",
    );
    assert_eq!(drawn_by(&s, &more), "sg-tax-invoice");
    has(
        &text(&s, &more),
        &["GST 9%: 85.50\nTotal including GST, SGD: 1035.50"],
    );
}

/// Every row of the authority's four lists, on the paper it is asked for, in the text and on the page.
#[tokio::test]
async fn every_field_the_authority_asks_for() {
    let s = complete().await;
    let day: String =
        sqlx::query_scalar("select to_char(now() at time zone 'Asia/Singapore', 'YYYY-MM-DD')")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    let full = billed(&s, "1199.00", "full");
    let simple = billed(&s, "109.00", "simple");
    let receipt = till(&s, "109.00", json!({}), "receipt");
    let credit = given_back(&s, &full, None, "credit");
    let (seller, gst) = (
        ["Seller: Bugis Shirts", "Seller's address: 1 Bugis Street"],
        "GST reg. no.: M21234567K",
    );
    let customer = [
        "Customer: Amy Tan",
        "Customer's address: 8 Queen Street, Singapore 188535",
    ];
    let of_day = format!("Date: {day}");
    let line = |price: &str| format!("Linen shirt, M, navy | SHIRT-M | 1 | {price} | {price}");
    let rated = "Linen shirt, M, navy | SHIRT-M | 1 | 1199.00 | 9% | 1199.00";
    let apart = "Total including GST, SGD: 1199.00\nTotal excluding GST: 1100.00\nGST 9%: 99.00";
    let included = "Price payable includes GST";
    for (number, title, more) in [
        (
            &full,
            "Tax Invoice",
            vec![customer[0], customer[1], apart, rated],
        ),
        (
            &simple,
            "Tax Invoice",
            vec![
                "Total including GST, SGD: 109.00",
                included,
                &line("109.00"),
            ],
        ),
        (
            &receipt,
            "Receipt",
            vec![
                "Total including GST, SGD: 109.00",
                included,
                &line("109.00"),
                "Paid, cash: 109.00",
            ],
        ),
        (
            &credit,
            "Credit Note",
            vec![
                customer[0],
                customer[1],
                apart,
                rated,
                &format!("Refund of: {full} of {day}"),
            ],
        ),
    ] {
        let said = text(&s, number);
        assert!(said.starts_with(&format!("{title}\n")), "{said}");
        has(
            &said,
            &[
                seller[0],
                seller[1],
                gst,
                &of_day,
                &format!("Number: {number}"),
            ],
        );
        has(&said, &more);
        assert!(
            !said.contains("Tax included") && !said.contains("\nTax:"),
            "GST by its name: {said}"
        );
        let page = page(&s, number).join("\n");
        has(
            &page,
            &[
                &format!("Bugis Shirts {title}"),
                "1 Bugis Street",
                gst,
                &of_day,
                number,
                "Linen shirt, M, navy",
            ],
        );
        assert_eq!(
            page.contains("8 Queen Street"),
            more.contains(&customer[1]),
            "{page}"
        );
    }
}

/// The authority's sample, 100.00 and 9.00 and 109.00, on a simplified invoice, which its size makes it; ten times that on a full one.
#[tokio::test]
async fn the_authority_s_sample() {
    let s = complete().await;
    for (price, below) in [
        (
            "100.00",
            "Subtotal: 100.00\nGST: 9.00\nTotal including GST, SGD: 109.00",
        ),
        (
            "1000.00",
            "Total excluding GST: 1000.00\nGST 9%: 90.00\nTotal including GST, SGD: 1090.00",
        ),
    ] {
        let number = invoice(
            &s,
            json!({"lines": [one("SHIRT-M", price, "SR")], "prices_include_tax": false}),
            price,
        );
        has(&text(&s, &number), &[&format!("\n\n{below}")]);
    }
}

/// With a discount on the order, the sum without GST stands after it: 1,199.00 less 109.00 is 1,090.00, of it 90.00 GST; and on prices
/// before GST 1,100.00 less 100.00, and 90.00 on it.
#[tokio::test]
async fn a_discount_on_a_tax_invoice() {
    let s = complete().await;
    for (n, (price, off, with_tax, below)) in [
        (
            "1199.00",
            "109.00",
            true,
            "Subtotal: 1199.00\nDiscount: -109.00\nTotal including GST, SGD: 1090.00\nTotal excluding GST: 1000.00\nGST 9%: 90.00",
        ),
        (
            "1100.00",
            "100.00",
            false,
            "Subtotal: 1100.00\nDiscount: -100.00\nTotal excluding GST: 1000.00\nGST 9%: 90.00\nTotal including GST, SGD: 1090.00",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let number = invoice(
            &s,
            json!({"lines": [one("SHIRT-M", price, "SR")], "order_discount": off, "prices_include_tax": with_tax}),
            &format!("i{n}"),
        );
        has(&text(&s, &number), &[below]);
    }
}

/// "separately state the details and gross amount payable for each type of exempt, zero-rated, or other supply", and of what is
/// zero-rated "that GST is charged at 0%". Each line says which it is, in the words of its sum; the credit note does too. Only what the
/// paper holds is named.
#[tokio::test]
async fn other_supplies_are_stated_apart() {
    let s = complete().await;
    let mixed = invoice(
        &s,
        json!({"lines": [one("SHIRT-M", "1090.00", "SR"), one("SHIRT-L", "50.00", "ZR"), one("SHIRT-M", "20.00", "ES"),
                         one("SHIRT-L", "30.00", "ZR")]}),
        "mixed",
    );
    let said = text(&s, &mixed);
    has(
        &said,
        &[
            "Total including GST, SGD: 1190.00\nTotal excluding GST: 1100.00\nGST 9%: 90.00\n\
             Zero-rated supply, GST 0%: 80.00\nExempt supply: 20.00",
            "| 1 | 1090.00 | 9% | 1090.00\n",
            "| 1 | 50.00 | Zero-rated supply, GST 0% | 50.00\n",
            "| 1 | 20.00 | Exempt supply | 20.00\n",
            "| 1 | 30.00 | Zero-rated supply, GST 0% | 30.00\n",
        ],
    );
    let paged = page(&s, &mixed);
    for (sku, words) in [
        ("SHIRT-L", "Zero-rated supply, GST 0%"),
        ("SHIRT-M", "Exempt supply"),
    ] {
        assert!(
            paged
                .iter()
                .any(|row| row.contains(sku) && row.contains(words)),
            "{sku}: {paged:?}"
        );
    }
    let back = run(
        &s,
        "refund.record",
        json!({"of": mixed, "lines": [{"sku": "SHIRT-M", "quantity": "1", "line": 1}, {"sku": "SHIRT-L", "quantity": "1", "line": 2}], "restock": true}),
        "back",
    );
    has(
        &text(&s, back["document"].as_str().unwrap()),
        &[
            "| 1 | 1090.00 | 9% | 1090.00\n",
            "| 1 | 50.00 | Zero-rated supply, GST 0% | 50.00\n",
        ],
    );
    let alone = text(&s, &billed(&s, "1199.00", "alone"));
    assert!(
        !alone.contains("supply"),
        "nothing else was sold on it: {alone}"
    );
}

/// A registered shop's paper with no GST on it is the plain one: "A tax invoice does not need to be issued … For zero-rated supplies,
/// exempt supplies", and "price payable includes GST" would be untrue.
#[tokio::test]
async fn a_paper_without_gst_is_plain() {
    let s = registered().await;
    for (n, code) in ["ZR", "ES", "OS"].into_iter().enumerate() {
        for price in ["50.00", "1500.00"] {
            let number = invoice(
                &s,
                json!({"lines": [one("SHIRT-M", price, code)]}),
                &format!("i{n}-{price}"),
            );
            assert_eq!(drawn_by(&s, &number), "invoice", "{code} {price}");
        }
    }
    let sold = sale(&s, vec![one("SHIRT-M", "50.00", "ES")], "50.00", "s");
    assert_eq!(drawn_by(&s, &sold), "receipt");
    assert_eq!(
        drawn_by(&s, &given_back(&s, &sold, Some("50.00"), "r")),
        "refund"
    );
}

/// Over a thousand, and Amy's address nobody wrote down: no paper with a gap in it, the invoice untouched, and the way said. Set today it
/// is on the older invoice too.
#[tokio::test]
async fn a_full_invoice_needs_the_address() {
    let s = registered().await;
    let number = billed(&s, "1199.00", "i");
    let owner = s.service.credential.clone();
    let refused = not_drawn(&s, &owner, &number);
    assert_eq!(refused["code"], "refused", "{refused}");
    assert_eq!(refused["rule"]["id"], "template.field-missing", "{refused}");
    let words = refused["message"].as_str().unwrap();
    has(
        words,
        &[
            &number,
            "Tax Invoice",
            "the customer's address",
            "tql party update --code P-AMY --address <address> --effective-at ",
        ],
    );
    let kept = tql(&s, &["document", "get", "--number", &number]);
    assert_eq!(kept["document"]["status"], "issued", "{kept}");
    lives_at(&s, "P-AMY", "8 Queen Street, Singapore 188535", "amy");
    has(
        &text(&s, &number),
        &["Customer's address: 8 Queen Street, Singapore 188535"],
    );
    // under a thousand the authority asks for none
    let t = registered().await;
    assert_eq!(drawn_by(&t, &billed(&t, "109.00", "i")), "sg-simplified");
}

/// The shop's own address missing stops the two invoices and a full one's credit note, and names the setting. The number can't be missing:
/// a registration needs one. A receipt asks for no address, nor does what is given back of it: no till waits for one. The paper prints,
/// and the answer says it. The command that the refusal names gives the paper its address, on whatever day the paper is.
#[tokio::test]
async fn no_paper_without_the_shop_s_address() {
    let s = in_singapore().await;
    set(&s, "tax.registration_no", NUMBER, "2022-01-01");
    set(&s, "tax.registered", "true", "2022-01-01");
    lives_at(&s, "P-AMY", "8 Queen Street, Singapore 188535", "amy");
    let full = billed(&s, "1199.00", "i1");
    let owner = s.service.credential.clone();
    for number in [
        given_back(&s, &full, None, "r"),
        full,
        billed(&s, "109.00", "i2"),
    ] {
        let refused = not_drawn(&s, &owner, &number);
        assert_eq!(refused["rule"]["id"], "template.field-missing", "{refused}");
        has(
            refused["message"].as_str().unwrap(),
            &[
                "the seller's address",
                "tql setting set --code tax.business_address --value ",
            ],
        );
    }
    let march = json!({"party": "P-AMY", "effective_at": "2024-03-05T10:00:00+08:00"});
    let old = till(&s, "1199.00", march, "old");
    let refused = not_drawn(&s, &owner, &old);
    let sold = till(&s, "109.00", json!({}), "s");
    let back = given_back(&s, &sold, Some("109.00"), "sb");
    let papers = [(&sold, "sg-receipt"), (&back, "sg-credit-note-small")];
    for (number, template) in papers {
        assert_eq!(drawn_by(&s, number), template);
        let said = warned(&s, number);
        assert_eq!(said.len(), 1, "{template}: {said:?}");
        has(
            &said[0],
            &[
                "the seller's address",
                "tql setting set --code tax.business_address --value ",
            ],
        );
        assert!(
            !text(&s, number).contains("address"),
            "{template}: the paper is the customer's"
        );
    }
    // the refusal's own command, as it stands: from the old paper's day on, so on that paper and on today's
    let (_, way) = (refused["message"].as_str().unwrap())
        .split_once("Give it with tql ")
        .unwrap();
    let words: Vec<&str> = (way.split(' '))
        .map(|word| if word == "<address>" { ADDRESS } else { word })
        .collect();
    tql(&s, &words);
    has(&text(&s, &old), &["Seller's address: 1 Bugis Street"]);
    for (number, _) in papers {
        assert_eq!(warned(&s, number), Vec::<String>::new());
        has(&text(&s, number), &["Seller's address: 1 Bugis Street"]);
    }
}

/// Registered, with tax on the paper and no number on it: the answer says so each time, as text, as a page and at a terminal, until
/// the pack of papers is there. Nothing is said of a paper without tax, nor to who isn't registered, nor of a paper from before the
/// registration.
#[tokio::test]
async fn a_registered_shop_is_told_of_a_paper_without_its_number() {
    let fonts = || repository("crates/ledger-services/tests/fixtures/fonts");
    let s = in_singapore_with(fonts(), &[]).await;
    set(&s, "tax.registration_no", NUMBER, "2022-01-01");
    set(&s, "tax.registered", "true", "2022-01-01");
    let sold = till(&s, "109.00", json!({}), "s");
    assert_eq!(drawn_by(&s, &sold), "receipt");
    let said = warned(&s, &sold);
    assert_eq!(said.len(), 1, "{said:?}");
    has(
        &said[0],
        &[
            "registered for tax",
            "registration number",
            "pack of papers",
        ],
    );
    let program = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name("tql");
    let out = Command::new(program)
        .args([
            "document", "render", &sold, "--format", "text", "--output", "table",
        ])
        .env_clear()
        .env("LEDGER_URL", &s.service.url)
        .env("LEDGER_CREDENTIAL", &s.service.credential)
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&out.stdout).into_owned();
    has(
        &shown,
        &["Total, SGD: 109.00", "warning: ", "registration number"],
    );
    let exempt = sale(&s, vec![one("SHIRT-M", "50.00", "ES")], "50.00", "es");
    assert_eq!(warned(&s, &exempt), Vec::<String>::new());
    installed(&s.db, PAPERS);
    set(&s, "tax.business_address", ADDRESS, "2022-01-01");
    assert_eq!(drawn_by(&s, &sold), "sg-receipt");
    assert_eq!(warned(&s, &sold), Vec::<String>::new());
    // a receipt of the shop's own, before the country's: told, whatever pack it comes from
    let own = s.folder.join("own-receipt.toml");
    std::fs::write(
        &own,
        "[pack]\ncode = \"own-receipt\"\nkind = \"trade\"\nversion = \"1.0\"\npublisher = \"Bugis Shirts\"\n\
         requires = [{ code = \"sales\", version = \"1.x\" }]\n\n\
         [[templates]]\ncode = \"own-receipt\"\ndoc_types = [\"sale\"]\ncondition = \"true\"\norder = 1\ntitle = \"Thank you\"\n\
         header = [\"number\", \"date\"]\ncolumns = [\"description\", \"sku\", \"quantity\", \"unit_price\", \"line_total\"]\n\
         totals = [\"total\"]\n",
    )
    .unwrap();
    installed(&s.db, own.to_str().unwrap());
    assert_eq!(drawn_by(&s, &sold), "own-receipt");
    let said = warned(&s, &sold);
    assert_eq!(said.len(), 1, "{said:?}");
    has(&said[0], &["registration number", "own-receipt"]);
    let t = in_singapore_with(fonts(), &[]).await;
    set(&t, "tax.registered", "false", "2022-01-01");
    let plain = sale(&t, vec![one("SHIRT-M", "50.00", "NR")], "50.00", "s");
    assert_eq!(warned(&t, &plain), Vec::<String>::new());
    // the paper's own day counts: tax on it while nobody had said whether the shop is registered, and registered the day after
    let u = in_singapore_with(fonts(), &[]).await;
    let on = |day: &str| {
        let at = json!({"effective_at": format!("{day}T10:00:00+08:00")});
        till(&u, "109.00", at, day)
    };
    let before = on("2024-02-29");
    set(&u, "tax.registration_no", NUMBER, "2024-03-01");
    set(&u, "tax.registered", "true", "2024-03-01");
    let after = on("2024-03-01");
    for (number, warnings) in [(&before, 0), (&after, 1)] {
        has(&text(&u, number), &["Tax included: 9.00"]);
        assert_eq!(warned(&u, number).len(), warnings, "{number}");
    }
}

/// Who may not see the customer's name and address is told that, in the same words whether an address is there or not. What needs
/// neither prints for them, without the name.
#[tokio::test]
async fn a_reader_without_the_class() {
    let s = registered().await;
    for (n, (command, inputs)) in [
        ("actor.add", json!({"code": "lee", "kind": "person"})),
        (
            "role.add",
            json!({"code": "looks", "name": "Looks", "for_kind": "person"}),
        ),
        (
            "permission.set",
            json!({"role": "looks", "resource": "group:journal-read", "scope": "all"}),
        ),
        ("role.grant", json!({"actor": "lee", "role": "looks"})),
    ]
    .into_iter()
    .enumerate()
    {
        run(&s, command, inputs, &format!("lee-{n}"));
    }
    let lee = s.db.credential("lee").await;
    let full = billed(&s, "1199.00", "i1");
    let without = not_drawn(&s, &lee, &full);
    assert_eq!(without["rule"]["id"], "template.field-hidden", "{without}");
    has(
        without["message"].as_str().unwrap(),
        &["the customer's name", "ask someone who may"],
    );
    lives_at(&s, "P-AMY", "8 Queen Street, Singapore 188535", "amy");
    let with = not_drawn(&s, &lee, &full);
    assert_eq!(with["message"], without["message"]);
    assert_eq!(with["facts"], without["facts"]);
    let simple = billed(&s, "109.00", "i2");
    // a sale over a thousand to a name alone: a receipt to who may see that, and to who may not the same words as above
    let t = json!({"code": "P-BO", "kind": "person", "name": "Bo Lim", "roles": ["customer"]});
    run(&s, "party.add", t, "bo");
    let sold = till(&s, "1200.00", json!({"party": "P-BO"}), "s");
    assert_eq!(drawn_by(&s, &sold), "sg-receipt");
    let hidden = not_drawn(&s, &lee, &sold);
    assert_eq!(hidden["rule"]["id"], "template.field-hidden", "{hidden}");
    let drawn = tql_as(
        &s,
        &lee,
        &["document", "render", &simple, "--format", "text"],
    );
    let said = drawn["text"].as_str().unwrap();
    assert!(
        said.starts_with("Tax Invoice\n") && !said.contains("Amy"),
        "{said}"
    );
}

/// At the till: nobody named is a receipt at any price; a customer named gets one up to a thousand, and over it a tax invoice, where an
/// address or a UEN is known. A name alone gets the receipt and nobody waits; the invoice of the same customer stays strict.
#[tokio::test]
async fn a_walk_in_sale_over_a_thousand() {
    let s = complete().await;
    let amy = json!({"party": "P-AMY"});
    for (n, (price, more, template)) in [
        ("1500.00", json!({}), "sg-receipt"),
        ("1000.00", amy.clone(), "sg-receipt"),
        ("1000.01", amy, "sg-tax-invoice"),
    ]
    .into_iter()
    .enumerate()
    {
        let number = till(&s, price, more, &format!("s{n}"));
        assert_eq!(drawn_by(&s, &number), template, "{price}");
        text(&s, &number);
    }
    let s = registered().await;
    let owner = s.service.credential.clone();
    let sold = till(&s, "1200.00", json!({"party": "P-AMY"}), "s");
    assert_eq!(drawn_by(&s, &sold), "sg-receipt");
    has(&text(&s, &sold), &["Customer: Amy Tan"]);
    not_drawn(&s, &owner, &billed(&s, "1200.00", "i"));
    // with a UEN they may be registered: a tax invoice, and that needs the address
    run(
        &s,
        "party.update",
        json!({"code": "P-AMY", "uen": "53312345A"}),
        "uen",
    );
    let second = till(&s, "1200.00", json!({"party": "P-AMY"}), "s2");
    let refused = not_drawn(&s, &owner, &second);
    assert_eq!(refused["rule"]["id"], "template.field-missing", "{refused}");
    lives_at(&s, "P-AMY", "8 Queen Street, Singapore 188535", "amy");
    assert_eq!(drawn_by(&s, &second), "sg-tax-invoice");
}

/// A customer who asked to be forgotten: the shop has to keep its tax invoices and credit notes, so they print, with everything but who
/// it was; and nobody is sent to write down an address that is refused.
#[tokio::test]
async fn an_erased_customer_s_papers_still_print() {
    let s = complete().await;
    let full = billed(&s, "1199.00", "i");
    let credit = given_back(&s, &full, None, "r");
    run(&s, "party.redact", json!({"code": "P-AMY"}), "erase");
    for (number, title) in [(&full, "Tax Invoice"), (&credit, "Credit Note")] {
        let (said, paged) = (text(&s, number), page(&s, number).join("\n"));
        assert!(said.starts_with(title), "{said}");
        has(
            &said,
            &[
                "Customer: [redacted]\nCustomer's address: [redacted]",
                NUMBER,
                "Total including GST, SGD: 1199.00\nTotal excluding GST: 1100.00\nGST 9%: 99.00",
            ],
        );
        for gone in ["Amy", "Queen Street"] {
            assert!(
                !said.contains(gone) && !paged.contains(gone),
                "{gone}: {said}"
            );
        }
    }
    // one who never gave an address: nobody can be asked for it now
    let t = registered().await;
    let without = billed(&t, "1199.00", "i");
    run(&t, "party.redact", json!({"code": "P-AMY"}), "erase");
    has(&text(&t, &without), &["Customer's address: [redacted]"]);
}

/// An address given with a slip is put right on the papers printed with it, by the command the refusal named: from the paper's moment, or
/// from the customer's first day where the paper is older than that. What was said since stays.
#[tokio::test]
async fn a_slip_in_an_address_is_put_right() {
    for earlier in [false, true] {
        let s = registered().await;
        // only a sale can be of another day. With a UEN its customer may be registered: a tax invoice, and that waits for the address
        let (who, number) = if earlier {
            let ben = json!({"code": "P-BEN", "kind": "person", "name": "Ben Lim", "roles": ["customer"], "uen": "53312345A"});
            run(&s, "party.add", ben, "ben");
            let sold = json!({"party": "P-BEN", "effective_at": "2024-03-05T10:00:00+08:00"});
            ("P-BEN", till(&s, "1199.00", sold, "i"))
        } else {
            ("P-AMY", billed(&s, "1199.00", "i"))
        };
        let refused = not_drawn(&s, &s.service.credential, &number);
        let (_, way) = refused["message"]
            .as_str()
            .unwrap()
            .split_once("Give it with tql ")
            .unwrap();
        let give = |address: &str| {
            let words: Vec<&str> = way
                .split(' ')
                .map(|word| if word == "<address>" { address } else { word })
                .collect();
            tql(&s, &words);
        };
        // given without the command, so from the moment it was typed: the paper takes the first there is
        lives_at(&s, who, "8 Quene Street", "slip");
        has(&text(&s, &number), &["Customer's address: 8 Quene Street"]);
        // put right by it, and once more: the last word counts
        for right in ["8 Queen Street", "9 Queen Street"] {
            give(right);
            let said = text(&s, &number);
            has(&said, &[&format!("Customer's address: {right}")]);
        }
        // the slip still stands from the moment it was typed: without the command, once more, for the next papers
        let shirt = json!({"party": who, "lines": [one("SHIRT-M", "1199.00", "SR")]});
        let next = invoice(&s, shirt.clone(), "next");
        has(&text(&s, &next), &["Customer's address: 8 Quene Street"]);
        lives_at(&s, who, "9 Queen Street", "for-today");
        let after = invoice(&s, shirt, "after");
        has(&text(&s, &after), &["Customer's address: 9 Queen Street"]);
    }
}

/// A business that keeps addresses already, in a field of the same name, type and class: the pack takes it as it is, and the papers find
/// what is in it. Another type or class is refused before anything is made, and says what differs.
#[tokio::test]
async fn an_address_field_of_its_own() {
    let fonts = || repository("crates/ledger-services/tests/fixtures/fonts");
    let s = in_singapore_with(fonts(), &[]).await;
    let field = |class: &str| json!({"record_type": "party", "name": "address", "data_type": "text", "field_class": class});
    run(&s, "field.add", field("personal"), "own");
    lives_at(&s, "P-AMY", "8 Queen Street, Singapore 188535", "amy");
    let done = pack_said(&s.db, &["install", PAPERS]);
    has(&done.1, &["field party.address: there already, kept"]);
    assert!(done.0, "{}", done.1);
    registers(&s);
    has(
        &text(&s, &billed(&s, "1199.00", "i")),
        &["Customer's address: 8 Queen Street, Singapore 188535"],
    );
    let t = in_singapore_with(fonts(), &[]).await;
    run(&t, "field.add", field("public"), "own");
    let refused = pack_said(&t.db, &["install", PAPERS]);
    assert!(!refused.0, "{}", refused.1);
    has(
        &refused.1,
        &[
            "party.address",
            "it is there already, and its field class is public, not personal",
            "tql field rename",
        ],
    );
}

/// The credit note says the number and day of what it corrects: both notes of one tax invoice of another day, and a sale's to nobody named, which needs no
/// customer.
#[tokio::test]
async fn a_credit_note_names_its_invoice() {
    let s = complete().await;
    let full = till(
        &s,
        "2398.00",
        json!({"lines": [{"sku": "SHIRT-M", "quantity": "2", "unit_price": "1199.00", "tax_code": "SR"}],
               "party": "P-AMY", "effective_at": "2024-02-01T10:00:00+08:00"}),
        "i",
    );
    for key in ["r1", "r2"] {
        let note = text(&s, &given_back(&s, &full, Some("1199.00"), key));
        has(
            &note,
            &[
                "Credit Note\n",
                &format!("Refund of: {full} of 2024-02-01"),
                "GST 9%: 99.00",
            ],
        );
    }
    let sold = till(&s, "109.00", json!({}), "s");
    let note = text(&s, &given_back(&s, &sold, Some("109.00"), "r3"));
    has(&note, &["Credit Note\n", &format!("Refund of: {sold} of ")]);
    assert!(!note.contains("Customer"), "{note}");
}

/// What comes back of a small sale to a name alone gets its credit note at once, without an address. That of a full tax invoice waits for
/// the address, as the invoice does, also for a small part of it.
#[tokio::test]
async fn a_credit_note_waits_only_where_its_invoice_did() {
    let s = registered().await;
    let sold = till(&s, "40.00", json!({"party": "P-AMY"}), "s");
    let back = given_back(&s, &sold, Some("40.00"), "r");
    let note = text(&s, &back);
    has(
        &note,
        &[
            "Credit Note\n",
            &sold,
            NUMBER,
            "Customer: Amy Tan",
            "GST 9%: 3.30",
        ],
    );
    assert!(!note.contains("Customer's address"), "{note}");
    let owner = s.service.credential.clone();
    let lines = json!([
        one("SHIRT-M", "1100.00", "SR"),
        one("SHIRT-L", "50.00", "SR")
    ]);
    let full = invoice(&s, json!({"lines": lines}), "i");
    let part = run(
        &s,
        "refund.record",
        json!({"of": full, "lines": [{"sku": "SHIRT-L", "quantity": "1"}], "restock": true}),
        "part",
    );
    let part = part["document"].as_str().unwrap();
    let refused = not_drawn(&s, &owner, part);
    assert_eq!(refused["rule"]["id"], "template.field-missing", "{refused}");
    lives_at(&s, "P-AMY", "8 Queen Street, Singapore 188535", "amy");
    for (number, template) in [(part, "sg-credit-note"), (&back, "sg-credit-note-small")] {
        assert_eq!(drawn_by(&s, number), template);
        has(
            &text(&s, number),
            &["Customer's address: 8 Queen Street, Singapore 188535"],
        );
    }
}

/// An exchange is two papers: the credit note of what came back, and the receipt of what went out.
#[tokio::test]
async fn an_exchange_prints_two() {
    let s = complete().await;
    let sold = till(&s, "109.00", json!({}), "s");
    let swapped = run(
        &s,
        "exchange.record",
        json!({"of": sold, "returns": [{"sku": "SHIRT-M", "quantity": "1"}], "lines": [one("SHIRT-L", "218.00", "SR")],
               "payments": [{"method": "cash", "amount": "109.00"}]}),
        "x",
    );
    let back = text(&s, swapped["refund"].as_str().unwrap());
    has(
        &back,
        &["Credit Note\n", "SHIRT-M | 1 | 109.00 | 9% | 109.00", &sold],
    );
    let out = text(&s, swapped["sale"].as_str().unwrap());
    has(&out, &["Receipt\n", "SHIRT-L | 1 | 218.00 | 218.00"]);
}

/// SGP-007 on paper: what was sold before the registration is plain and says nothing of GST, also when it is printed later.
#[tokio::test]
async fn registered_from_1_march() {
    let s = in_singapore().await;
    set(&s, "tax.registered", "false", "2020-01-01");
    let on = |day: &str, code: &str, key: &str| {
        till(
            &s,
            "109.00",
            json!({"lines": [one("SHIRT-M", "109.00", code)], "effective_at": format!("{day}T10:00:00+08:00")}),
            key,
        )
    };
    let before = on("2024-02-29", "NR", "before");
    set(&s, "tax.business_address", ADDRESS, "2024-03-01");
    set(&s, "tax.registration_no", NUMBER, "2024-03-01");
    set(&s, "tax.registered", "true", "2024-03-01");
    let after = on("2024-03-01", "SR", "after");
    let sold = given_back(&s, &before, Some("109.00"), "back");
    // what comes back of it today had no GST, so its paper has none
    for number in [&before, &sold] {
        let said = text(&s, number);
        for word in FORBIDDEN {
            assert!(!said.to_lowercase().contains(word), "{word}: {said}");
        }
        assert!(!said.contains(NUMBER), "{said}");
    }
    assert_eq!(drawn_by(&s, &after), "sg-receipt");
    has(&text(&s, &after), &[NUMBER]);
}

/// A registration that has ended since: the paper of a day when it stood is as it was.
#[tokio::test]
async fn a_registration_that_ended_leaves_its_papers() {
    let s = in_singapore().await;
    set(&s, "tax.business_address", ADDRESS, "2024-03-01");
    set(&s, "tax.registration_no", NUMBER, "2024-03-01");
    set(&s, "tax.registered", "true", "2024-03-01");
    let sold = till(
        &s,
        "109.00",
        json!({"lines": [one("SHIRT-M", "109.00", "SR")], "effective_at": "2024-03-01T10:00:00+08:00"}),
        "sold",
    );
    set(&s, "tax.registered", "false", "2025-01-01");
    assert_eq!(drawn_by(&s, &sold), "sg-receipt");
    has(&text(&s, &sold), &[NUMBER]);
}

/// Not registered: none of the plain papers says anything of GST, though the pack is there, its number and its address too.
#[tokio::test]
async fn not_registered_says_nothing_of_gst() {
    let s = in_singapore().await;
    set(&s, "tax.business_address", ADDRESS, "2022-01-01");
    set(&s, "tax.registration_no", NUMBER, "2022-01-01");
    set(&s, "tax.registered", "false", "2022-01-01");
    let sold = sale(&s, vec![one("SHIRT-M", "1500.00", "NR")], "1500.00", "s");
    let owed = invoice(&s, json!({"lines": [one("SHIRT-M", "1500.00", "NR")]}), "i");
    let back = given_back(&s, &sold, Some("1500.00"), "r");
    for number in [&sold, &owed, &back] {
        for said in [text(&s, number), page(&s, number).join("\n")] {
            for word in FORBIDDEN {
                assert!(!said.to_lowercase().contains(word), "{word}: {said}");
            }
            assert!(!said.contains(NUMBER), "{said}");
        }
    }
}

/// A number or an address changed later: an old tax invoice shows those of its day. The customer's address too: that day's, and only where
/// that day had none the first after it.
#[tokio::test]
async fn what_stood_on_that_day() {
    let s = registered().await;
    let old = till(
        &s,
        "1199.00",
        json!({"party": "P-AMY", "effective_at": "2024-03-05T10:00:00+08:00"}),
        "old",
    );
    set(&s, "tax.registration_no", "M29999999X", "2025-01-01");
    set(&s, "tax.business_address", "2 New Road", "2025-01-01");
    lives_at(&s, "P-AMY", "3 First Road", "a1");
    let now = billed(&s, "1199.00", "now");
    lives_at(&s, "P-AMY", "4 Second Road", "a2");
    has(
        &text(&s, &old),
        &[NUMBER, "1 Bugis Street", "Customer's address: 3 First Road"],
    );
    let later = text(&s, &now);
    has(
        &later,
        &["M29999999X", "Seller's address: 2 New Road", "3 First Road"],
    );
    assert!(!later.contains(NUMBER), "{later}");
}

/// Three pens at 1.28, a line each: 0.36 and 4.20 by the line, 0.35 and 4.19 by the paper. The paper prints what was booked, and adds up.
#[tokio::test]
async fn both_rounding_methods() {
    for (method, tax, total) in [("line", "0.36", "4.20"), ("document", "0.35", "4.19")] {
        let s = in_singapore().await;
        set(&s, "tax.rounding", method, "2022-01-01");
        registers(&s);
        let pen = one("SHIRT-M", "1.28", "SR");
        let number = invoice(
            &s,
            json!({"lines": [pen, pen, pen], "prices_include_tax": false}),
            "pens",
        );
        has(
            &text(&s, &number),
            &[&format!(
                "Subtotal: 3.84\nGST: {tax}\nTotal including GST, SGD: {total}"
            )],
        );
    }
}

/// A tax invoice voided keeps its number and says so, in its text and across its page.
#[tokio::test]
async fn a_voided_tax_invoice_says_so() {
    let s = complete().await;
    let number = billed(&s, "1199.00", "i");
    run(&s, "invoice.void", json!({"invoice": number}), "v");
    has(&text(&s, &number), &["Tax Invoice\nVOID ", &number]);
    has(&page(&s, &number).join("\n"), &["VOID ", "Tax Invoice"]);
}

/// One line in the log for one reading of a customer's name and address; none for a paper that names nobody.
#[tokio::test]
async fn the_read_is_logged_once() {
    let s = complete().await;
    let full = billed(&s, "1199.00", "i");
    let nobody = till(&s, "109.00", json!({}), "s");
    let logged = async || -> i64 {
        sqlx::query_scalar(
            "select count(*) from control.access_log where what = 'read-personal' and subject = 'party P-AMY'",
        )
        .fetch_one(&s.db.owner)
        .await
        .unwrap()
    };
    let before = logged().await;
    drawn_by(&s, &full);
    assert_eq!(logged().await, before + 1);
    drawn_by(&s, &nobody);
    assert_eq!(logged().await, before + 1);
}

/// Forty lines and a long name and address: every line is there, and the totals.
#[tokio::test]
async fn long_names_and_forty_lines() {
    let s = registered().await;
    let long = "Tan Ah Kow Brothers and Sons Trading and General Import-Export Company (Singapore) Private Limited";
    // more than six lines of half a page, and none of it cut
    let address = format!(
        "10 Anson Road, #26-04 International Plaza, {}Singapore 079903",
        "the third door behind the second lift lobby, ".repeat(9)
    );
    run(
        &s,
        "party.add",
        json!({"code": "P-LONG", "kind": "organisation", "name": long, "roles": ["customer"],
               "address": address}),
        "long",
    );
    let lines: Vec<Value> = (0..40)
        .map(|n| {
            let mut line = one("SHIRT-M", &format!("{}.00", 101 + n), "SR");
            line["quantity"] = json!("0.5");
            line
        })
        .collect();
    let number = invoice(&s, json!({"party": "P-LONG", "lines": lines}), "i");
    let rows = page(&s, &number);
    let said = rows.join("\n");
    assert_eq!(
        rows.iter()
            .filter(|row| row.contains("Linen shirt, M, navy"))
            .count(),
        40,
        "{said}"
    );
    has(
        &said,
        &[
            "Private Limited",
            "079903",
            "Total including GST, SGD",
            "page 2 of ",
        ],
    );
    text(&s, &number);
}

/// The papers' pack before the Sales pack, whose papers they are, is refused with the reason; the Sales pack's plain ones come back
/// when it goes.
#[tokio::test]
async fn the_papers_come_after_the_sales_pack() {
    let s = business(
        repository("crates/ledger-services/tests/fixtures/fonts"),
        &["packs/country/sg-1.1.toml"],
    )
    .await;
    let (done, said) = pack_said(&s.db, &["install", PAPERS]);
    assert!(!done, "{said}");
    has(&said, &["it requires sales 1.x: it is not installed"]);
    let s = in_singapore().await;
    set(&s, "tax.registration_no", NUMBER, "2022-01-01");
    set(&s, "tax.registered", "true", "2022-01-01");
    let number = till(&s, "109.00", json!({}), "s");
    assert_eq!(drawn_by(&s, &number), "sg-receipt");
    pack(&s.db, &["remove", "sg-papers"]);
    assert_eq!(drawn_by(&s, &number), "receipt");
}

/// The guides said that our papers don't show the number yet. They do now, and both name the pack that brings them.
#[test]
fn the_guides_name_the_pack() {
    for page in [
        "docs/OPERATING.md",
        "docs/SHOP-DAY.md",
        "docs/SHOP-ONLINE.md",
    ] {
        let said = std::fs::read_to_string(repository(page)).unwrap();
        for gone in [
            "don't show your GST number",
            "don't show your GST registration number",
            "prints its receipts elsewhere",
            "Print those elsewhere",
        ] {
            assert!(!said.contains(gone), "{page}: {gone}");
        }
        assert!(said.contains("packs/country/sg-papers-1.1.toml"), "{page}");
    }
}

/// The papers an answer says are waiting, by their numbers: each with its words and the last day to issue it.
fn waiting(answer: &Value) -> Vec<(String, String, Option<String>)> {
    let of = |one: &Value, name: &str| one[name].as_str().map(str::to_string);
    let mut found: Vec<_> = answer["warnings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|one| one["warning"] == "paper.waits")
        .map(|one| {
            let (number, said) = (of(one, "document"), of(one, "message"));
            (number.unwrap(), said.unwrap(), of(one, "issue_by"))
        })
        .collect();
    found.sort();
    found
}

/// The whole answer to the owner, who is served.
fn told(s: &Shop, command: &str, inputs: Value, key: &str) -> Value {
    let (status, answer) = answered(s, &s.service.credential, command, inputs, key);
    assert_eq!(status, "200", "{command} {key}: {answer}");
    answer
}

fn to_amy(price: &str) -> Value {
    json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [one("SHIRT-M", price, "SR")]})
}

/// Thirty days after the paper's own.
async fn thirty_days_on(s: &Shop, number: &str) -> Option<String> {
    sqlx::query_scalar(
        "select to_char((effective_at at time zone 'Asia/Singapore')::date + 30, 'YYYY-MM-DD') from kernel.document where number = $1",
    )
    .bind(number)
    .fetch_one(&s.db.owner)
    .await
    .unwrap()
}

/// A tax invoice to a customer whose address nobody wrote down: booked, and the answer says at once what the print would refuse, in its
/// words, and by when it has to be issued. Sent again it says so still; with the address no more. Nothing personal is told, so no read of
/// it is logged.
#[tokio::test]
async fn an_invoice_says_at_once_that_its_paper_waits() {
    let s = registered().await;
    let logged = async || -> i64 {
        sqlx::query_scalar("select count(*) from control.access_log where what = 'read-personal'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap()
    };
    let before = logged().await;
    let answer = told(&s, "invoice.issue", to_amy("1199.00"), "i");
    let number = answer["result"]["document"].as_str().unwrap().to_string();
    assert_eq!(logged().await, before);
    let by = thirty_days_on(&s, &number).await;
    let owner = s.service.credential.clone();
    let refused = not_drawn(&s, &owner, &number)["message"].clone();
    let said = refused.as_str().unwrap().to_string();
    assert_eq!(
        waiting(&answer),
        [(number.clone(), said.clone(), by.clone())]
    );
    has(
        &said,
        &[
            "Tax Invoice needs the customer's address",
            &format!("It has to be issued by {}, within 30 days", by.unwrap()),
            "tql party update --code P-AMY --address <address>",
        ],
    );
    let again = told(&s, "invoice.issue", to_amy("1199.00"), "i");
    assert_eq!(waiting(&again), waiting(&answer), "{again}");
    lives_at(&s, "P-AMY", "8 Queen Street, Singapore 188535", "amy");
    let again = told(&s, "invoice.issue", to_amy("1199.00"), "i");
    assert!(waiting(&again).is_empty(), "{again}");
}

/// Nothing is said where the paper can be printed, or isn't there: up to a thousand, a receipt, one that is only tried, one voided since,
/// a shop that isn't registered.
#[tokio::test]
async fn a_paper_that_needs_nothing_is_not_spoken_of() {
    let s = registered().await;
    let small = told(&s, "invoice.issue", to_amy("1000.00"), "small");
    assert!(waiting(&small).is_empty(), "{small}");
    let sold = json!({"location": "LOC-BUGIS", "party": "P-AMY", "lines": [one("SHIRT-M", "1200.00", "SR")],
                      "payments": [{"method": "cash", "amount": "1200.00"}]});
    let sold = told(&s, "sale.record", sold, "sold");
    assert!(
        waiting(&sold).is_empty(),
        "a name alone gets a receipt: {sold}"
    );
    let tried = told(&s, "invoice.issue?dry_run=true", to_amy("1199.00"), "tried");
    assert!(waiting(&tried).is_empty(), "{tried}");
    let full = told(&s, "invoice.issue", to_amy("1199.00"), "full");
    assert_eq!(waiting(&full).len(), 1, "{full}");
    let number = full["result"]["document"].clone();
    run(&s, "invoice.void", json!({"invoice": number}), "void");
    let again = told(&s, "invoice.issue", to_amy("1199.00"), "full");
    assert!(waiting(&again).is_empty(), "{again}");
    let plain = in_singapore().await;
    set(&plain, "tax.registered", "false", "2022-01-01");
    let mut lines = to_amy("1199.00");
    lines["lines"][0]["tax_code"] = json!("NR");
    let answer = told(&plain, "invoice.issue", lines, "i");
    assert!(waiting(&answer).is_empty(), "{answer}");
}

/// A sale over a thousand to a customer with a UEN is a tax invoice, what comes back of it a credit note: each says that it waits, the
/// exchange both. A credit note has no days to keep.
#[tokio::test]
async fn a_sale_a_refund_and_an_exchange_say_it_too() {
    let s = registered().await;
    let uen = json!({"code": "P-AMY", "uen": "53312345A"});
    run(&s, "party.update", uen, "uen");
    let sale = |key: &str| {
        let sold = json!({"location": "LOC-BUGIS", "party": "P-AMY", "lines": [one("SHIRT-M", "1200.00", "SR")],
                          "payments": [{"method": "cash", "amount": "1200.00"}]});
        let answer = told(&s, "sale.record", sold, key);
        let number = answer["result"]["document"].as_str().unwrap().to_string();
        (number, waiting(&answer))
    };
    let (first, said) = sale("s1");
    let by = thirty_days_on(&s, &first).await;
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!((&said[0].0, &said[0].2), (&first, &by));
    let back = json!({"of": first, "lines": [{"sku": "SHIRT-M", "quantity": "1"}], "restock": true,
                      "payments": [{"method": "cash", "amount": "1200.00"}]});
    let back = told(&s, "refund.record", back, "back");
    let said = waiting(&back);
    assert_eq!(said.len(), 1, "{back}");
    assert_eq!(back["result"]["document"], json!(said[0].0));
    has(&said[0].1, &["Credit Note needs the customer's address"]);
    assert_eq!(said[0].2, None);
    let (second, _) = sale("s2");
    let swap = json!({"of": second, "returns": [{"sku": "SHIRT-M", "quantity": "1"}],
                      "lines": [one("SHIRT-L", "1200.00", "SR")], "payments": [{"method": "cash", "amount": "0.00"}]});
    let swapped = told(&s, "exchange.record", swap, "swap");
    let numbers: Vec<String> = waiting(&swapped).into_iter().map(|one| one.0).collect();
    let mut both = [&swapped["result"]["refund"], &swapped["result"]["sale"]]
        .map(|number| number.as_str().unwrap().to_string());
    both.sort();
    assert_eq!(numbers, both, "{swapped}");
}

/// The shop's own address, which nobody set: the invoice says it, with the setting. A receipt waits for none, and the till isn't told at
/// every sale.
#[tokio::test]
async fn the_shop_s_own_address_is_said_with_the_invoice() {
    let s = in_singapore().await;
    set(&s, "tax.registration_no", NUMBER, "2022-01-01");
    set(&s, "tax.registered", "true", "2022-01-01");
    let answer = told(&s, "invoice.issue", to_amy("109.00"), "i");
    let said = waiting(&answer);
    assert_eq!(said.len(), 1, "{answer}");
    has(
        &said[0].1,
        &[
            "the seller's address",
            "tql setting set --code tax.business_address",
        ],
    );
    let sold = json!({"location": "LOC-BUGIS", "lines": [one("SHIRT-M", "109.00", "SR")],
                      "payments": [{"method": "cash", "amount": "109.00"}]});
    let sold = told(&s, "sale.record", sold, "s");
    assert!(waiting(&sold).is_empty(), "{sold}");
}

/// Who issues it and may not see customers' names hears what the print would tell them, the same whether an address is there or not. One
/// who only asks hears nothing, as nothing is booked; who says yes to it does.
#[tokio::test]
async fn who_may_not_see_it_and_who_says_yes() {
    let s = registered().await;
    for (n, (command, inputs)) in [
        ("actor.add", json!({"code": "lee", "kind": "person"})),
        ("actor.add", json!({"code": "kim", "kind": "person"})),
        ("role.add", json!({"code": "bills", "name": "Bills"})),
        ("role.add", json!({"code": "asks", "name": "Asks first"})),
        (
            "permission.set",
            json!({"role": "bills", "resource": "command:invoice.issue", "scope": "all"}),
        ),
        (
            "permission.set",
            json!({"role": "asks", "resource": "command:invoice.issue", "scope": "all", "propose": true}),
        ),
        ("role.grant", json!({"actor": "lee", "role": "bills", "units": ["ROOT"]})),
        ("role.grant", json!({"actor": "kim", "role": "asks", "units": ["ROOT"]})),
    ]
    .into_iter()
    .enumerate()
    {
        run(&s, command, inputs, &format!("who-{n}"));
    }
    let (lee, kim) = (s.db.credential("lee").await, s.db.credential("kim").await);
    let (status, asked) = answered(&s, &kim, "invoice.issue", to_amy("1199.00"), "asked");
    assert_ne!(status, "200", "{asked}");
    assert!(waiting(&asked).is_empty(), "{asked}");
    let request = asked["error"]["facts"]["request"].clone();
    let yes = told(&s, "approval.approve", json!({"request": request}), "yes");
    let said = waiting(&yes);
    assert_eq!(said.len(), 1, "{yes}");
    has(&said[0].1, &["needs the customer's address"]);
    let words = |key: &str| {
        let (status, answer) = answered(&s, &lee, "invoice.issue", to_amy("1199.00"), key);
        assert_eq!(status, "200", "{answer}");
        let said = waiting(&answer);
        assert_eq!(said.len(), 1, "{answer}");
        said[0].1.replace(&said[0].0, "")
    };
    let without = words("without");
    has(&without, &["which you may not see", "within 30 days"]);
    lives_at(&s, "P-AMY", "8 Queen Street, Singapore 188535", "amy");
    assert_eq!(words("with"), without);
}

/// A shop with the papers' first version hears what its paper needs; the days come with the upgrade.
#[tokio::test]
async fn an_upgrade_brings_the_days() {
    let fonts = repository("crates/ledger-services/tests/fixtures/fonts");
    let s = in_singapore_with(fonts, &["packs/country/sg-papers-1.0.toml"]).await;
    registers(&s);
    let said = waiting(&told(&s, "invoice.issue", to_amy("1199.00"), "i"));
    assert_eq!((said.len(), &said[0].2), (1, &None), "{said:?}");
    assert!(!said[0].1.contains("has to be issued"), "{said:?}");
    let (done, words) = pack_said(&s.db, &["upgrade", PAPERS]);
    assert!(done, "{words}");
    let said = waiting(&told(&s, "invoice.issue", to_amy("1199.00"), "i"));
    assert_eq!(said[0].2, thirty_days_on(&s, &said[0].0).await);
}

/// Where a shop's owner got stuck on the guides: money that moves without a sale, the code of a line, the GST in a platform's fees, the
/// key on a machine of one's own. The walk runs the commands; what stands beside them is asked here.
#[test]
fn the_guides_say_what_an_owner_meets() {
    let page = |name: &str| std::fs::read_to_string(repository(name)).unwrap();
    // at a terminal it is a table
    for name in ["README.md", "docs/SHOP-DAY.md"] {
        assert!(!page(name).contains("Every answer is JSON"), "{name}");
    }
    has(
        &page("docs/SHOP-DAY.md"),
        &[
            "`tax_code=SR` on each line you sell",
            "[over https](OPERATING.md#over-https-for-the-shops-other-machines)",
            "PayNow is `method=paynow`",
            "--line account=RECEIVED-NOT-BILLED,amount_minor=66000,currency=SGD,party=ORCHARD",
        ],
    );
    has(
        &page("docs/SHOP-ONLINE.md"),
        &[
            "tql setting set --code sales.fee_tax_code --value TX",
            "`export_tax_code:ZR;`",
            "each payout that is planned and not sent yet",
            "add it to `BANK`, not to the platform's figure",
        ],
    );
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

/// The same for the papers of a registered shop, each of its five: a long name and address beside the number, a line of each kind, forty
/// lines, one voided.
#[tokio::test]
#[ignore]
async fn registered_papers_to_look_at() {
    let to = PathBuf::from(std::env::var("LEDGER_PAPERS_TO").expect("a folder to write to"));
    let fonts = std::env::var("LEDGER_PAPERS_FONTS").expect("fonts");
    let s = in_singapore_with(fonts.into(), &[PAPERS]).await;
    registers(&s);
    run(
        &s,
        "party.add",
        json!({"code": "P-LONG", "kind": "organisation", "roles": ["customer"],
               "name": "Tan Ah Kow Brothers and Sons Trading and General Import-Export Company (Singapore) Private Limited",
               "address": "10 Anson Road, #26-04 International Plaza, the third door behind the second lift lobby, Singapore 079903"}),
        "long",
    );
    let keep = |number: &str, name: &str| {
        let file = to.join(name);
        let file = file.to_str().unwrap();
        tql(&s, &["document", "render", number, "--file", file]);
    };
    let full = invoice(
        &s,
        json!({"party": "P-LONG", "lines": [one("SHIRT-M", "1090.00", "SR"), one("SHIRT-L", "50.00", "ZR"), one("SHIRT-L", "20.00", "ES")]}),
        "full",
    );
    keep(&full, "tax-invoice.pdf");
    keep(&given_back(&s, &full, None, "full-back"), "credit-note.pdf");
    keep(&billed(&s, "109.00", "small"), "simplified-invoice.pdf");
    let sold = till(&s, "109.00", json!({}), "sold");
    keep(&sold, "receipt.pdf");
    keep(
        &given_back(&s, &sold, Some("109.00"), "sold-back"),
        "credit-note-small.pdf",
    );
    // forty halves are twenty shirts, and some are sold already
    run(
        &s,
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
               "lines": [{"sku": "SHIRT-M", "quantity": "40", "unit_cost": "20.00"}]}),
        "more",
    );
    let lines: Vec<Value> = (0..40)
        .map(|n| {
            let mut line = one("SHIRT-M", &format!("{}.00", 101 + n), "SR");
            line["quantity"] = json!("0.5");
            line
        })
        .collect();
    let many = invoice(&s, json!({"party": "P-LONG", "lines": lines}), "many");
    keep(&many, "tax-invoice-of-forty-lines.pdf");
    let voided = invoice(
        &s,
        json!({"party": "P-LONG", "lines": [one("SHIRT-M", "1199.00", "SR")]}),
        "void",
    );
    run(&s, "invoice.void", json!({"invoice": voided}), "voided");
    keep(&voided, "tax-invoice-voided.pdf");
}
