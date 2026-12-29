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

/// A delivery of bags at a place and time, each line its quantity, its cost before tax and its code.
fn goods(at: &str, lines: &[(&str, &str, Option<&str>)]) -> Value {
    let lines: Vec<Value> = lines
        .iter()
        .map(|(quantity, cost, code)| {
            let mut line = json!({"sku": "BAG-1", "quantity": quantity, "unit_cost": cost});
            if let Some(code) = code {
                line["tax_code"] = json!(code);
            }
            line
        })
        .collect();
    json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY", "effective_at": at, "lines": lines})
}

/// What a paper's entries moved on each money account, in cents.
async fn moved(s: &Shop, number: &Value) -> Vec<(String, i64)> {
    sqlx::query_as(
        "select a.code, sum(l.amount_minor)::bigint from kernel.document d join kernel.entry e on e.document_id = d.id \
           join kernel.entry_line l on l.entry_id = e.id join kernel.account a on a.id = l.account_id \
          where d.number = $1 and e.kind = 'money' group by a.code order by a.code",
    )
    .bind(number.as_str().unwrap())
    .fetch_all(&s.db.owner)
    .await
    .unwrap()
}

fn accounts(expected: &[(&str, i64)]) -> Vec<(String, i64)> {
    expected
        .iter()
        .map(|(account, minor)| (account.to_string(), *minor))
        .collect()
}

/// SGP-006. Who isn't registered gets nothing back: the GST is what the goods cost. A hundred at 20.00 lie there; ten more at 20.00 with
/// GST of 9% cost 218.00: on average 2,218.00 / 110 = 20.16.
#[tokio::test]
async fn sgp_006_not_registered_buys_with_gst() {
    let s = shop().await;
    registered(&s, false, "2022-01-01").await;
    let came = goods(&at("2024-01-12"), &[("10", "20.00", Some("TX"))]);
    let done = ok(&s.g, "stock.receive", came, "came").await;
    assert_eq!(
        moved(&s, &done["document"]).await,
        accounts(&[("INVENTORY", 21800), ("RECEIVED-NOT-BILLED", -21800)])
    );
    let line = &done["lines"][0];
    assert_eq!(
        (
            &line["value_minor"],
            &line["average_minor"],
            &line["tax_minor"],
            &line["tax_claimed"],
            &done["owed_minor"]
        ),
        (
            &json!(21800),
            &json!(2016),
            &json!(1800),
            &json!(false),
            &json!(21800)
        ),
        "{done}"
    );
}

/// Who is registered claims it: the goods cost what they cost, the GST waits on its account, the supplier is owed both. The return has it in
/// boxes 5 and 7, and counts only the first day's hundred bags as without a code.
#[tokio::test]
async fn a_registered_receipt_claims_its_gst() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let came = goods(&at("2024-01-12"), &[("10", "20.00", Some("TX"))]);
    let done = ok(&s.g, "stock.receive", came, "came").await;
    assert_eq!(
        moved(&s, &done["document"]).await,
        accounts(&[
            ("GST-INPUT", 1800),
            ("INVENTORY", 20000),
            ("RECEIVED-NOT-BILLED", -21800)
        ])
    );
    assert_eq!(
        (
            &done["lines"][0]["average_minor"],
            &done["lines"][0]["tax_claimed"],
            &done["owed_minor"]
        ),
        (&json!(2000), &json!(true), &json!(21800)),
        "{done}"
    );
    let answer = the_return(&s, QUARTER).await;
    boxes(
        &answer,
        &[
            ("5", 20000, "200"),
            ("7", 1800, "18.00"),
            ("8", -1800, "-18.00"),
        ],
    );
    let bare = apart(&answer, "without-code").unwrap();
    assert_eq!(
        (&bare["value_minor"], &bare["papers"]),
        (&json!(200000), &json!(1)),
        "{bare}"
    );
    assert!(apart(&answer, "journals-on-tax-accounts").is_none());
}

/// GST the authority lets nobody claim is part of the cost for a registered shop too, in no box and named.
#[tokio::test]
async fn a_blocked_receipt_costs_its_gst() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let came = goods(&at("2024-01-12"), &[("10", "20.00", Some("BL"))]);
    let done = ok(&s.g, "stock.receive", came, "came").await;
    assert_eq!(
        moved(&s, &done["document"]).await,
        accounts(&[("INVENTORY", 21800), ("RECEIVED-NOT-BILLED", -21800)])
    );
    let answer = the_return(&s, QUARTER).await;
    boxes(&answer, &[("5", 0, "0"), ("7", 0, "0.00")]);
    assert_eq!(
        apart(&answer, "left-out").unwrap()["codes"],
        json!(["BL"]),
        "{answer}"
    );
}

