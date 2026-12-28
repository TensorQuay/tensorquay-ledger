//! The GST return (milestone M8, task 7a, change 4; SGP-001 and 002): the boxes of some months from the papers' own lines, what to enter on
//! the authority's form, and what stands in no box, said. The figures are worked out by hand, on paper, in the comments beside them.
//! Written before the return.
mod support;

use ledger_api::{CommandRequest, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install, upgrade};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;

const SG: &str = "country/sg-1.2.toml";
const STOCK: &str = "domain/stock-1.4.toml";
const SALES: &str = "domain/sales-1.5.toml";

fn pack_text(path: &str) -> String {
    std::fs::read_to_string(format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR")))
        .unwrap_or_else(|problem| panic!("{path}: {problem}"))
}

fn manifest(path: &str) -> Manifest {
    Manifest::parse(&pack_text(path)).unwrap()
}

fn modules() -> Arc<Modules> {
    Arc::new(
        Modules::new(vec![
            Box::new(ledger_mod_stock::Stock),
            Box::new(ledger_mod_sales::Sales),
        ])
        .unwrap(),
    )
}

async fn run(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Reply {
    let who = Principal {
        actor: actor.into(),
        kind: "person".into(),
        on_behalf_of: None,
    };
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap(),
        reason: None,
        source: None,
        state_token: None,
    };
    g.run_as(&who, command, &request, Some(key), false).await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, "owner", command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

struct Shop {
    db: TestDb,
    g: Gate,
}

async fn business(country: &str) -> Shop {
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
    assert!(init.status.success());
    let installer = Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    for path in [country, STOCK, SALES] {
        let done = install(&installer, &manifest(path), false, None).await;
        assert!(
            matches!(done, Outcome::Installed { .. }),
            "{path}: {done:?}"
        );
    }
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    Shop { db, g }
}

/// A shop on Singapore's pack with a hundred bags, received on 1 December 2023 at 20.00. Nothing is said of a registration yet.
async fn shop() -> Shop {
    shop_on(SG).await
}

async fn shop_on(country: &str) -> Shop {
    let s = business(country).await;
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.shipping_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.receivable_account", "RECEIVABLE"),
        ("sales.method.cash", "CASH"),
        ("sales.method.card", "PLATFORM-CLEARING"),
        ("sales.payout_clearing_account", "PLATFORM-CLEARING"),
        ("sales.payout_account", "BANK"),
        ("sales.fee_account", "FEES"),
        ("sales.fee_tax_code", "TX"),
    ] {
        let set = json!({"code": code, "value": value, "valid_from": "2022-01-01"});
        ok(&s.g, "setting.set", set, code).await;
    }
    let place = json!({"code": "LOC-BUGIS", "name": "Bugis", "kind": "shop"});
    ok(&s.g, "location.add", place, "l").await;
    let bag = json!({"code": "BAG", "name": "Bag", "kind": "good", "variants": [{"sku": "BAG-1"}]});
    ok(&s.g, "item.add", bag, "i").await;
    for (code, role) in [("P-SUPPLY", "supplier"), ("P-AMY", "customer")] {
        let party = json!({"code": code, "kind": "organisation", "name": code, "roles": [role]});
        ok(&s.g, "party.add", party, code).await;
    }
    let goods = json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY", "effective_at": at("2023-12-01"),
                       "lines": [{"sku": "BAG-1", "quantity": "100", "unit_cost": "20.00"}]});
    ok(&s.g, "stock.receive", goods, "goods").await;
    s
}

/// Registered or not from a day, with its number when it is.
async fn registered(s: &Shop, is: bool, from: &str) {
    if is {
        let number =
            json!({"code": "tax.registration_no", "value": "M21234567K", "valid_from": from});
        ok(&s.g, "setting.set", number, &format!("number-{from}")).await;
    }
    let set = json!({"code": "tax.registered", "value": is.to_string(), "valid_from": from});
    ok(&s.g, "setting.set", set, &format!("registered-{from}")).await;
}

fn at(day: &str) -> String {
    format!("{day}T12:00:00+08:00")
}

