//! Tests of a measure's own filter and window at the gate (milestone M8, task 8a: cases RPT-016 to RPT-020; decision
//! 0017). Written before the code, from `docs/design/m8-shop-track.md`, section 8.2.
//!
//! As these tests use them:
//!   measure.install {code, subject, aggregate, column?, sign?, value_kind, filter?, window?}   the installer's own:
//!                   `filter` is a filter on one of the subject's own groupings (a column's or a unit's), added to the
//!                   question's filters, never in their place; `window` is `period` (unless given), `before_period`
//!                   (the days before the period's first) or `trailing:<n>d` (the n days to the period's last, or
//!                   to today while it is running)
//!   measure.define  {code, expression, places?, empty_note?}   `empty_note`: the words beside an empty value, when
//!                   the measure divides by zero
//!   report.query    each measure summed over its own filter and window, in one statement
//!
//! The key: every movement of the world is in one list, and each expected figure is summed from it here, not read
//! from the ledger.

use ledger_api::{CommandRequest, Reply, Source};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Map, Value, json};
use sqlx::Row;
use std::time::Instant;

const PACK: &str = "ref-fashion@1.0";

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

async fn business(db: &TestDb) {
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
}

fn person(code: &str) -> Principal {
    Principal {
        actor: code.into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g
        .run(command, &request(inputs, None), Some(key), false)
        .await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// A command of the installer, as a step of the pack.
async fn installed(installer: &Gate, command: &str, inputs: Value, step: &str) -> Reply {
    installer
        .run_as(
            &Principal::built_in("installer"),
            command,
            &request(inputs, Some(PACK)),
            Some(&format!("pack:{PACK}:{step}")),
            false,
        )
        .await
}

/// One line of a movement: the day (the business's own), the entry's unit, the account, the SKU, the quantity.
type Line = (&'static str, &'static str, &'static str, &'static str, i64);

/// Every movement of the world, entry by entry. A receipt takes from the suppliers; a sale gives to the customers; a
/// return to the shop the other way; an exchange is a return of one size and a sale of the other, in one entry.
fn movements() -> Vec<Vec<Line>> {
    let moved = |day, unit, from, to, sku, n: i64| {
        vec![(day, unit, from, sku, -n), (day, unit, to, sku, n)]
    };
    let (a, b) = ("SHOP-A", "SHOP-B");
    let (sup, cus) = ("BND-SUPPLIERS", "BND-CUSTOMERS");
    vec![
        // before the period (December 2082)
        moved("2082-12-01", a, sup, "LOC-A", "SHOE-38", 10),
        moved("2082-12-02", a, sup, "LOC-A", "SHOE-39", 6),
        moved("2082-12-03", b, sup, "LOC-B", "SHOE-38", 4),
        moved("2082-12-20", a, "LOC-A", cus, "SHOE-38", 2),
        // the period (January 2083): a receipt on its first day
        moved("2083-01-01", a, sup, "LOC-A", "SHOE-39", 5),
        moved("2083-01-03", a, "LOC-A", cus, "SHOE-38", 3),
        // the first of the 28 days to 31 January
        moved("2083-01-04", a, "LOC-A", cus, "SHOE-39", 1),
        // a return to the supplier
        moved("2083-01-05", a, "LOC-A", sup, "SHOE-39", 1),
        // a customer's return
        moved("2083-01-10", a, cus, "LOC-A", "SHOE-38", 1),
        // an exchange: a 38 back, a 39 out
        vec![
            ("2083-01-15", a, cus, "SHOE-38", -1),
            ("2083-01-15", a, "LOC-A", "SHOE-38", 1),
            ("2083-01-15", a, "LOC-A", "SHOE-39", -1),
            ("2083-01-15", a, cus, "SHOE-39", 1),
        ],
        moved("2083-01-20", b, "LOC-B", cus, "SHOE-38", 2),
        // the period's last day
        moved("2083-01-31", a, "LOC-A", cus, "SHOE-39", 1),
        // after the period
        moved("2083-02-02", a, "LOC-A", cus, "SHOE-38", 1),
    ]
}

/// The key: the sum of the quantities of the lines that pass, as the ledger writes a quantity.
fn key(pass: impl Fn(&Line) -> bool) -> String {
    let total: i64 = movements()
        .iter()
        .flatten()
        .filter(|line| pass(line))
        .map(|line| line.4)
        .sum();
    format!("{total}.0000")
}

fn quantity_account(account: &str) -> bool {
    account.starts_with("LOC-")
}

/// The shop: two shops under ROOT, each with its location; the suppliers and the customers; the shoe in sizes 38 and
/// 39 (season AW26) and a scarf (season core) that never moves; the movements above. `shopa` is a manager of SHOP-A
/// only. The pack ref-fashion is begun, and its measures installed:
///   units_sold      the sum of quantity, where account = BND-CUSTOMERS                      (period)
///   supplied        the sum of quantity, where account = BND-SUPPLIERS                      (period; a receipt is
///                                                                                            below zero there)
///   on_hand_start   the sum of quantity, where account_kind = quantity, before the period
///   on_hand_change  the sum of quantity, where account_kind = quantity                      (period)
///   sold_4w         the sum of quantity, where account = BND-CUSTOMERS, the 28 days to the period's last day, or to
///                   today while it is running
///   units_sold_b    the sum of quantity above zero, where unit = SHOP-B                      (period)
/// and the business's: on_hand_end, sell_through (its empty note "No stock in the period") and weeks_of_cover.
async fn shop(db: &TestDb) -> (Gate, Gate) {
    business(db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    let installer = Gate::open_as_installer(db.owner.clone()).await.unwrap();
    for code in ["SHOP-A", "SHOP-B"] {
        ok(
            &g,
            "unit.add",
            json!({"code": code, "name": code}),
            &format!("u-{code}"),
        )
        .await;
    }
    for (code, kind, unit) in [
        ("LOC-A", "quantity", Some("SHOP-A")),
        ("LOC-B", "quantity", Some("SHOP-B")),
        ("BND-SUPPLIERS", "boundary", None),
        ("BND-CUSTOMERS", "boundary", None),
    ] {
        let mut inputs = json!({"code": code, "name": code, "kind": kind});
        if let Some(unit) = unit {
            inputs["unit"] = json!(unit);
        }
        ok(&g, "account.add", inputs, code).await;
    }
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "season", "data_type": "text"}),
        "f-season",
    )
    .await;
    ok(
        &g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "season": "AW26",
                              "variants": [{"sku": "SHOE-38"}, {"sku": "SHOE-39"}]}),
        "i-shoe",
    )
    .await;
    ok(
        &g,
        "item.add",
        json!({"code": "SCARF", "name": "Scarf", "season": "core",
                              "variants": [{"sku": "SCARF-1"}]}),
        "i-scarf",
    )
    .await;
    for (n, entry) in movements().into_iter().enumerate() {
        let (day, unit) = (entry[0].0, entry[0].1);
        let lines: Vec<Value> = entry
            .iter()
            .map(|(_, _, account, sku, quantity)| {
                json!({"account": account, "sku": sku, "quantity": quantity.to_string()})
            })
            .collect();
        ok(
            &g,
            "journal.post",
            json!({"kind": "quantity", "unit": unit, "effective_at": format!("{day}T10:00:00+08:00"), "lines": lines}),
            &format!("m{n}"),
        )
        .await;
    }
    ok(
        &g,
        "actor.add",
        json!({"code": "shopa", "kind": "person"}),
        "a-shopa",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "shopa", "role": "manager", "units": ["SHOP-A"]}),
        "g-shopa",
    )
    .await;

    let begun = installed(
        &installer,
        "pack.begin",
        json!({"code": "ref-fashion", "kind": "domain", "version": "1.0", "digest": "ab".repeat(64)}),
        "begin",
    )
    .await;
    assert!(begun.is_ok(), "{begun:?}");
    for (code, filter, window, sign) in [
        ("units_sold", "account = BND-CUSTOMERS", "period", "any"),
        ("supplied", "account = BND-SUPPLIERS", "period", "any"),
        (
            "on_hand_start",
            "account_kind = quantity",
            "before_period",
            "any",
        ),
        ("on_hand_change", "account_kind = quantity", "period", "any"),
        ("sold_4w", "account = BND-CUSTOMERS", "trailing:28d", "any"),
        // a unit's lines sum to zero, entry by entry: what came in there
        ("units_sold_b", "unit = SHOP-B", "period", "positive"),
    ] {
        let made = installed(
            &installer,
            "measure.install",
            json!({"code": code, "subject": "journal_line", "aggregate": "sum", "column": "quantity", "sign": sign,
                   "value_kind": "quantity", "filter": filter, "window": window}),
            &format!("measure:{code}"),
        )
        .await;
        assert!(made.is_ok(), "{code}: {made:?}");
    }
    for (code, expression, places, note) in [
        ("on_hand_end", "on_hand_start + on_hand_change", 0, None),
        (
            "sell_through",
            "units_sold / (on_hand_start - supplied)",
            4,
            Some("No stock in the period"),
        ),
        (
            "weeks_of_cover",
            "(on_hand_start + on_hand_change) / (sold_4w / 4)",
            2,
            Some("No sales in 4 weeks"),
        ),
    ] {
        let mut inputs = json!({"code": code, "expression": expression, "places": places});
        if let Some(note) = note {
            inputs["empty_note"] = json!(note);
        }
        ok(&g, "measure.define", inputs, &format!("d-{code}")).await;
    }
    (g, installer)
}