/// SGP-012. Three lines of 4.19 are 12.57, and 9% of that 1.13: line by line it would be 1.14, a cent more than on the invoice. The cents go
/// back over the lines, and the paper's lines add up to what is owed. An article typed in small letters is the same article.
#[tokio::test]
async fn sgp_012_one_rounding_for_a_delivery() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let mut came = goods(&at("2024-01-12"), &[("1", "4.19", Some("TX")); 3]);
    came["lines"][1]["sku"] = json!("bag-1");
    let done = ok(&s.g, "stock.receive", came, "came").await;
    let taxes: Vec<i64> = done["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["tax_minor"].as_i64().unwrap())
        .collect();
    assert_eq!(taxes, [38, 38, 37]);
    assert_eq!(done["owed_minor"], 1257 + 113);
    let paper: (i64, i64, i64, i64) = sqlx::query_as(
        "select d.total_minor, d.tax_minor, sum(l.total_minor)::bigint, sum(l.tax_minor)::bigint from kernel.document d \
           join kernel.document_line l on l.document_id = d.id where d.number = $1 group by d.total_minor, d.tax_minor",
    )
    .bind(done["document"].as_str().unwrap())
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(paper, (1370, 113, 1370, 113));
    // and each line of the paper names the article, the one in small letters too
    let named: Vec<Option<String>> = sqlx::query_scalar(
        "select v.sku from kernel.document d join kernel.document_line l on l.document_id = d.id \
           left join kernel.item_variant v on v.id = l.variant_id where d.number = $1 order by l.line_no",
    )
    .bind(done["document"].as_str().unwrap())
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(named.iter().flatten().collect::<Vec<_>>(), ["BAG-1"; 3]);
}

/// A delivery with several kinds of line: each code by itself. What is claimed goes to the tax account, what isn't into the cost of its own
/// line, and a line without a code is still counted by the return.
#[tokio::test]
async fn each_line_by_its_own_code() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let came = goods(
        &at("2024-01-12"),
        &[
            ("1", "100.00", Some("TX")),
            ("1", "50.00", Some("BL")),
            ("1", "30.00", Some("ZP")),
            ("1", "20.00", None),
        ],
    );
    let done = ok(&s.g, "stock.receive", came, "came").await;
    // 100.00 + 50.00 + 4.50 + 30.00 + 20.00 in goods, 9.00 claimed
    assert_eq!(
        moved(&s, &done["document"]).await,
        accounts(&[
            ("GST-INPUT", 900),
            ("INVENTORY", 20450),
            ("RECEIVED-NOT-BILLED", -21350)
        ])
    );
    let claimed: Vec<&Value> = done["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| &line["tax_claimed"])
        .collect();
    assert_eq!(
        claimed,
        [&json!(true), &json!(false), &json!(true), &Value::Null]
    );
    let answer = the_return(&s, QUARTER).await;
    boxes(&answer, &[("5", 13000, "130"), ("7", 900, "9.00")]);
    let bare = apart(&answer, "without-code").unwrap();
    assert_eq!(
        (&bare["value_minor"], &bare["papers"]),
        (&json!(202000), &json!(2)),
        "{bare}"
    );
}

/// The rate is that of the day the goods came, by the shop's own clock: half past eleven on New Year's Eve is 8%, an hour later 9%.
#[tokio::test]
async fn the_rate_of_the_day_they_came() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    for (moment, tax) in [
        ("2023-12-31T23:30:00+08:00", 800),
        ("2024-01-01T00:30:00+08:00", 900),
    ] {
        let came = goods(moment, &[("1", "100.00", Some("TX"))]);
        let done = ok(&s.g, "stock.receive", came, moment).await;
        assert_eq!(done["lines"][0]["tax_minor"], tax, "{moment}");
    }
}

/// Registered on 1 January: what came the day before isn't claimed, what comes that day is.
#[tokio::test]
async fn claimed_from_the_day_of_the_registration() {
    let s = shop().await;
    registered(&s, false, "2022-01-01").await;
    registered(&s, true, "2024-01-01").await;
    for (day, claimed) in [("2023-12-31", false), ("2024-01-01", true)] {
        let came = goods(&at(day), &[("1", "100.00", Some("TX"))]);
        let done = ok(&s.g, "stock.receive", came, day).await;
        assert_eq!(done["lines"][0]["tax_claimed"], claimed, "{day}");
    }
    let answer = the_return(&s, QUARTER).await;
    assert_eq!(answer["from"], "2024-01-01");
    boxes(&answer, &[("5", 10000, "100"), ("7", 900, "9.00")]);
    let paid = apart(&answer, "bought-before-registration").unwrap();
    assert_eq!(paid["tax_minor"], 800, "{paid}");
}

/// A code for sales, one nobody knows, and the one of who isn't registered: refused with what to do, and nothing has come in.
#[tokio::test]
async fn codes_that_are_not_for_what_is_bought() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    for (code, rule, says) in [
        ("SR", "stock.tax-code", "BL, TX, ZP"),
        ("XX", "stock.tax-code", "BL, TX, ZP"),
        ("NR", "tax.registered", "Leave the tax code out"),
    ] {
        let came = goods(
            &at("2024-01-12"),
            &[("1", "20.00", None), ("1", "20.00", Some(code))],
        );
        let reply = run(&s.g, "owner", "stock.receive", came, code).await;
        let why = refused_by(&reply, rule);
        assert!(
            why.contains("line 2") && why.contains(says),
            "{code}: {why}"
        );
    }
    let papers: i64 =
        sqlx::query_scalar("select count(*) from kernel.document where doc_type = 'stock_receipt'")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(papers, 1);
}