/// Bags sold on a day, each line its price with GST and its code; paid by card.
async fn sells(s: &Shop, day: &str, lines: &[(&str, &str)], key: &str) -> String {
    let cents = |amount: &str| amount.replace('.', "").parse::<i64>().unwrap();
    let total: i64 = lines.iter().map(|(price, _)| cents(price)).sum();
    let lines: Vec<Value> = lines
        .iter()
        .map(|(price, code)| json!({"sku": "BAG-1", "quantity": "1", "unit_price": price, "tax_code": code}))
        .collect();
    let inputs = json!({"location": "LOC-BUGIS", "effective_at": at(day), "lines": lines,
                        "payments": [{"method": "card", "amount": format!("{}.{:02}", total / 100, total % 100)}]});
    ok(&s.g, "sale.record", inputs, key).await["document"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn gives_back(s: &Shop, of: &str, day: &str, price: &str, key: &str) -> String {
    let back = json!({"of": of, "restock": true, "effective_at": at(day), "lines": [{"sku": "BAG-1", "quantity": "1"}],
                      "payments": [{"method": "card", "amount": price}]});
    ok(&s.g, "refund.record", back, key).await["document"]
        .as_str()
        .unwrap()
        .to_string()
}

/// An online order of 109.00 and its payout with a fee of 10.90.
async fn pays_a_fee(s: &Shop, sold_on: &str, paid_on: &str) {
    let online = json!({"location": "LOC-BUGIS", "source": "shopee", "outside_ref": "1001", "effective_at": at(sold_on),
                        "lines": [{"sku": "BAG-1", "quantity": "1", "unit_price": "109.00", "tax_code": "SR"}],
                        "payments": [{"method": "card", "amount": "109.00"}]});
    ok(&s.g, "sale.record", online, "online").await;
    let paid = json!({"reference": "PO-1", "paid_on": paid_on, "net": "98.10", "source": "shopee",
                      "transactions": [{"kind": "charge", "order": "1001", "amount": "109.00", "fee": "10.90"}]});
    ok(&s.g, "payout.record", paid, "payout").await;
}

async fn read(s: &Shop, actor: &str, inputs: Value) -> Reply {
    let who = Principal {
        actor: actor.into(),
        kind: "person".into(),
        on_behalf_of: None,
    };
    s.g.read_as(&who, "taxreturn.get", inputs.as_object().unwrap())
        .await
}

async fn the_return(s: &Shop, period: &str) -> Value {
    let reply = read(s, "owner", json!({"period": period})).await;
    assert!(reply.is_ok(), "{period}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn the_box<'a>(answer: &'a Value, number: &str) -> &'a Value {
    let lines = answer["lines"].as_array().unwrap();
    let found = lines.iter().find(|line| line["box"] == number);
    found.unwrap_or_else(|| panic!("box {number}: {answer}"))
}

/// What a box holds exactly, in cents, and what is typed into the form.
fn held(answer: &Value, number: &str) -> (i64, String) {
    let line = the_box(answer, number);
    let exact = line["exact_minor"]
        .as_i64()
        .unwrap_or_else(|| panic!("{line}"));
    (
        exact,
        line["enter"].as_str().unwrap_or_default().to_string(),
    )
}

fn boxes(answer: &Value, expected: &[(&str, i64, &str)]) {
    for (number, exact, enter) in expected {
        assert_eq!(
            held(answer, number),
            (*exact, enter.to_string()),
            "box {number}: {answer}"
        );
    }
}

/// What stands in no box, by what it is.
fn apart<'a>(answer: &'a Value, what: &str) -> Option<&'a Value> {
    answer["apart"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["what"] == what)
}

fn refused_by(reply: &Reply, rule: &str) -> String {
    let e = reply
        .error_body()
        .unwrap_or_else(|| panic!("{rule}: {reply:?}"));
    assert_eq!(e.rule.as_ref().unwrap().id, rule, "{e:?}");
    e.message.clone()
}

const QUARTER: &str = "2023-11..2024-01";

/// The quarter worked out on paper: 8 % until New Year, 9 % after it; a refund at its sale's own rate; every kind of supply; a fee.
async fn a_quarter() -> Shop {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let old = sells(&s, "2023-12-31", &[("108.00", "SR")], "old").await; // 100.00 and 8.00
    pays_a_fee(&s, "2024-01-01", "2024-01-20").await; // 100.00 and 9.00; the fee 10.00 and 0.90
    let mixed = [
        ("54.50", "SR"),
        ("30.55", "ZR"),
        ("20.45", "ES"),
        ("10.00", "OS"),
    ];
    sells(&s, "2024-01-02", &mixed, "mixed").await; // 50.00 and 4.50
    gives_back(&s, &old, "2024-01-05", "108.00", "back").await; // -100.00 and -8.00
    for n in 0..3 {
        sells(&s, "2024-01-08", &[("10.01", "SR")], &format!("small-{n}")).await; // 9.18 and 0.83
    }
    s
}

/// SGP-001. The tax is the papers' own, 15.99: worked out again from the sum it would be 15.98. The form wants no cents but in boxes 6 to 8,
/// and adds box 4 from what was entered: 177 + 30 + 20, not 228.54 without its cents.
#[tokio::test]
async fn sgp_001_a_quarter_by_hand() {
    let s = a_quarter().await;
    let answer = the_return(&s, QUARTER).await;
    boxes(
        &answer,
        &[
            ("1", 17754, "177"),
            ("2", 3055, "30"),
            ("3", 2045, "20"),
            ("4", 22854, "227"),
            ("5", 1000, "10"),
            ("6", 1599, "15.99"),
            ("7", 90, "0.90"),
            ("8", 1509, "15.09"),
            ("13", 23854, "238"),
        ],
    );
    assert_eq!(
        (&answer["from"], &answer["to"]),
        (&json!("2023-11-01"), &json!("2024-01-31"))
    );
    assert_eq!(answer["file_by"], "2024-02-29");
    let text = answer["text"].as_str().unwrap();
    for said in [
        "files nothing",
        "Keep a copy of what you filed",
        "Not reviewed by a qualified accountant",
        "177.54",
        "227",
        "29 February 2024",
    ] {
        assert!(text.contains(said), "{said}: {text}");
    }
}

/// The papers behind each box add up to it, a refund below zero; each is there with its day.
#[tokio::test]
async fn the_papers_behind_a_box() {
    let s = a_quarter().await;
    let answer = the_return(&s, QUARTER).await;
    for (number, column, papers) in [
        ("1", "value_minor", 7),
        ("6", "tax_minor", 7),
        ("2", "value_minor", 1),
        ("7", "tax_minor", 1),
    ] {
        let reply = read(&s, "owner", json!({"period": QUARTER, "box": number})).await;
        let rows = reply.result_value().unwrap()["papers"]
            .as_array()
            .unwrap()
            .clone();
        let sum: i64 = rows.iter().map(|row| row[column].as_i64().unwrap()).sum();
        assert_eq!(sum, held(&answer, number).0, "box {number}: {rows:?}");
        assert_eq!(rows.len(), papers, "box {number}: {rows:?}");
        assert_eq!(the_box(&answer, number)["papers"], papers);
        assert!(
            rows.iter()
                .all(|row| row["document"].is_string() && row["day"].is_string())
        );
    }
}

/// Boxes for schemes and reverse charge are named as not covered, each with why: never 0, never "No" in the owner's name.
#[tokio::test]
async fn what_is_not_covered_is_not_nought() {
    let s = a_quarter().await;
    let answer = the_return(&s, QUARTER).await;
    for number in [
        "9", "10", "11", "12", "14", "15", "16", "17", "18", "19", "20", "21",
    ] {
        let line = the_box(&answer, number);
        assert!(
            line["not_covered"]
                .as_str()
                .is_some_and(|why| !why.is_empty()),
            "{line}"
        );
        assert!(
            line["exact_minor"].is_null() && line["enter"].is_null(),
            "{line}"
        );
    }
}

/// SGP-002: "less than $5" is neither paid nor refunded, on either side of nought; five dollars are.
#[tokio::test]
async fn sgp_002_net_gst_under_five_dollars() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let under = sells(&s, "2024-01-10", &[("60.43", "SR")], "under").await; // 4.99
    sells(&s, "2024-04-10", &[("60.55", "SR")], "five").await; // 5.00
    gives_back(&s, &under, "2024-07-10", "60.43", "back").await; // -4.99
    for (period, exact, enter, small) in [
        ("2024-01..2024-03", 499, "4.99", true),
        ("2024-04..2024-06", 500, "5.00", false),
        ("2024-07..2024-09", -499, "-4.99", true),
    ] {
        let answer = the_return(&s, period).await;
        boxes(&answer, &[("8", exact, enter)]);
        let note = the_box(&answer, "8")["note"].as_str().unwrap_or_default();
        assert_eq!(
            note.contains("not carried forward"),
            small,
            "{period}: {note}"
        );
    }
    // below zero a box has its minus; box 13 takes none
    let answer = the_return(&s, "2024-07..2024-09").await;
    boxes(&answer, &[("1", -5544, "-55"), ("4", -5544, "-55")]);
    let revenue = the_box(&answer, "13");
    assert_eq!(revenue["exact_minor"], -5544, "{revenue}");
    assert!(revenue["enter"].is_null(), "{revenue}");
    assert!(
        revenue["note"].as_str().unwrap().contains("no negative"),
        "{revenue}"
    );
}