async fn asked(g: &Gate, who: &str, inputs: Value) -> Reply {
    let inputs: Map<String, Value> = inputs.as_object().unwrap().clone();
    g.read_as(&person(who), "report.query", &inputs).await
}

async fn answer(g: &Gate, who: &str, inputs: Value) -> Value {
    let reply = asked(g, who, inputs.clone()).await;
    assert!(reply.is_ok(), "{who} asks {inputs}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// The one row of an answer without groupings.
fn one(answer: &Value) -> &Value {
    let rows = answer["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("rows: {answer}"));
    assert_eq!(rows.len(), 1, "one row: {answer}");
    &rows[0]
}

#[tokio::test]
async fn rpt_016_sell_through_for_a_season_equals_the_key() {
    let db = TestDb::fresh().await;
    let (g, _installer) = shop(&db).await;
    let asked = json!({"measures": ["units_sold", "supplied", "on_hand_start", "on_hand_change", "on_hand_end",
                                    "sell_through", "sold_4w", "weeks_of_cover"],
                       "where": "item.season = AW26", "period": "2083-01"});
    let got = answer(&g, "owner", asked).await;
    let row = one(&got);
    let in_period = |day: &str| ("2083-01-01".."2083-02-01").contains(&day);
    let sold = key(|l| l.2 == "BND-CUSTOMERS" && in_period(l.0));
    let supplied = key(|l| l.2 == "BND-SUPPLIERS" && in_period(l.0));
    let start = key(|l| quantity_account(l.2) && l.0 < "2083-01-01");
    let change = key(|l| quantity_account(l.2) && in_period(l.0));
    let sold_4w = key(|l| l.2 == "BND-CUSTOMERS" && ("2083-01-04".."2083-02-01").contains(&l.0));
    assert_eq!(
        (
            &row["units_sold"],
            &row["supplied"],
            &row["on_hand_start"],
            &row["on_hand_change"],
            &row["sold_4w"]
        ),
        (
            &json!(sold),
            &json!(supplied),
            &json!(start),
            &json!(change),
            &json!(sold_4w)
        ),
        "{got}"
    );
    // the figures by hand, so the key itself is checked: sold 6 net, received 4 net, 18 on hand on 1 January
    assert_eq!(
        (sold.as_str(), supplied.as_str(), start.as_str()),
        ("6.0000", "-4.0000", "18.0000")
    );
    let number = |text: &str| text.parse::<f64>().unwrap();
    let through = number(&sold) / (number(&start) - number(&supplied));
    let shown = number(
        row["sell_through"]
            .as_str()
            .unwrap_or_else(|| panic!("{got}")),
    );
    assert!(
        (shown - through).abs() <= through * 0.001,
        "sell-through {shown}, the key {through}"
    );
    assert_eq!(row["on_hand_end"], json!("16"), "{got}");
    let cover = (number(&start) + number(&change)) / (number(&sold_4w) / 4.0);
    let shown = number(
        row["weeks_of_cover"]
            .as_str()
            .unwrap_or_else(|| panic!("{got}")),
    );
    assert!(
        (shown - cover).abs() <= cover * 0.001,
        "weeks of cover {shown}, the key {cover}"
    );
    // the answer says what each measure is, in words
    let words: Vec<&str> = got["measures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["definition"].as_str().unwrap_or_default())
        .collect();
    assert!(
        words.contains(&"the sum of quantity, where account = BND-CUSTOMERS"),
        "{words:?}"
    );
    assert!(
        words.contains(&"the sum of quantity, where account_kind = quantity, before the period"),
        "{words:?}"
    );
    assert!(
        words.contains(&"the sum of quantity, where account = BND-CUSTOMERS, over the 28 days to the period's last day, or to today while it is running"),
        "{words:?}"
    );
}

#[tokio::test]
async fn rpt_017_no_stock_and_nothing_received_is_not_an_error() {
    let db = TestDb::fresh().await;
    let (g, _installer) = shop(&db).await;
    // the scarf never moved: nothing on hand, nothing received, nothing sold
    let got = answer(
        &g,
        "owner",
        json!({"measures": ["sell_through", "units_sold"], "where": "item.season = core", "period": "2083-01"}),
    )
    .await;
    let row = one(&got);
    assert_eq!(row["sell_through"], Value::Null, "{got}");
    assert_eq!(row["units_sold"], json!("0.0000"), "{got}");
    assert_eq!(
        got["notes"],
        json!([{"measure": "sell_through", "rows": 1, "why": "No stock in the period"}]),
        "{got}"
    );
}

#[tokio::test]
async fn rpt_018_a_fixed_filter_never_widens_the_scope() {
    let db = TestDb::fresh().await;
    let (g, _installer) = shop(&db).await;
    let in_period = |day: &str| ("2083-01-01".."2083-02-01").contains(&day);
    let sold_at =
        |unit: &'static str| key(move |l| l.1 == unit && l.2 == "BND-CUSTOMERS" && in_period(l.0));
    let question = json!({"measures": ["units_sold", "units_sold_b"], "period": "2083-01"});
    // the owner sees both shops; SHOP-B's own measure gives what came in at SHOP-B (the customers' 2)
    let all = answer(&g, "owner", question.clone()).await;
    let b_lines = key(|l| l.1 == "SHOP-B" && l.4 > 0 && in_period(l.0));
    assert_eq!(b_lines, "2.0000");
    assert_eq!(one(&all)["units_sold_b"], json!(b_lines), "{all}");
    // the manager of SHOP-A sees SHOP-A's sales only; a measure fixed on SHOP-B gives nothing, never SHOP-B's lines
    let shopa = answer(&g, "shopa", question.clone()).await;
    assert_eq!(
        (&one(&shopa)["units_sold"], &one(&shopa)["units_sold_b"]),
        (&json!(sold_at("SHOP-A")), &json!("0.0000")),
        "{shopa}"
    );
    // the owner asking for SHOP-A: the measure's filter is added to the question's, never in its place
    let mut only_a = question.clone();
    only_a["where"] = json!("unit = SHOP-A");
    let owner_a = answer(&g, "owner", only_a).await;
    assert_eq!(
        (&one(&owner_a)["units_sold"], &one(&owner_a)["units_sold_b"]),
        (&json!(sold_at("SHOP-A")), &json!("0.0000")),
        "{owner_a}"
    );
}

#[tokio::test]
async fn rpt_019_before_period_with_nothing_before_is_zero() {
    let db = TestDb::fresh().await;
    let (g, _installer) = shop(&db).await;
    // December 2082 begins on the first movement's day: nothing before it
    let got = answer(
        &g,
        "owner",
        json!({"measures": ["on_hand_start", "on_hand_change"], "period": "2082-12"}),
    )
    .await;
    let in_december = |day: &str| ("2082-12-01".."2083-01-01").contains(&day);
    assert_eq!(
        (&one(&got)["on_hand_start"], &one(&got)["on_hand_change"]),
        (
            &json!("0.0000"),
            &json!(key(|l| quantity_account(l.2) && in_december(l.0)))
        ),
        "{got}"
    );
    // a period beginning on a day with lines: they are the period's, not before it
    let got = answer(
        &g,
        "owner",
        json!({"measures": ["on_hand_start"], "period": "2082-12-02..2082-12-31"}),
    )
    .await;
    assert_eq!(
        one(&got)["on_hand_start"],
        json!("10.0000"),
        "only 1 December's receipt: {got}"
    );
}

#[tokio::test]
async fn rpt_020_an_exchange_of_sizes_nets_to_zero_for_the_item() {
    let db = TestDb::fresh().await;
    let (g, _installer) = shop(&db).await;
    // the day of the exchange: per size, one return and one sale
    let by_size = answer(
        &g,
        "owner",
        json!({"measures": ["units_sold"], "group_by": ["item"], "period": "2083-01-15"}),
    )
    .await;
    assert_eq!(
        by_size["rows"],
        json!([{"item": "SHOE-38", "units_sold": "-1.0000"}, {"item": "SHOE-39", "units_sold": "1.0000"}]),
        "{by_size}"
    );
    // for the item, over its sizes: net zero
    let item = answer(
        &g,
        "owner",
        json!({"measures": ["units_sold"], "where": "item.season = AW26", "period": "2083-01-15"}),
    )
    .await;
    assert_eq!(one(&item)["units_sold"], json!("0.0000"), "{item}");
    // and over the month, per size, sales less returns
    let month = answer(
        &g,
        "owner",
        json!({"measures": ["units_sold"], "group_by": ["item"], "period": "2083-01"}),
    )
    .await;
    let in_period = |day: &str| ("2083-01-01".."2083-02-01").contains(&day);
    assert_eq!(
        month["rows"],
        json!([
            {"item": "SHOE-38", "units_sold": key(|l| l.3 == "SHOE-38" && l.2 == "BND-CUSTOMERS" && in_period(l.0))},
            {"item": "SHOE-39", "units_sold": key(|l| l.3 == "SHOE-39" && l.2 == "BND-CUSTOMERS" && in_period(l.0))}
        ]),
        "{month}"
    );
}

#[tokio::test]
async fn trailing_28_days_ends_on_the_periods_last_day() {
    let db = TestDb::fresh().await;
    let (g, _installer) = shop(&db).await;
    // to 31 January: 4 January (the 28th day back) is in, 3 January (the 29th) is not
    let got = answer(
        &g,
        "owner",
        json!({"measures": ["sold_4w"], "period": "2083-01"}),
    )
    .await;
    assert_eq!(
        one(&got)["sold_4w"],
        json!("3.0000"),
        "4 Jan +1, 10 Jan -1, 20 Jan +2, 31 Jan +1: {got}"
    );
    // to 30 January: 3 January is the 28th day, and 31 January is after the period
    let got = answer(
        &g,
        "owner",
        json!({"measures": ["sold_4w"], "period": "2083-01-01..2083-01-30"}),
    )
    .await;
    assert_eq!(
        one(&got)["sold_4w"],
        json!("5.0000"),
        "3 Jan +3, 4 Jan +1, 10 Jan -1, 20 Jan +2: {got}"
    );
}

/// In a period that is running, a window that counts back ends on the business's today, not on the period's last day,
/// which is still to come. Every day here is counted from today, so it holds whenever it is run.
#[tokio::test]
async fn a_window_ends_today_while_the_period_is_running() {
    let db = TestDb::fresh().await;
    let (g, _installer) = shop(&db).await;
    let (days, words): (Vec<String>, String) = sqlx::query_as(
        "select array(select to_char(d.day + n, 'YYYY-MM-DD') from unnest(array[-28, -27, 0, 1, 20, 27, 28, 60]) n), \
                to_char(d.day, 'FMDD FMMonth YYYY') \
           from (select (now() at time zone 'Asia/Singapore')::date as day) d",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    let [too_early, first, today, tomorrow, soon, in_27, in_28, late] = &days[..] else {
        panic!("{days:?}")
    };
    // sold: 100 on the day before the window, 10 on its first day, 1 today; 1000 are dated ahead
    for (day, n) in [(too_early, 100), (first, 10), (today, 1), (soon, 1000)] {
        ok(
            &g,
            "journal.post",
            json!({"kind": "quantity", "unit": "SHOP-A", "effective_at": format!("{day}T00:00:00+08:00"), "lines": [
                {"account": "BND-SUPPLIERS", "sku": "SCARF-1", "quantity": format!("-{n}")},
                {"account": "BND-CUSTOMERS", "sku": "SCARF-1", "quantity": n.to_string()}]}),
            &format!("scarf-{n}"),
        )
        .await;
    }
    let ask = async |period: Option<String>| {
        let mut inputs = json!({"measures": ["sold_4w"], "where": "item = SCARF-1"});
        if let Some(period) = period {
            inputs["period"] = json!(period);
        }
        answer(&g, "owner", inputs).await
    };
    for (period, sold, to) in [
        // running: from the window's first day on, whatever is still to come
        (Some(format!("{first}..{late}")), "11.0000", today),
        (Some(format!("{today}..{late}")), "11.0000", today),
        // it ends today
        (Some(format!("{first}..{today}")), "11.0000", today),
        // no last day, no first day, neither
        (Some(format!("{first}..")), "11.0000", today),
        (Some(format!("..{late}")), "11.0000", today),
        (None, "11.0000", today),
        // over: it ends on its own last day
        (Some(format!("{too_early}..{first}")), "110.0000", first),
        // wholly to come: its own last day too, with what is dated ahead
        (Some(format!("{tomorrow}..{in_27}")), "1001.0000", in_27),
        (Some(format!("{tomorrow}..{in_28}")), "1000.0000", in_28),
    ] {
        let got = ask(period.clone()).await;
        assert_eq!(one(&got)["sold_4w"], json!(sold), "{period:?}: {got}");
        assert_eq!(got["window_to"], json!(to), "{period:?}: {got}");
    }
    let got = ask(None).await;
    assert_eq!(got["window_words"], json!(format!("4 weeks to {words}")));
    let plain = answer(&g, "owner", json!({"measures": ["units_sold"]})).await;
    assert_eq!(
        (&plain["window_to"], &plain["window_words"]),
        (&Value::Null, &Value::Null),
        "no window that counts back: nothing said of one"
    );
}

#[tokio::test]
async fn a_window_needs_its_days_and_gives_one_figure() {
    let db = TestDb::fresh().await;
    let (g, _installer) = shop(&db).await;
    for (inputs, words) in [
        (
            json!({"measures": ["on_hand_start"], "group_by": ["month"], "period": "2083"}),
            ["on_hand_start", "month"],
        ),
        (
            json!({"measures": ["sold_4w"], "group_by": ["day"], "period": "2083-01"}),
            ["sold_4w", "day"],
        ),
        (
            json!({"measures": ["on_hand_start"], "period": "..2083-01-31"}),
            ["on_hand_start", "first day"],
        ),
        (
            json!({"measures": ["on_hand_start"]}),
            ["on_hand_start", "first day"],
        ),
        (
            json!({"measures": ["weeks_of_cover"]}),
            ["on_hand_start", "first day"],
        ),
    ] {
        let refused = asked(&g, "owner", inputs.clone()).await;
        assert_eq!(refused.exit_code(), 4, "{inputs}: {refused:?}");
        let message = &refused.error_body().unwrap().message;
        assert!(
            words.iter().all(|word| message.contains(word)),
            "{inputs}: {message}"
        );
    }
    // a measure with the period's window is grouped by month as before
    let by_month = answer(
        &g,
        "owner",
        json!({"measures": ["units_sold"], "group_by": ["month"], "period": "2083"}),
    )
    .await;
    assert_eq!(by_month["rows"].as_array().unwrap().len(), 2, "{by_month}");
}

#[tokio::test]
async fn measure_install_checks_its_filter_and_window() {
    let db = TestDb::fresh().await;
    let (g, installer) = shop(&db).await;
    ok(
        &g,
        "dimension.define",
        json!({"code": "channel", "name": "Sales channel"}),
        "d1",
    )
    .await;
    for (n, (filter, window, words)) in [
        ("item.season = AW26", "period", "item.season"),
        ("channel = shop", "period", "channel"),
        ("day = 2083-01-01", "period", "day"),
        ("month = 2083-01", "period", "month"),
        ("shelf = A1", "period", "shelf"),
        ("account", "period", "account"),
        // these two the database's shape check lets through, and the model would then not read: the gate reads them
        ("unit between SHOP-A and SHOP-B", "period", "unit"),
        ("account = \"BND", "period", "quote"),
        ("account = BND-CUSTOMERS", "last_week", "last_week"),
        ("account = BND-CUSTOMERS", "trailing:0d", "trailing:0d"),
        ("account = BND-CUSTOMERS", "trailing:28", "trailing:28"),
    ]
    .into_iter()
    .enumerate()
    {
        let refused = installed(
            &installer,
            "measure.install",
            json!({"code": format!("bad_{n}"), "subject": "journal_line", "aggregate": "sum", "column": "quantity",
                   "value_kind": "quantity", "filter": filter, "window": window}),
            &format!("measure:bad_{n}"),
        )
        .await;
        assert_eq!(refused.exit_code(), 4, "{filter} / {window}: {refused:?}");
        let message = &refused.error_body().unwrap().message;
        assert!(message.contains(words), "{filter} / {window}: {message}");
    }
    // the installed ones are listed with their words
    let listed = g
        .read_as(&person("owner"), "measure.list", &Map::new())
        .await;
    let listed = listed
        .result_value()
        .unwrap_or_else(|| panic!("{listed:?}"))
        .to_string();
    for words in [
        "the sum of quantity above zero, where unit = SHOP-B",
        "the sum of quantity, where account_kind = quantity, before the period",
        "the sum of quantity, where account = BND-CUSTOMERS, over the 28 days to the period's last day, or to today while it is running",
    ] {
        assert!(listed.contains(words), "{words}: {listed}");
    }
    assert!(!listed.contains("bad_"), "{listed}");
}

/// Not a check: one timing of a question with a `before_period` measure (no lower bound of days), for the report.
#[tokio::test]
async fn timing_of_a_before_period_question() {
    let db = TestDb::fresh().await;
    let (g, _installer) = shop(&db).await;
    let question = json!({"measures": ["on_hand_start", "on_hand_change", "sell_through"],
                          "where": "item.season = AW26", "period": "2083-01"});
    answer(&g, "owner", question.clone()).await;
    let began = Instant::now();
    answer(&g, "owner", question).await;
    eprintln!(
        "timing: a before_period question: {} ms",
        began.elapsed().as_millis()
    );
}

/// The database checks a measure's filter and window again, whatever calls it: the gate reads them first, and these
/// are the same refusals without it.
#[tokio::test]
async fn the_database_checks_a_filter_and_window_whatever_calls() {
    let db = TestDb::fresh().await;
    let (_g, _installer) = shop(&db).await;
    for (filter, window, words) in [
        ("item.season = AW26", "period", "item.season"),
        ("day = 2083-01-01", "period", "day = 2083-01-01"),
        ("account", "period", "account"),
        ("account = A", "last_week", "last_week"),
        ("account = A", "trailing:0d", "trailing:0d"),
        ("account = A", "trailing:3661d", "trailing:3661d"),
    ] {
        let mut tx = db.owner.begin().await.unwrap();
        sqlx::query("select set_config('ledger.business_id', (select id::text from foundation.business), true)")
            .execute(&mut *tx)
            .await
            .unwrap();
        let refused = sqlx::query("select control.install_measure($1)")
            .bind(json!({"code": "direct", "subject": "journal_line", "aggregate": "sum", "column": "quantity",
                         "value_kind": "quantity", "filter": filter, "window": window}))
            .execute(&mut *tx)
            .await
            .unwrap_err()
            .to_string();
        assert!(refused.contains(words), "{filter} / {window}: {refused}");
    }
}