/// Undone and recorded again with the code, as OPERATING says: the first leaves the return, the second stands in it, on the same day.
#[tokio::test]
async fn a_code_forgotten_is_put_right() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let mut came = goods(&at("2024-01-12"), &[("10", "20.00", Some("BL"))]);
    came["delivery_ref"] = json!("DN-7");
    let first = ok(&s.g, "stock.receive", came.clone(), "first").await;
    let undone = json!({"event": first["document"], "effective_at": at("2024-01-12")});
    ok(&s.g, "event.reverse", undone, "undone").await;
    came["lines"][0]["tax_code"] = json!("TX");
    came["again"] = first["document"].clone();
    ok(&s.g, "stock.receive", came, "second").await;
    let answer = the_return(&s, QUARTER).await;
    boxes(&answer, &[("5", 20000, "200"), ("7", 1800, "18.00")]);
    assert!(apart(&answer, "left-out").is_none(), "{answer}");
    let value: i64 = sqlx::query_scalar(
        "select sum(l.amount_minor)::bigint from kernel.entry_line l join kernel.account a on a.id = l.account_id where a.code = 'INVENTORY'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(value, 220000);
}

/// What the goods of an article are worth in the books, in cents.
async fn worth(s: &Shop, sku: &str) -> i64 {
    sqlx::query_scalar(
        "select x.amount_minor from kernel.valuation x join kernel.item_variant v on v.id = x.variant_id where v.sku = $1",
    )
    .bind(sku)
    .fetch_one(&s.db.owner)
    .await
    .unwrap()
}

/// Ten at 100.00 with GST of 9%, five of them sold, the sale undone: nothing is to be put right. Where the GST isn't claimed they cost 109.00
/// each, and that is what was paid for them; where it is claimed, 100.00.
#[tokio::test]
async fn an_undoing_knows_what_was_paid_with_its_gst() {
    for (is, code, all) in [(false, "NR", 109000), (true, "SR", 100000)] {
        let s = shop().await;
        registered(&s, is, "2022-01-01").await;
        let cap =
            json!({"code": "CAP", "name": "Cap", "kind": "good", "variants": [{"sku": "CAP-1"}]});
        ok(&s.g, "item.add", cap, "cap").await;
        let mut came = goods(&at("2024-01-12"), &[("10", "100.00", Some("TX"))]);
        came["lines"][0]["sku"] = json!("CAP-1");
        ok(&s.g, "stock.receive", came, "came").await;
        let sale = json!({"location": "LOC-BUGIS", "effective_at": at("2024-01-13"),
                          "lines": [{"sku": "CAP-1", "quantity": "5", "unit_price": "200.00", "tax_code": code}],
                          "payments": [{"method": "card", "amount": "1000.00"}]});
        ok(&s.g, "sale.record", sale, "sold").await;
        assert_eq!(worth(&s, "CAP-1").await, all / 2, "{code}");
        let undone = ok(&s.g, "event.reverse", json!({"event": "sold"}), "undone").await;
        assert!(undone.get("put_right").is_none(), "{code}: {undone}");
        assert_eq!(worth(&s, "CAP-1").await, all, "{code}");
    }
}

/// One article in two lines of a delivery, one with GST that isn't claimed and one without a code: each line cost what it cost, whichever
/// comes first, 109.00 and 50.00. A sale undone, nothing is to be put right.
#[tokio::test]
async fn one_article_in_two_lines_each_with_its_own_tax() {
    let (with, without) = (("1", "100.00", Some("TX")), ("1", "50.00", None));
    for (lines, paid) in [
        ([with, without], [10900_i64, 5000]),
        ([without, with], [5000, 10900]),
    ] {
        let s = shop().await;
        registered(&s, false, "2022-01-01").await;
        let cap =
            json!({"code": "CAP", "name": "Cap", "kind": "good", "variants": [{"sku": "CAP-1"}]});
        ok(&s.g, "item.add", cap, "cap").await;
        let mut came = goods(&at("2024-01-12"), &lines);
        for line in came["lines"].as_array_mut().unwrap() {
            line["sku"] = json!("CAP-1");
        }
        ok(&s.g, "stock.receive", came, "came").await;
        let mut tx = s.db.owner.begin().await.unwrap();
        sqlx::query("select set_config('ledger.business_id', (select id::text from foundation.business), true)")
            .execute(&mut *tx)
            .await
            .unwrap();
        let costs: Vec<i64> = sqlx::query_scalar(
            "select p.unit_cost from kernel.item_variant v cross join lateral kernel.paid_for(v.id) p where v.sku = 'CAP-1' \
              order by p.entry_id, p.line_no",
        )
        .fetch_all(&mut *tx)
        .await
        .unwrap();
        tx.rollback().await.unwrap();
        assert_eq!(costs, paid);
        let sale = json!({"location": "LOC-BUGIS", "effective_at": at("2024-01-13"),
                          "lines": [{"sku": "CAP-1", "quantity": "1", "unit_price": "200.00", "tax_code": "NR"}],
                          "payments": [{"method": "card", "amount": "200.00"}]});
        ok(&s.g, "sale.record", sale, "sold").await;
        let undone = ok(&s.g, "event.reverse", json!({"event": "sold"}), "undone").await;
        assert!(undone.get("put_right").is_none(), "{undone}");
        assert_eq!(worth(&s, "CAP-1").await, 15900);
    }
}