/// Registered from 15 February: the return begins that day. What was sold before stands in no box, revenue neither.
#[tokio::test]
async fn registered_in_the_middle_of_a_quarter() {
    let s = shop().await;
    registered(&s, false, "2022-01-01").await;
    registered(&s, true, "2024-02-15").await;
    let before = sells(&s, "2024-02-14", &[("109.00", "NR")], "before").await;
    sells(&s, "2024-02-15", &[("109.00", "SR")], "after").await;
    gives_back(&s, &before, "2024-03-01", "109.00", "back").await; // what had no GST comes back with none
    let answer = the_return(&s, "2024-01..2024-03").await;
    assert_eq!(
        (&answer["from"], &answer["to"]),
        (&json!("2024-02-15"), &json!("2024-03-31"))
    );
    boxes(
        &answer,
        &[
            ("1", 10000, "100"),
            ("4", 10000, "100"),
            ("6", 900, "9.00"),
            ("8", 900, "9.00"),
        ],
    );
    let left = apart(&answer, "left-out").unwrap();
    assert_eq!(
        (&left["codes"], &left["papers"]),
        (&json!(["NR"]), &json!(1)),
        "{left}"
    );
    let none = read(&s, "owner", json!({"period": "2023-10..2023-12"})).await;
    assert!(refused_by(&none, "taxreturn.not-registered").contains("2024-02-15"));
}