/// The papers behind box 5 say from whom the goods came: the code, and an organisation's name. A person's name is personal: the accountant,
/// who doesn't hold that class, has the code alone, and who is told it is written down.
#[tokio::test]
async fn the_papers_behind_box_5_name_the_supplier() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    pays_a_fee(&s, "2024-01-01", "2024-01-20").await;
    let tan =
        json!({"code": "P-TAN", "kind": "person", "name": "Tan Mei Ling", "roles": ["supplier"]});
    ok(&s.g, "party.add", tan, "tan").await;
    for (supplier, day) in [("P-SUPPLY", "2024-01-12"), ("P-TAN", "2024-01-13")] {
        let mut came = goods(&at(day), &[("1", "20.00", Some("TX"))]);
        came["supplier"] = json!(supplier);
        ok(&s.g, "stock.receive", came, day).await;
    }
    ok(
        &s.g,
        "actor.add",
        json!({"code": "acct", "kind": "person"}),
        "acct",
    )
    .await;
    let grant = json!({"actor": "acct", "role": "accountant", "units": ["ROOT"]});
    ok(&s.g, "role.grant", grant, "g-acct").await;
    for (actor, tan, logged) in [
        ("acct", Value::Null, 0_i64),
        ("owner", json!("Tan Mei Ling"), 1),
    ] {
        let reply = read(&s, actor, json!({"period": QUARTER, "box": "5"})).await;
        assert!(reply.is_ok(), "{actor}: {reply:?}");
        let papers = &reply.result_value().unwrap()["papers"];
        let named: Vec<(&Value, &Value)> = papers
            .as_array()
            .unwrap()
            .iter()
            .map(|paper| (&paper["supplier"], &paper["supplier_name"]))
            .collect();
        assert_eq!(
            named,
            [
                (&json!("P-SUPPLY"), &json!("P-SUPPLY")),
                (&json!("P-TAN"), &tan),
                (&Value::Null, &Value::Null)
            ],
            "{actor}: {papers}"
        );
        let reads: i64 = sqlx::query_scalar(
            "select count(*) from control.access_log where subject like 'the suppliers behind box 5%'",
        )
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
        assert_eq!(reads, logged, "{actor}");
    }
}

/// What an answer warns of about a supplier's tax invoice, by its code.
fn warned(reply: &Reply) -> Vec<(String, String)> {
    assert!(reply.is_ok(), "{reply:?}");
    let of = |one: &Value, name: &str| one[name].as_str().unwrap_or_default().to_string();
    reply
        .warnings()
        .iter()
        .filter(|one| of(one, "warning").starts_with("stock.invoice"))
        .map(|one| (of(one, "warning"), of(one, "message")))
        .collect()
}

/// Says a receipt's tax invoice, as the owner.
async fn invoiced(s: &Shop, receipt: &Value, number: &str, day: &str, key: &str) -> Reply {
    let bill = json!({"receipt": receipt, "invoice": number, "invoiced_on": day});
    run(&s.g, "owner", "stock.invoice", bill, key).await
}

/// SGP-013. Goods of New Year's Eve whose tax invoice is of New Year's Day: until somebody says so their GST is in December's return, which
/// names them; from then on in January's, at December's rate. A receipt whose GST nobody may claim isn't asked about.
#[tokio::test]
async fn sgp_013_the_invoice_s_day_is_the_day_it_is_claimed() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let came = goods(&at("2023-12-31"), &[("10", "20.00", Some("TX"))]);
    let came = ok(&s.g, "stock.receive", came, "came").await["document"].clone();
    let blocked = goods(&at("2023-12-31"), &[("1", "20.00", Some("BL"))]);
    ok(&s.g, "stock.receive", blocked, "blocked").await;
    let december = the_return(&s, "2023-12").await;
    boxes(&december, &[("5", 20000, "200"), ("7", 1600, "16.00")]);
    let named = apart(&december, "no-invoice").unwrap();
    assert_eq!(
        (
            &named["papers"],
            &named["value_minor"],
            &named["tax_minor"],
            &named["documents"]
        ),
        (&json!(1), &json!(20000), &json!(1600), &json!([came])),
        "{named}"
    );
    let asks = format!(
        "tql stock invoice --receipt {} --invoice",
        came.as_str().unwrap()
    );
    assert!(
        december["text"].as_str().unwrap().contains(&asks),
        "{december}"
    );

    let reply = invoiced(&s, &came, " INV-412 ", "2024-01-01", "bill").await;
    let told = warned(&reply);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].0, "stock.invoice-moves-tax");
    assert!(
        told[0].1.contains("2023-12-31") && told[0].1.contains("2024-01-01"),
        "{told:?}"
    );
    let result = reply.result_value().unwrap();
    assert_eq!(
        *result,
        json!({"document": came, "invoice": "INV-412", "invoiced_on": "2024-01-01"})
    );
    let december = the_return(&s, "2023-12").await;
    boxes(&december, &[("5", 0, "0"), ("7", 0, "0.00")]);
    let january = the_return(&s, "2024-01").await;
    boxes(&january, &[("5", 20000, "200"), ("7", 1600, "16.00")]);
    for answer in [&december, &january] {
        assert!(apart(answer, "no-invoice").is_none(), "{answer}");
    }
    let behind = read(&s, "owner", json!({"period": QUARTER, "box": "5"})).await;
    let papers = &behind.result_value().unwrap()["papers"];
    assert_eq!(papers.as_array().unwrap().len(), 1, "{papers}");
    let paper = &papers[0];
    assert_eq!(
        (
            &paper["document"],
            &paper["day"],
            &paper["invoice"],
            &paper["invoiced_on"],
            &paper["supplier"]
        ),
        (
            &came,
            &json!("2024-01-01"),
            &json!("INV-412"),
            &json!("2024-01-01"),
            &json!("P-SUPPLY")
        ),
        "{paper}"
    );
}