/// GST charged before the registration is in no box: it is owed to the authority another way, and said with its papers. The shop sold
/// with GST before anybody had said whether it is registered.
#[tokio::test]
async fn gst_charged_before_the_registration() {
    let s = shop().await;
    let wrong = sells(&s, "2024-02-01", &[("218.00", "SR")], "wrong").await;
    pays_a_fee(&s, "2024-02-02", "2024-02-10").await; // 9.00 charged on the order, 0.90 paid on the fee
    registered(&s, true, "2024-02-15").await;
    sells(&s, "2024-02-15", &[("109.00", "SR")], "right").await;
    let answer = the_return(&s, "2024-01..2024-03").await;
    boxes(
        &answer,
        &[
            ("1", 10000, "100"),
            ("6", 900, "9.00"),
            ("13", 10000, "100"),
        ],
    );
    let charged = apart(&answer, "before-registration").unwrap();
    assert_eq!(
        (&charged["tax_minor"], &charged["papers"]),
        (&json!(2700), &json!(2)),
        "{charged}"
    );
    // what was paid isn't set off against what was charged: one is owed, the other may be claimed
    let paid = apart(&answer, "bought-before-registration").unwrap();
    assert_eq!(
        (&paid["tax_minor"], &paid["papers"]),
        (&json!(90), &json!(1)),
        "{paid}"
    );
    assert!(
        answer["text"].as_str().unwrap().contains(&wrong),
        "{answer}"
    );
    // undone after the registration: its GST never was in a box, and leaves none now
    let undone = json!({"event": wrong, "effective_at": at("2024-03-01")});
    ok(&s.g, "event.reverse", undone, "undone").await;
    let answer = the_return(&s, "2024-01..2024-03").await;
    boxes(&answer, &[("1", 10000, "100"), ("6", 900, "9.00")]);
    // it is taken off what was charged before the registration, not named as a sale with a code no box knows
    let charged = apart(&answer, "before-registration").unwrap();
    assert_eq!(charged["tax_minor"], 900, "{charged}");
    assert!(apart(&answer, "in-no-box").is_none(), "{answer}");
}

/// The registration ends on 15 March: the return ends with it, and says that a final one asks for more. A credit given afterwards for
/// what was sold with GST is in no return by itself.
#[tokio::test]
async fn the_last_return() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    registered(&s, false, "2024-03-16").await;
    let sold = sells(&s, "2024-03-15", &[("109.00", "SR")], "last").await;
    sells(&s, "2024-03-16", &[("109.00", "NR")], "after").await;
    gives_back(&s, &sold, "2024-03-20", "109.00", "back").await;
    let answer = the_return(&s, "2024-01..2024-03").await;
    assert_eq!(answer["to"], "2024-03-15");
    boxes(
        &answer,
        &[
            ("1", 10000, "100"),
            ("6", 900, "9.00"),
            ("13", 10000, "100"),
        ],
    );
    let after = apart(&answer, "after-registration").unwrap();
    assert_eq!(after["tax_minor"], -900, "{after}");
    assert!(answer["text"].as_str().unwrap().contains("F8"), "{answer}");
}

/// A fee whose GST isn't claimed is in neither box 5 nor 7, and is named; a fee without GST at 0% is a taxable purchase.
#[tokio::test]
async fn a_purchase_that_can_t_be_claimed() {
    for (code, five, seven, named) in [("BL", 0, 0, true), ("ZP", 1090, 0, false)] {
        let s = shop().await;
        registered(&s, true, "2022-01-01").await;
        let fees = json!({"code": "sales.fee_tax_code", "value": code, "valid_from": "2024-01-01"});
        ok(&s.g, "setting.set", fees, "fees").await;
        pays_a_fee(&s, "2024-01-05", "2024-01-20").await;
        let answer = the_return(&s, QUARTER).await;
        assert_eq!(
            (held(&answer, "5").0, held(&answer, "7").0),
            (five, seven),
            "{code}"
        );
        let left = apart(&answer, "left-out").is_some_and(|one| one["codes"] == json!([code]));
        assert_eq!(left, named, "{code}: {answer}");
    }
}