/// The invoice came with the goods, or before them: it is said with them, both its number and its day, and nothing is warned of.
#[tokio::test]
async fn the_invoice_is_said_with_the_goods() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let came = |invoice: Option<&str>, day: Option<&str>| {
        let mut came = goods(&at("2024-01-02"), &[("10", "20.00", Some("TX"))]);
        came["invoice"] = json!(invoice);
        came["invoiced_on"] = json!(day);
        came.as_object_mut()
            .unwrap()
            .retain(|_, value| !value.is_null());
        came
    };
    for (n, (invoice, day, why)) in [
        (Some("INV-1"), None, "go together"),
        (None, Some("2023-12-30"), "go together"),
        (Some("  "), Some("2023-12-30"), "is not text"),
        (
            Some("1".repeat(101).as_str()),
            Some("2023-12-30"),
            "the number on",
        ),
        (Some("INV-1"), Some("2099-01-01"), "still to come"),
    ]
    .into_iter()
    .enumerate()
    {
        let reply = run(
            &s.g,
            "owner",
            "stock.receive",
            came(invoice, day),
            &format!("no-{n}"),
        )
        .await;
        let said = &reply
            .error_body()
            .unwrap_or_else(|| panic!("{why}: {reply:?}"))
            .message;
        assert!(said.contains(why), "{why}: {said}");
    }
    let reply = run(
        &s.g,
        "owner",
        "stock.receive",
        came(Some("INV-1"), Some("2023-12-30")),
        "came",
    )
    .await;
    assert!(warned(&reply).is_empty());
    assert_eq!(
        reply.result_value().unwrap()["invoiced_on"],
        "2023-12-30",
        "{reply:?}"
    );
    boxes(
        &the_return(&s, "2023-12").await,
        &[("5", 20000, "200"), ("7", 1800, "18.00")],
    );
    boxes(&the_return(&s, "2024-01").await, &[("5", 0, "0")]);
}

/// Said again, the last one holds, and the goods are claimed once.
#[tokio::test]
async fn an_invoice_said_again_is_claimed_once() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let came = goods(&at("2024-01-02"), &[("10", "20.00", Some("TX"))]);
    let came = ok(&s.g, "stock.receive", came, "came").await["document"].clone();
    // in the same month as the goods: no return changes
    assert!(warned(&invoiced(&s, &came, "INV-1", "2024-01-05", "one").await).is_empty());
    // from January, where it stood until now, not from the day the goods came
    let told = warned(&invoiced(&s, &came, "INV-2", "2023-12-30", "two").await);
    assert!(
        told.len() == 1 && told[0].1.contains("2024-01-05"),
        "{told:?}"
    );
    boxes(&the_return(&s, "2024-01").await, &[("5", 0, "0")]);
    boxes(
        &the_return(&s, QUARTER).await,
        &[("5", 20000, "200"), ("7", 1800, "18.00")],
    );
    let kept: Vec<String> =
        sqlx::query_scalar("select number from kernel.purchase_invoice order by nth")
            .fetch_all(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(kept, ["INV-1", "INV-2"]);
}

/// Undone before the day of its invoice, both stand on the invoice's day; undone after it, the claim stays where it was and goes back on the
/// day of the undoing. What is undone takes no invoice any more.
#[tokio::test]
async fn undone_it_never_leaves_before_it_came() {
    for (invoice, undone_on, december, january) in [
        ("2024-01-05", "2023-12-31", 0, 0),
        ("2023-12-12", "2024-01-03", 20000, -20000),
    ] {
        let s = shop().await;
        registered(&s, true, "2022-01-01").await;
        let came = goods(&at("2023-12-10"), &[("10", "20.00", Some("TX"))]);
        let came = ok(&s.g, "stock.receive", came, "came").await["document"].clone();
        invoiced(&s, &came, "INV-1", invoice, "bill").await;
        let undone = json!({"event": came, "effective_at": at(undone_on)});
        ok(&s.g, "event.reverse", undone, "undone").await;
        for (month, value) in [("2023-12", december), ("2024-01", january)] {
            let answer = the_return(&s, month).await;
            assert_eq!(held(&answer, "5").0, value, "{invoice} {month}: {answer}");
        }
        let behind = read(&s, "owner", json!({"period": QUARTER, "box": "5"})).await;
        let papers = &behind.result_value().unwrap()["papers"];
        assert_eq!(papers.as_array().unwrap().len(), 2, "{papers}");
        let late = invoiced(&s, &came, "INV-2", "2024-01-06", "late").await;
        refused_by(&late, "stock.document-status");
    }
}

/// Goods without an invoice's day that were undone a month later are named in the month they came, and not where they left.
#[tokio::test]
async fn undone_without_an_invoice_it_is_named_where_it_came() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let came = goods(&at("2023-12-10"), &[("10", "20.00", Some("TX"))]);
    let came = ok(&s.g, "stock.receive", came, "came").await["document"].clone();
    let undone = json!({"event": came, "effective_at": at("2024-01-04")});
    ok(&s.g, "event.reverse", undone, "undone").await;
    assert!(apart(&the_return(&s, "2023-12").await, "no-invoice").is_some());
    let january = the_return(&s, "2024-01").await;
    assert_eq!(held(&january, "5").0, -20000);
    assert!(apart(&january, "no-invoice").is_none(), "{january}");
}

/// Goods of 5 March, in the return filed in April; long after, somebody says that their invoice is of 2 June. Who files the second quarter
/// reads it there, with the day the GST counted on before, though somebody else was warned. Not in a return that has both days, nor where
/// the invoice was said with the goods, nor before the month it counted in is over.
#[tokio::test]
async fn who_files_hears_of_a_tax_that_moved() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let came = goods(&at("2024-03-05"), &[("4", "20.00", Some("TX"))]);
    let came = ok(&s.g, "stock.receive", came, "came").await["document"].clone();
    let mut with = goods(&at("2024-03-05"), &[("1", "20.00", Some("TX"))]);
    with["invoice"] = json!("INV-2");
    with["invoiced_on"] = json!("2024-06-03");
    ok(&s.g, "stock.receive", with, "with").await;
    boxes(
        &the_return(&s, "2024-01..2024-03").await,
        &[("7", 720, "7.20")],
    );
    invoiced(&s, &came, "INV-1", "2024-06-02", "bill").await;
    let second = the_return(&s, "2024-04..2024-06").await;
    boxes(&second, &[("7", 900, "9.00")]);
    assert_eq!(
        *apart(&second, "moved").unwrap(),
        json!({"what": "moved", "papers": 1, "value_minor": 8000, "tax_minor": 720, "documents": [came], "days": ["2024-03-05"]})
    );
    let said = format!("{} on 5 March 2024", came.as_str().unwrap());
    assert!(second["text"].as_str().unwrap().contains(&said), "{second}");
    for period in ["2024-01..2024-03", "2024-01..2024-06"] {
        let answer = the_return(&s, period).await;
        assert!(apart(&answer, "moved").is_none(), "{period}: {answer}");
    }

    // goods of today, whose invoice is of last month: this month's return can't be filed yet
    let (last, month): (String, String) = sqlx::query_as(
        "select to_char(d, 'YYYY-MM-DD'), to_char(d, 'YYYY-MM') from (select date_trunc('month', now() at time zone 'Asia/Singapore') - interval '1 day' as d) x",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    let mut fresh = goods("", &[("1", "20.00", Some("TX"))]);
    fresh.as_object_mut().unwrap().remove("effective_at");
    let fresh = ok(&s.g, "stock.receive", fresh, "fresh").await["document"].clone();
    invoiced(&s, &fresh, "INV-3", &last, "last").await;
    let answer = the_return(&s, &month).await;
    assert_eq!(held(&answer, "5").0, 2000, "{answer}");
    assert!(apart(&answer, "moved").is_none(), "{answer}");
}