/// Nothing goes missing without a word: money put on the tax accounts by hand, goods that came in with no tax code, and a code of the
/// shop's own that no box knows.
#[tokio::test]
async fn what_stands_in_no_box_is_said() {
    let s = a_quarter().await;
    let bill = json!({"kind": "money", "effective_at": at("2024-01-12"), "lines": [
        {"account": "FEES", "amount_minor": 5000, "currency": "SGD"},
        {"account": "GST-INPUT", "amount_minor": 450, "currency": "SGD"},
        {"account": "BANK", "amount_minor": -5450, "currency": "SGD"}]});
    ok(&s.g, "journal.post", bill, "bill").await;
    let answer = the_return(&s, QUARTER).await;
    boxes(&answer, &[("7", 90, "0.90")]);
    let by_hand = apart(&answer, "journals-on-tax-accounts").unwrap();
    assert_eq!(
        (
            &by_hand["input_minor"],
            &by_hand["output_minor"],
            &by_hand["papers"]
        ),
        (&json!(450), &json!(0), &json!(1))
    );
    let goods = apart(&answer, "without-code").unwrap();
    assert_eq!(
        (&goods["value_minor"], &goods["papers"]),
        (&json!(200000), &json!(1)),
        "{goods}"
    );
    let left = apart(&answer, "left-out").unwrap();
    assert_eq!(
        (&left["codes"], &left["value_minor"]),
        (&json!(["OS"]), &json!(1000)),
        "{left}"
    );
    // a code of its own
    own_code(&s, "XX").await;
    sells(&s, "2024-01-25", &[("40.00", "XX")], "own").await;
    let answer = the_return(&s, QUARTER).await;
    let unknown = apart(&answer, "in-no-box").unwrap();
    assert_eq!(
        (&unknown["codes"], &unknown["value_minor"]),
        (&json!(["XX"]), &json!(4000)),
        "{unknown}"
    );
    // every line with a code is in a box or named
    let value =
        |what: &str| apart(&answer, what).map_or(0, |one| one["value_minor"].as_i64().unwrap());
    let all: i64 = sqlx::query_scalar(
        "select sum(l.total_minor - coalesce(l.tax_minor, 0) )::bigint from kernel.document_line l join kernel.document d on d.id = l.document_id \
          where d.doc_type = 'sale' and l.tax_code is not null",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    let back = 10000;
    assert_eq!(
        held(&answer, "4").0 + value("left-out") + value("in-no-box"),
        all - back
    );
}

/// A day's takings of 500.00 entered by hand, the GST in them forgotten: in box 13 and in no other, so the return names them, with their
/// number. A sale with its code is not named so, and undone they are gone.
#[tokio::test]
async fn takings_by_hand_are_named() {
    let s = a_quarter().await;
    assert!(apart(&the_return(&s, QUARTER).await, "without-tax").is_none());
    let takings = json!({"kind": "money", "effective_at": at("2024-01-12"), "lines": [
        {"account": "CASH", "amount_minor": 50000, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -50000, "currency": "SGD"}]});
    let paper = ok(&s.g, "journal.post", takings, "takings").await["document"].clone();
    let answer = the_return(&s, QUARTER).await;
    boxes(&answer, &[("1", 17754, "177"), ("13", 73854, "738")]);
    let named = apart(&answer, "without-tax").unwrap();
    assert_eq!(
        (
            &named["box"],
            &named["value_minor"],
            &named["papers"],
            &named["documents"]
        ),
        (&json!("13"), &json!(50000), &json!(1), &json!([paper])),
        "{named}"
    );
    let text = answer["text"].as_str().unwrap();
    assert!(text.contains("500.00, in box 13 only"), "{text}");
    let undone = json!({"event": "takings", "effective_at": at("2024-01-12")});
    ok(&s.g, "event.reverse", undone, "undone").await;
    let answer = the_return(&s, QUARTER).await;
    assert!(apart(&answer, "without-tax").is_none(), "{answer}");
}

/// A sales code the business made itself, without a rate.
async fn own_code(s: &Shop, code: &str) {
    let mut tx = s.db.owner.begin().await.unwrap();
    sqlx::query(
        "select set_config('ledger.business_id', (select id::text from foundation.business), true)",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query("select kernel.define_tax_code($1)")
        .bind(json!({"code": code, "name": "Of our own", "applies_to": "sale"}))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

/// A return is of the whole business: who sees one shop is refused, not shown a part.
#[tokio::test]
async fn a_return_is_the_whole_business_s() {
    let s = a_quarter().await;
    ok(
        &s.g,
        "unit.add",
        json!({"code": "SHOP-B", "name": "B", "under": "ROOT"}),
        "u",
    )
    .await;
    ok(
        &s.g,
        "actor.add",
        json!({"code": "mia", "kind": "person"}),
        "mia",
    )
    .await;
    ok(
        &s.g,
        "role.grant",
        json!({"actor": "mia", "role": "manager", "units": ["SHOP-B"]}),
        "g",
    )
    .await;
    refused_by(
        &read(&s, "mia", json!({"period": QUARTER})).await,
        "taxreturn.whole-business",
    );
}

/// Asked for days that are no whole months, for a box that isn't there or that no paper stands behind: refused in words, never answered
/// with nought.
#[tokio::test]
async fn what_can_t_be_asked() {
    let s = a_quarter().await;
    for (inputs, words) in [
        (json!({"period": "2024-01-15..2024-01-31"}), "whole months"),
        (json!({"period": "2023-01..2024-01"}), "twelve at most"),
        (json!({"period": QUARTER, "box": "22"}), "no box 22"),
        (json!({"period": QUARTER, "box": "9"}), "isn't covered"),
        (json!({"period": QUARTER, "box": "13"}), "from accounts"),
        (json!({"period": QUARTER, "box": "4"}), "other boxes"),
        (json!({"period": QUARTER, "code": "f7"}), "gst-f5"),
    ] {
        let reply = read(&s, "owner", inputs.clone()).await;
        let e = reply
            .error_body()
            .unwrap_or_else(|| panic!("{inputs}: {reply:?}"));
        assert!(e.message.contains(words), "{inputs}: {e:?}");
    }
    let one = json!({"period": QUARTER, "box": "1", "limit": 2});
    let reply = read(&s, "owner", one).await;
    let some = reply.result_value().unwrap();
    assert_eq!(some["papers"].as_array().unwrap().len(), 2, "{some}");
    assert!(
        some["warnings"][0].as_str().unwrap().contains("5 more"),
        "{some}"
    );
}

/// Registered, not, and registered again within the months: two returns, and no sum over both.
#[tokio::test]
async fn a_registration_with_a_gap_is_two_returns() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    registered(&s, false, "2024-02-01").await;
    registered(&s, true, "2024-03-01").await;
    let both = read(&s, "owner", json!({"period": "2024-01..2024-03"})).await;
    refused_by(&both, "taxreturn.two-registrations");
    assert_eq!(the_return(&s, "2024-01").await["to"], "2024-01-31");
    assert_eq!(the_return(&s, "2024-03").await["from"], "2024-03-01");
}

/// What was undone goes back on the day it was undone, in the box it stood in, and its paper is there twice.
#[tokio::test]
async fn what_is_undone_leaves_its_box() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let sold = sells(&s, "2024-01-10", &[("109.00", "SR")], "sold").await;
    let undone = json!({"event": sold, "effective_at": at("2024-01-12")});
    ok(&s.g, "event.reverse", undone, "undone").await;
    let answer = the_return(&s, "2024-01").await;
    boxes(&answer, &[("1", 0, "0"), ("6", 0, "0.00"), ("13", 0, "0")]);
    let reply = read(&s, "owner", json!({"period": "2024-01", "box": "1"})).await;
    let papers = reply.result_value().unwrap()["papers"].clone();
    let values: Vec<i64> = papers
        .as_array()
        .unwrap()
        .iter()
        .map(|paper| paper["value_minor"].as_i64().unwrap())
        .collect();
    assert_eq!(values, [10000, -10000], "{papers}");
    // each row knows its place among the events: what was recorded after a filing will be told by it
    let mut tx = s.db.owner.begin().await.unwrap();
    sqlx::query(
        "select set_config('ledger.business_id', (select id::text from foundation.business), true), set_config('ledger.scope', 'all', true)",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let places: Vec<Option<i64>> =
        sqlx::query_scalar("select event_seq from reporting.tax_line order by day")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
    assert!(
        places.len() == 2 && places[0].is_some() && places[0] < places[1],
        "{places:?}"
    );
}

/// A shop on the version before has no return and is told so; the upgrade brings it, for the months before the upgrade too.
#[tokio::test]
async fn an_upgrade_brings_the_return() {
    let s = shop_on("country/sg-1.1.toml").await;
    registered(&s, true, "2022-01-01").await;
    sells(&s, "2024-01-10", &[("109.00", "SR")], "sold").await;
    let none = read(&s, "owner", json!({"period": "2024-01"})).await;
    assert!(refused_by(&none, "taxreturn.none").contains("upgrade"));
    let installer = Gate::open_as_installer(s.db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let done = upgrade(&installer, &manifest(SG), false, None).await;
    assert!(
        !matches!(done, Outcome::Refused(_) | Outcome::Failed(_)),
        "{done:?}"
    );
    boxes(
        &the_return(&s, "2024-01").await,
        &[("1", 10000, "100"), ("6", 900, "9.00")],
    );
}

/// The text as its owner reads it: the months in words, where the papers are, what isn't covered in one line for each reason.
#[tokio::test]
async fn the_text_for_its_owner() {
    let s = a_quarter().await;
    let answer = the_return(&s, QUARTER).await;
    let text = answer["text"].as_str().unwrap();
    for said in [
        "GST return (F5): 1 November 2023 to 31 January 2024",
        "tql taxreturn get --period 2023-11..2024-01 --box 1",
        "1 receipt of goods",
        "9, 10, 18, 19, 20, 21: only under a scheme",
    ] {
        assert!(text.contains(said), "{said}: {text}");
    }
}

/// The version with the return is the one before it and the return, nothing else: an upgrade changes no rate, code, account or setting.
#[test]
fn the_new_version_only_adds_the_return() {
    let (mut new, old) = (manifest(SG), manifest("country/sg-1.1.toml"));
    let before = new.sections.len();
    new.sections.retain(|section| section.name != "tax_returns");
    assert_eq!(new.sections.len() + 1, before);
    assert_eq!(new.sections, old.sections);
}