/// Whatever a return is asked for, each invoice is looked at for its day: counted by the rows the database reads, not by the time. Ten
/// thousand receipts with invoices of other months are laid beside one.
#[tokio::test]
async fn invoices_of_other_months_are_quickly_passed_over() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let mut came = goods(&at("2024-01-12"), &[("1", "20.00", Some("TX"))]);
    came["invoice"] = json!("INV-1");
    came["invoiced_on"] = json!("2024-01-12");
    let came = ok(&s.g, "stock.receive", came, "came").await["document"].clone();
    let more = 10_000;
    // as the database's administrator, who alone may leave the checks out
    let values = s.db.env(Role::Admin);
    let settings = ledger_kernel::Settings::from_lookup(Role::Admin, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap();
    let admin = ledger_kernel::connect(&settings, 1).await.unwrap();
    let mut tx = admin.begin().await.unwrap();
    sqlx::query("set local session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    // each a paper, its entry, its line and its invoice, under an event of its own that is none; the paper's number leads from one to the next
    for laid in [
        "insert into kernel.document select (jsonb_populate_record(d, jsonb_build_object('id', uuidv7(), 'number', 'X-' || g, 'created_event_id', uuidv7(), \
           'effective_at', '2022-06-01T12:00:00+08:00'))).* from kernel.document d, generate_series(1, $2) g where d.number = $1",
        "insert into kernel.entry select (jsonb_populate_record(e, jsonb_build_object('id', uuidv7(), 'event_id', x.created_event_id, \
           'document_id', x.id, 'effective_at', x.effective_at))).* from kernel.document x, kernel.entry e join kernel.document d on d.id = e.document_id \
          where d.number = $1 and e.kind = 'money' and x.number like 'X-%' and $2 > 0",
        "insert into kernel.document_line select (jsonb_populate_record(l, jsonb_build_object('document_id', x.id))).* \
           from kernel.document x, kernel.document_line l join kernel.document d on d.id = l.document_id where d.number = $1 and x.number like 'X-%' and $2 > 0",
        "insert into kernel.purchase_invoice select (jsonb_populate_record(i, jsonb_build_object('document_id', x.id, 'number', x.number, \
           'day', '2022-06-01', 'event_id', x.created_event_id))).* from kernel.document x, kernel.purchase_invoice i join kernel.document d on d.id = i.document_id \
          where d.number = $1 and x.number like 'X-%' and $2 > 0",
    ] {
        let laid = sqlx::query(laid)
            .bind(came.as_str())
            .bind(more)
            .execute(&mut *tx)
            .await
            .unwrap();
        assert_eq!(laid.rows_affected(), more as u64);
    }
    tx.commit().await.unwrap();
    // as the database does by itself when a table has grown
    sqlx::query("analyze").execute(&s.db.owner).await.unwrap();
    let mut tx = s.db.owner.begin().await.unwrap();
    sqlx::query(
        "select set_config('ledger.business_id', (select id::text from foundation.business), true), set_config('ledger.scope', 'all', true)",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let read = "select coalesce(sum(coalesce(seq_tup_read, 0) + coalesce(idx_tup_fetch, 0)), 0)::bigint from pg_stat_xact_user_tables \
                where schemaname = 'kernel'";
    let before: i64 = sqlx::query_scalar(read).fetch_one(&mut *tx).await.unwrap();
    let found: Vec<String> = sqlx::query_scalar(
        "select document from reporting.tax_line \
          where at >= '2024-01-01T00:00:00+08:00'::timestamptz and at < '2024-02-01T00:00:00+08:00'::timestamptz",
    )
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    let after: i64 = sqlx::query_scalar(read).fetch_one(&mut *tx).await.unwrap();
    assert_eq!(found, [came.as_str().unwrap()]);
    let each = (after - before) / i64::from(more);
    assert!(
        each <= 20,
        "rows read for each invoice of another month: {each}"
    );
}

/// The same number of the same supplier on two receipts is one invoice for two deliveries, or a tax claimed twice: it is taken, and said. Not
/// where the other was undone, and not of another supplier, unless the two were merged since.
#[tokio::test]
async fn the_same_invoice_twice_is_said() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let other =
        json!({"code": "P-OTHER", "kind": "organisation", "name": "Other", "roles": ["supplier"]});
    ok(&s.g, "party.add", other, "other").await;
    let came = |supplier: &str, invoice: &str| {
        let mut came = goods(&at("2024-01-12"), &[("1", "20.00", Some("TX"))]);
        came["supplier"] = json!(supplier);
        came["invoice"] = json!(invoice);
        came["invoiced_on"] = json!("2024-01-10");
        came
    };
    let first = ok(&s.g, "stock.receive", came("P-SUPPLY", "INV-1"), "first").await;
    let theirs = run(
        &s.g,
        "owner",
        "stock.receive",
        came("P-OTHER", "INV-1"),
        "theirs",
    )
    .await;
    assert!(warned(&theirs).is_empty());
    let second = run(
        &s.g,
        "owner",
        "stock.receive",
        came("P-SUPPLY", "inv-1"),
        "second",
    )
    .await;
    let told = warned(&second);
    assert_eq!(told.len(), 1, "{told:?}");
    let number = first["document"].as_str().unwrap();
    assert!(
        told[0].0 == "stock.invoice-again"
            && told[0].1.contains(&format!("stands on {number} too")),
        "{told:?}"
    );
    for (n, done) in [&first, second.result_value().unwrap()]
        .into_iter()
        .enumerate()
    {
        let undone = json!({"event": done["document"], "effective_at": at("2024-01-12")});
        ok(&s.g, "event.reverse", undone, &format!("undone-{n}")).await;
    }
    let third = run(
        &s.g,
        "owner",
        "stock.receive",
        came("P-SUPPLY", "INV-1"),
        "third",
    )
    .await;
    assert!(warned(&third).is_empty());
    // the two suppliers were one all along
    let one = json!({"survivor": "P-SUPPLY", "duplicate": "P-OTHER"});
    ok(&s.g, "party.merge", one, "one").await;
    let mut fourth = came("P-SUPPLY", "INV-1");
    fourth["effective_at"] = json!(at("2024-01-13"));
    let told = warned(&run(&s.g, "owner", "stock.receive", fourth, "fourth").await);
    let number = theirs.result_value().unwrap()["document"].as_str().unwrap();
    assert!(told.len() == 1 && told[0].1.contains(number), "{told:?}");
}

/// Goods of after the registration with an invoice of before it: no return has the GST, and whoever says the invoice hears it.
#[tokio::test]
async fn an_invoice_of_before_the_registration_is_said() {
    let s = shop().await;
    registered(&s, false, "2022-01-01").await;
    registered(&s, true, "2024-01-01").await;
    let came = goods(&at("2024-01-03"), &[("10", "20.00", Some("TX"))]);
    let came = ok(&s.g, "stock.receive", came, "came").await["document"].clone();
    let told = warned(&invoiced(&s, &came, "INV-1", "2023-12-20", "bill").await);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].0, "stock.invoice-not-registered");
    let answer = the_return(&s, QUARTER).await;
    boxes(&answer, &[("5", 0, "0")]);
    let paid = apart(&answer, "bought-before-registration").unwrap();
    assert_eq!(paid["tax_minor"], 1800, "{paid}");
    // put right, it counted in no return before
    invoiced(&s, &came, "INV-1", "2024-01-05", "right").await;
    let answer = the_return(&s, "2024-01").await;
    boxes(&answer, &[("5", 20000, "200")]);
    assert!(apart(&answer, "moved").is_none(), "{answer}");
}

/// Goods sold before their delivery was entered: the difference in cost is settled on the day of the sale, by an entry without a paper, so
/// the return has the delivery's GST once. One cap at 10.00, three sold, then four of an earlier day at 20.00: two of them are settled.
#[tokio::test]
async fn a_delivery_that_settles_is_claimed_once() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let cap = json!({"code": "CAP", "name": "Cap", "kind": "good", "variants": [{"sku": "CAP-1"}]});
    ok(&s.g, "item.add", cap, "cap").await;
    let below = json!({"location": "LOC-BUGIS", "back_orders": true});
    ok(&s.g, "location.set", below, "below").await;
    let mut first = goods(&at("2024-01-02"), &[("1", "10.00", None)]);
    first["lines"][0]["sku"] = json!("CAP-1");
    ok(&s.g, "stock.receive", first, "first").await;
    let sale = json!({"location": "LOC-BUGIS", "effective_at": at("2024-01-10"),
                      "lines": [{"sku": "CAP-1", "quantity": "3", "unit_price": "109.00", "tax_code": "SR"}],
                      "payments": [{"method": "card", "amount": "327.00"}]});
    ok(&s.g, "sale.record", sale, "sold").await;
    let mut late = goods(&at("2024-01-05"), &[("4", "20.00", Some("TX"))]);
    late["lines"][0]["sku"] = json!("CAP-1");
    let done = ok(&s.g, "stock.receive", late, "late").await;
    assert_eq!(
        (&done["settled_minor"], &done["owed_minor"]),
        (&json!(2000), &json!(8720)),
        "{done}"
    );
    assert_eq!(
        moved(&s, &done["document"]).await,
        accounts(&[
            ("GST-INPUT", 720),
            ("INVENTORY", 8000),
            ("RECEIVED-NOT-BILLED", -8720)
        ])
    );
    boxes(
        &the_return(&s, QUARTER).await,
        &[("5", 8000, "80"), ("7", 720, "7.20")],
    );
    // undone, the settling goes with it and nothing of it is claimed
    ok(
        &s.g,
        "event.reverse",
        json!({"event": "late", "effective_at": at("2024-01-05")}),
        "undone",
    )
    .await;
    boxes(
        &the_return(&s, QUARTER).await,
        &[("5", 0, "0"), ("7", 0, "0.00")],
    );
}

/// Without a code a receipt is what it was: no total and no lines on its paper, nothing said of tax or of what is owed.
#[tokio::test]
async fn without_a_code_all_is_as_before() {
    let s = shop().await;
    registered(&s, true, "2022-01-01").await;
    let came = goods(&at("2024-01-12"), &[("10", "20.00", None)]);
    let done = ok(&s.g, "stock.receive", came, "came").await;
    assert_eq!(
        moved(&s, &done["document"]).await,
        accounts(&[("INVENTORY", 20000), ("RECEIVED-NOT-BILLED", -20000)])
    );
    assert!(
        done.get("owed_minor").is_none() && done["lines"][0].get("tax_claimed").is_none(),
        "{done}"
    );
    let (total, lines): (Option<i64>, i64) = sqlx::query_as(
        "select d.total_minor, (select count(*) from kernel.document_line l where l.document_id = d.id) from kernel.document d where d.number = $1",
    )
    .bind(done["document"].as_str().unwrap())
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!((total, lines), (None, 0));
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
