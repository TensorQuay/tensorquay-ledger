//! What goods cost is told to nobody who may not read costs (milestone M8; the class `cost`,
//! `docs/design/phase-1-first-shop.md`, section 8: hidden from staff and the assistant agent). A net under every command
//! and read: a shop whose shoes cost 26.37, a figure nobody else uses, is worked by staff, by both agents of staff, and by
//! somebody who may do everything but read costs; every answer is searched for a cost, first, tried and sent again.
//! A command or read that is new, and stands in neither list below, fails the net. Written before the code.
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;
use support::{Service, service_command};

#[path = "../../ledger-services/src/exports/read_back.rs"]
mod read_back;

use ledger_api::{CommandRequest, FileAnswer, Reply};
use ledger_control::signin::Totp;
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const COUNTRY: [&str; 2] = [
    "reference/ref-stock-country-1.0.toml",
    "reference/ref-sales-country-1.0.toml",
];

fn manifest(path: &str) -> Manifest {
    let text =
        std::fs::read_to_string(format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR")))
            .unwrap();
    Manifest::parse(&text).unwrap()
}

fn modules() -> Arc<Modules> {
    Arc::new(
        Modules::new(vec![
            Box::new(ledger_mod_stock::Stock),
            Box::new(ledger_mod_sales::Sales),
            Box::new(ledger_mod_customers::Customers),
        ])
        .unwrap(),
    )
}

fn who(actor: &str) -> Principal {
    let (kind, person) = match actor.split_once(" for ") {
        Some((_, person)) => ("agent", Some(person.to_string())),
        None => ("person", None),
    };
    Principal {
        actor: actor.split(" for ").next().unwrap().into(),
        kind: kind.into(),
        on_behalf_of: person,
    }
}

async fn run(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Reply {
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    };
    g.run_as(&who(actor), command, &request, Some(key), false)
        .await
}

async fn ok(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, actor, command, inputs, key).await;
    assert!(reply.is_ok(), "{actor} {command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

struct Shop {
    _db: TestDb,
    g: Gate,
}

/// The shop at LOC-BUGIS, forty shoes at 26.37 in it; `mei` manages it, `sam` is staff, `acct` keeps
/// its books; each has an assistant agent (`<person>-assistant`) and a back-office agent (`<person>-office`).
async fn shop() -> Shop {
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
    let domain = [
        "domain/stock-1.2.toml".to_string(),
        "domain/sales-1.3.toml".to_string(),
        "domain/customers-1.1.toml".to_string(),
    ];
    for path in COUNTRY.iter().map(|p| p.to_string()).chain(domain) {
        let outcome = install(&installer, &manifest(&path), false, None).await;
        assert!(
            matches!(outcome, Outcome::Installed { .. }),
            "{path}: {outcome:?}"
        );
    }
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
        ("sales.method.bank", "BANK"),
        ("sales.method.card", "CARD-CLEARING"),
        ("sales.receivable_account", "RECEIVABLE"),
        ("tax.input_account", "GST-INPUT"),
        ("tax.rounding", "line"),
    ] {
        ok(
            &g,
            "owner",
            "setting.set",
            json!({"code": code, "value": value}),
            &format!("set-{code}"),
        )
        .await;
    }
    for (code, kind) in [("LOC-BUGIS", "shop"), ("LOC-BACK", "stockroom")] {
        ok(
            &g,
            "owner",
            "location.add",
            json!({"code": code, "name": code, "kind": kind}),
            code,
        )
        .await;
    }
    ok(
        &g,
        "owner",
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-38"}, {"sku": "GIFT"}]}),
        "shoe",
    )
    .await;
    for (code, role) in [("P-SUPPLY", "supplier"), ("P-AMY", "customer")] {
        ok(
            &g,
            "owner",
            "party.add",
            json!({"code": code, "kind": "organisation", "name": code, "roles": [role]}),
            code,
        )
        .await;
    }
    ok(&g, "owner", "stock.receive", received(40), "r0").await;
    for (person, role) in [("mei", "manager"), ("sam", "staff"), ("acct", "accountant")] {
        ok(
            &g,
            "owner",
            "actor.add",
            json!({"code": person, "kind": "person"}),
            person,
        )
        .await;
        ok(
            &g,
            "owner",
            "role.grant",
            json!({"actor": person, "role": role, "units": ["ROOT"]}),
            &format!("g-{person}"),
        )
        .await;
        for (agent, role) in [
            ("assistant", "assistant-agent"),
            ("office", "back-office-agent"),
        ] {
            let code = format!("{person}-{agent}");
            ok(
                &g,
                "owner",
                "actor.add",
                json!({"code": code, "kind": "agent", "for": person}),
                &code,
            )
            .await;
            ok(
                &g,
                "owner",
                "role.grant",
                json!({"actor": code, "role": role, "units": ["ROOT"]}),
                &format!("g-{code}"),
            )
            .await;
        }
    }
    Shop { _db: db, g }
}

const COST: i64 = 2637;

fn received(quantity: i64) -> Value {
    json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
           "lines": [{"sku": "SHOE-38", "quantity": quantity.to_string(), "unit_cost": "26.37"}]})
}

/// The same with the tax code of what the supplier charged: its paper has lines, a tax and a total, and a tax return reads them.
fn received_with_tax(quantity: i64) -> Value {
    let mut came = received(quantity);
    came["lines"][0]["tax_code"] = json!("TX");
    came
}

/// The owner's delivery with a tax code, before anybody else's work: eleven pairs, 290.07 and 26.11 of tax.
const OWNERS_TAXED: &str = "GR-000003";

/// Commands and reads that move no goods, make no paper of them and read none: what they answer is what they were given,
/// or the business's set-up. Whoever adds one says here that it is so, or gives it a step in `work`.
const NO_GOODS: &[&str] = &[
    "account.add",
    "account.list",
    "actor.add",
    "actor.disable",
    "actor.me",
    "approval.expire",
    "audit.checkpoint",
    "audit.verify",
    "calculation.define",
    "calculation.explain",
    "calculation.post",
    "calculation.recheck",
    "calculation.retire",
    "channel.define",
    "consent.record",
    "contact.cancel",
    "contact.done",
    "contact.plan",
    "contactreason.define",
    "credential.connect",
    "credential.issue",
    "credential.list",
    "credential.revoke",
    "credential.takeback",
    "customer.add",
    "dimension.define",
    "dimension.list",
    "dimension.retire",
    "dimvalue.add",
    "dimvalue.close",
    "dimvalue.update",
    "doctype.define",
    "doctype.retire",
    "document.move",
    "externalid.map",
    "field.add",
    "field.list",
    "field.rename",
    "field.restore",
    "field.retire",
    "field.update",
    "followup.close",
    "grant.list",
    "hold.void",
    "import.apply",
    "import.cancel",
    "import.close",
    "import.describe",
    "import.list",
    "import.map",
    "import.preview",
    "import.upload",
    "item.add",
    "item.update",
    "key.report",
    "linkkind.define",
    "linkkind.retire",
    "location.add",
    "location.set",
    "measure.define",
    "measure.install",
    "measure.list",
    "measure.retire",
    "measure.uninstall",
    "note.add",
    "pack.begin",
    "pack.finish",
    "pack.list",
    "pack.release",
    "pack.retire",
    "party.add",
    "party.merge",
    "party.redact",
    "party.update",
    "payout.record",
    "permission.set",
    "profile.apply",
    "profile.export",
    "raterow.find",
    "raterow.set",
    "ratetable.define",
    "reconcile.report",
    "reorder.flag",
    "report.list",
    "report.retire",
    "report.save",
    "role.add",
    "role.grant",
    "role.revoke",
    "rule.install",
    "rule.list",
    "rule.retire",
    "rule.set",
    "rule.uninstall",
    "setting.define",
    "setting.get",
    "setting.list",
    "setting.retire",
    "setting.set",
    "setting.unset",
    "setup.answer",
    "setup.plan",
    "setup.questions",
    "signin.enrol",
    "signin.list",
    "signin.revoke",
    "state.hash",
    "subject.install",
    "subject.retire",
    "task.close",
    "taxcode.define",
    "taxcode.retire",
    "taxreturn.define",
    "taxreturn.retire",
    "template.define",
    "template.retire",
    "transfer.flag",
    "uncosted.flag",
    "unit.add",
    "unit.close",
    "unit.list",
    "unit.move",
    "unit.open",
    "unit.update",
    "variant.add",
    "variant.close",
];

/// The books themselves: who may read the journal reads the entries of stock and of cost of goods, a paper's own too. No shipped role that may
/// not read costs may read these; a business's own role can.
const BOOKS: &[&str] = &[
    "balance.list",
    "document.get",
    "entry.list",
    "event.list",
    "export.entries",
    "journal.post",
    "report.query",
    "report.render",
    "report.run",
    // the goods received, by their worth; and, as the reports by tax, by article
    "taxreturn.get",
];

/// Fields that are a cost by their name.
const FIELDS: &[&str] = &["cost_minor", "value_minor", "average_minor", "valuation"];

/// What a pair is sold at in these tests, at full price and at a discount.
const PRICES: [i64; 2] = [9999, 4999];

/// Whether an amount tells a cost: that of one to sixty shoes, a price with a cost added or taken away, or a figure the books of
/// this shop hold for goods (`known`).
fn tells(minor: i64, known: &BTreeSet<i64>) -> bool {
    let cost = |minor: i64| {
        minor >= 1000 && ((minor % COST == 0 && minor / COST <= 60) || known.contains(&minor))
    };
    cost(minor) || PRICES.iter().any(|price| cost((minor - price).abs()))
}

/// Whether a figure stands in a text as one: not as a piece of a hash, an id or a longer number, where any six digits stand now and
/// then (a hash of the chain held this shop's 105580 once, and the test failed for nothing).
fn stands(text: &str, figure: &str) -> bool {
    text.match_indices(figure).any(|(at, _)| {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
        !word(text[..at].chars().next_back()) && !word(text[at + figure.len()..].chars().next())
    })
}

#[test]
fn a_figure_in_a_hash_is_none() {
    assert!(stands(r#"{"balance":"105580"}"#, "105580"));
    assert!(stands("says 1055.80, but", "1055.80"));
    assert!(!stands("73ce8105580b86d7", "105580"));
    assert!(!stands("1105580", "105580"));
}

/// A cost in a text, as money is written; or the whole text one, in minor units. The seconds of a time are none.
fn written(text: &str, known: &BTreeSet<i64>) -> Option<String> {
    let bare = text.replace(',', "");
    if bare.len() >= 4 && bare.bytes().all(|b| b.is_ascii_digit()) {
        return bare
            .parse()
            .is_ok_and(|minor| tells(minor, known))
            .then_some(bare);
    }
    bare.split(|c: char| !c.is_ascii_digit() && c != '.' && c != ':')
        .map(|figure| figure.trim_matches('.'))
        .find(|figure| {
            figure.split_once('.').is_some_and(|(whole, cents)| {
                cents.len() == 2
                    && format!("{whole}{cents}")
                        .parse()
                        .is_ok_and(|minor| tells(minor, known))
            })
        })
        .map(str::to_string)
}

/// Every amount the shop's books hold for goods: what went into and out of their value, and what their value was.
async fn amounts_of_goods(s: &Shop) -> BTreeSet<i64> {
    fn numbers(value: &Value, found: &mut BTreeSet<i64>) {
        match value {
            Value::Object(fields) => fields.values().for_each(|inner| numbers(inner, found)),
            Value::Array(items) => items.iter().for_each(|inner| numbers(inner, found)),
            Value::Number(n) => found.extend(n.as_i64().map(i64::abs)),
            Value::String(text) => found.extend(text.parse::<i64>().map(i64::abs)),
            _ => {}
        }
    }
    let mut found: BTreeSet<i64> = sqlx::query_scalar(
        "select distinct abs(l.amount_minor) from kernel.entry_line l join kernel.account a on a.id = l.account_id \
          where l.amount_minor is not null and (l.values_variant_id is not null or a.code in ('COGS', 'STOCK-LOSSES'))",
    )
    .fetch_all(&s._db.owner)
    .await
    .unwrap()
    .into_iter()
    .collect();
    // and what the papers of goods received say of them: the tax tells the cost as well as the total does
    found.extend(
        sqlx::query_scalar::<_, i64>(
            "select distinct x.minor from kernel.document d \
               join kernel.document_line l on l.business_id = d.business_id and l.document_id = d.id \
              cross join lateral (values (d.total_minor), (d.tax_minor), (l.unit_price_minor), (l.total_minor), (l.tax_minor), \
                                         (l.total_minor - l.tax_minor)) x(minor) \
              where d.doc_type = 'stock_receipt' and x.minor is not null",
        )
        .fetch_all(&s._db.owner)
        .await
        .unwrap(),
    );
    let values: Vec<Value> = sqlx::query_scalar(
        "select result -> 'valuation' from kernel.event where result ? 'valuation'",
    )
    .fetch_all(&s._db.owner)
    .await
    .unwrap();
    assert!(
        !found.is_empty() && !values.is_empty(),
        "the shop moved no goods"
    );
    values.iter().for_each(|value| numbers(value, &mut found));
    found
}

fn search(value: &Value, path: &str, found: &mut BTreeSet<String>) {
    search_for(value, path, &BTreeSet::new(), found);
}

fn search_for(value: &Value, path: &str, known: &BTreeSet<i64>, found: &mut BTreeSet<String>) {
    match value {
        Value::Object(fields) => {
            if let Ok(file) = serde_json::from_value::<FileAnswer>(value.clone()) {
                let bytes = file.checked_bytes().unwrap();
                let text = if bytes.starts_with(b"%PDF-") {
                    read_back::text_of(&bytes).join("\n")
                } else {
                    String::from_utf8_lossy(&bytes).into_owned()
                };
                assert!(!text.trim().is_empty(), "{path}: nothing read of the file");
                return search_for(&json!(text), &format!("{path} (its text)"), known, found);
            }
            for (name, inner) in fields {
                if FIELDS.contains(&name.as_str()) {
                    found.insert(format!("{path}.{name}"));
                }
                search_for(inner, &format!("{path}.{name}"), known, found);
            }
        }
        Value::Array(items) => items
            .iter()
            .for_each(|item| search_for(item, &format!("{path}[]"), known, found)),
        Value::String(text) => {
            if let Some(figure) = written(text, known) {
                found.insert(format!("{path} says {figure}"));
            }
        }
        Value::Number(n) => {
            let n = n.as_i64().unwrap_or(0).abs();
            if tells(n, known) {
                found.insert(format!("{path} is {n}"));
            }
        }
        _ => {}
    }
}

/// Every cost an answer tells, wherever it stands in it.
fn costs(reply: &Reply) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    search(
        &serde_json::from_str(&reply.to_json()).unwrap(),
        "",
        &mut found,
    );
    found
}

/// What was asked of whom, and what the answers told.
#[derive(Default)]
struct Told {
    /// Commands and reads that went through for somebody.
    done: BTreeSet<String>,
    /// Why one did not, in the first answer that refused it: the one who may do most goes first.
    refused: BTreeMap<String, String>,
    /// Every answer, with its command and who had it: searched at the end, when all the costs of the shop are known.
    answers: Vec<(String, String, Value)>,
}

/// One actor's work.
struct Work<'a> {
    s: &'a Shop,
    actor: &'a str,
    told: &'a mut Told,
}

impl Work<'_> {
    fn note(&mut self, name: &str, reply: &Reply) {
        if reply.is_ok() {
            self.told.done.insert(name.to_string());
        } else if let Some(error) = reply.error_body() {
            let why = format!("{}: {}", self.actor, error.message);
            self.told.refused.entry(name.to_string()).or_insert(why);
        }
        // a business's own role that reads the journal reads the books
        if self.actor == "nocost" && BOOKS.contains(&name) {
            return;
        }
        let answer = serde_json::from_str(&reply.to_json()).unwrap();
        self.told
            .answers
            .push((name.to_string(), self.actor.to_string(), answer));
    }

    /// A command tried, done, and sent again. Its document, or the one given when it was not done.
    async fn does(&mut self, command: &str, inputs: Value, key: &str, other: &str) -> String {
        let request = CommandRequest {
            inputs: inputs.as_object().cloned().unwrap(),
            reason: None,
            source: None,
            state_token: None,
        };
        let me = who(self.actor);
        let key = format!("{key}-{}", me.actor);
        let mut document = other.to_string();
        for dry_run in [true, false, false] {
            let given = (!dry_run).then_some(key.as_str());
            let reply =
                ledger_services::run_as(&self.s.g, &me, command, &request, given, dry_run).await;
            self.note(command, &reply);
            if let Some(named) = reply.result_value().and_then(|done| {
                ["document", "count"]
                    .iter()
                    .find_map(|name| done[*name].as_str())
            }) {
                document = named.to_string();
            }
            // what waits is read by who asked for it
            if let Some(number) = reply
                .error_body()
                .and_then(|error| error.facts.get("request")?.as_str())
            {
                let asked = json!({"request": number});
                self.reads("approval.get", asked).await;
            }
        }
        document
    }

    async fn reads(&mut self, read: &str, inputs: Value) {
        let reply = ledger_services::read_as(
            &self.s.g,
            &who(self.actor),
            read,
            inputs.as_object().unwrap(),
        )
        .await;
        self.note(read, &reply);
    }
}

fn line() -> Value {
    json!({"sku": "SHOE-38", "quantity": "1", "unit_price": "99.99", "tax_code": "ES"})
}

fn pay(amount: &str) -> Value {
    json!([{"method": "cash", "amount": amount}])
}

fn shoes(quantity: &str) -> Value {
    json!([{"sku": "SHOE-38", "quantity": quantity}])
}

/// A day of the shop, by one actor: all that sells, gives back, moves, counts and reads goods.
async fn work(w: &mut Work<'_>, days: &(String, String)) {
    let (today, next_week) = days;
    let sale = || json!({"location": "LOC-BUGIS", "lines": [line()], "payments": pay("99.99")});
    let sold = w.does("sale.record", sale(), "s1", "OWN-S").await;
    let second = w.does("sale.record", sale(), "s2", "OWN-S").await;
    let mut cheap = sale();
    cheap["lines"][0]["discount"] = json!("50.00");
    cheap["payments"] = pay("49.99");
    w.does("sale.record", cheap, "held", "").await;
    let swap =
        json!({"of": sold, "returns": shoes("1"), "lines": [line()], "payments": pay("0.00")});
    w.does("exchange.record", swap, "x", "").await;
    let back =
        json!({"of": second, "lines": shoes("1"), "restock": true, "payments": pay("99.99")});
    let refund = w.does("refund.record", back, "r", "R-000001").await;
    w.does("refund.reverse", json!({"refund": refund}), "rr", "")
        .await;
    let bill = || json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [line()]});
    let paid = w.does("invoice.issue", bill(), "i1", "I-000001").await;
    let payment = w
        .does(
            "payment.record",
            json!({"invoice": paid, "method": "cash", "amount": "1.00"}),
            "p",
            "P-000001",
        )
        .await;
    w.does("payment.reverse", json!({"payment": payment}), "pr", "")
        .await;
    let voided = w.does("invoice.issue", bill(), "i2", "I-000001").await;
    w.does("invoice.void", json!({"invoice": voided}), "v", "")
        .await;
    let offer = json!({"lines": [line()], "valid_until": next_week, "location": "LOC-BUGIS"});
    let quote = w.does("quote.create", offer, "q", "Q-000001").await;
    let taken =
        json!({"quote": quote, "as": "sale", "location": "LOC-BUGIS", "payments": pay("99.99")});
    w.does("quote.accept", taken, "qa", "").await;
    let received = w
        .does("stock.receive", received(2), "in", "GR-000001")
        .await;
    w.does(
        "stock.move",
        json!({"from": "LOC-BUGIS", "to": "LOC-BACK", "lines": shoes("1")}),
        "mv",
        "",
    )
    .await;
    w.does(
        "stock.adjust",
        json!({"location": "LOC-BUGIS", "reason": "lost", "lines": shoes("1")}),
        "adj",
        "",
    )
    .await;
    for (key, last) in [("c1", "stockcount.post"), ("c2", "stockcount.cancel")] {
        let count = w
            .does(
                "stockcount.open",
                json!({"location": "LOC-BACK"}),
                key,
                "SC-000001",
            )
            .await;
        let counted = json!({"count": count, "lines": [{"sku": "SHOE-38", "counted": "0"}]});
        w.does("stockcount.record", counted, &format!("{key}-r"), "")
            .await;
        w.does(last, json!({"count": count}), &format!("{key}-e"), "")
            .await;
        // a clerk's post waits: the count must not stay open for the next actor
        w.s.g
            .run_as(
                &who("owner"),
                "stockcount.cancel",
                &CommandRequest {
                    inputs: json!({"count": count}).as_object().cloned().unwrap(),
                    reason: None,
                    source: None,
                    state_token: None,
                },
                Some(&format!("{key}-{count}-{}", w.actor)),
                false,
            )
            .await;
    }
    w.does(
        "reorder.set",
        json!({"sku": "SHOE-38", "location": "LOC-BUGIS", "min_qty": "2", "target_qty": "5"}),
        "re",
        "",
    )
    .await;
    let first_day = json!({"lines": [{"location": "LOC-BUGIS", "sku": "GIFT", "quantity": "1", "unit_cost": "26.37"}]});
    w.does("stock.open", first_day, "open", "").await;
    // a sale of its own to undo
    let third = json!({"location": "LOC-BUGIS", "lines": [line()], "payments": pay("99.99")});
    w.does("sale.record", third, "s3", "").await;
    let key = format!("s3-{}", who(w.actor).actor);
    w.does("event.reverse", json!({"event": key}), "er", "")
        .await;
    let books = json!({"kind": "money", "lines": [{"account": "CASH", "amount_minor": 100, "currency": "SGD"},
                                                  {"account": "SALES", "amount_minor": -100, "currency": "SGD"}]});
    w.does("journal.post", books, "j", "").await;
    let promised = json!({"kind": "quantity", "pending": true, "lines": [
        {"account": "LOC-BUGIS", "sku": "SHOE-38", "quantity": "-1"},
        {"account": "LOC-BACK", "sku": "SHOE-38", "quantity": "1"}]});
    w.does("journal.post", promised, "hold", "").await;
    let hold = format!("hold-{}", who(w.actor).actor);
    w.does("hold.post", json!({"hold": hold}), "hp", "").await;
    let asked =
        w.s.g
            .read_as(
                &who("owner"),
                "approval.list",
                json!({}).as_object().unwrap(),
            )
            .await;
    let waiting: Vec<String> = asked.result_value().unwrap()["requests"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|request| request["proposed_by"] != who(w.actor).actor.as_str())
        .filter_map(|request| request["request"].as_str().map(str::to_string))
        .collect();
    w.reads("approval.list", json!({})).await;
    for (n, command) in ["approval.approve", "approval.reject"]
        .into_iter()
        .enumerate()
    {
        if let Some(number) = waiting.get(n) {
            w.does(command, json!({"request": number}), command, "")
                .await;
        }
    }
    // one's own delivery with a tax code, large enough for its tax to be looked for; the owner's where one's own waits
    let taxed = w
        .does("stock.receive", received_with_tax(7), "taxed", OWNERS_TAXED)
        .await;
    let bill = json!({"receipt": taxed, "invoice": "INV-7", "invoiced_on": today});
    w.does("stock.invoice", bill, "bill", "").await;
    for number in [
        sold.as_str(),
        received.as_str(),
        taxed.as_str(),
        OWNERS_TAXED,
    ] {
        w.reads("document.get", json!({"number": number})).await;
        w.reads(
            "document.render",
            json!({"number": number, "format": "text"}),
        )
        .await;
    }
    for (read, inputs) in [
        ("stock.list", json!({})),
        ("stock.low", json!({"all": true})),
        ("report.run", json!({"code": "by-account"})),
        ("stock.uncosted", json!({})),
        ("stock.late", json!({})),
        ("task.list", json!({})),
        ("status.get", json!({})),
        ("business.describe", json!({})),
        ("record.list", json!({"type": "item"})),
        ("record.get", json!({"type": "item", "code": "SHOE"})),
        ("export.records", json!({"type": "item"})),
        ("customer.get", json!({"party": "P-AMY"})),
        ("customer.get", json!({"party": "P-SUPPLY"})),
        ("record.get", json!({"type": "party", "code": "P-SUPPLY"})),
        ("report.run", json!({"code": "tax-by-item"})),
        (
            "report.query",
            json!({"measures": ["tax_value", "tax_amount", "tax_gross"], "group_by": ["item", "document"]}),
        ),
        (
            "report.render",
            json!({"format": "csv", "measures": ["tax_value"], "group_by": ["item"]}),
        ),
        ("balance.list", json!({})),
        ("taxreturn.get", json!({"period": today[..7]})),
        ("event.list", json!({"limit": 100})),
        ("entry.list", json!({"from": today, "to": today})),
        ("export.entries", json!({"from": today, "to": today})),
        (
            "report.query",
            json!({"measures": ["amount_total"], "group_by": ["account", "item"]}),
        ),
        (
            "report.render",
            json!({"format": "csv", "measures": ["amount_total"], "group_by": ["account"]}),
        ),
        (
            "rule.check",
            json!({"applies_to": "command:sale.record", "condition": "order_discount > 0"}),
        ),
    ] {
        w.reads(read, inputs).await;
    }
    // undone: what an undoing answers, and what waits for a yes
    w.does("event.reverse", json!({"event": taxed}), "un-taxed", "")
        .await;
}

/// A rule of the business: what is lost over 10.00, by anybody.
fn loss_over_10(effect: &str) -> Value {
    json!({"code": "loss-over-10", "applies_to": "group:stock-losses", "fact": "amount_minor", "over": "1000",
           "currency": "SGD", "effect": effect})
}

/// The shop is registered for tax and has a return, which names the goods received by their worth.
async fn a_tax_return(s: &Shop) {
    const RETURN: &str = r#"
[pack]
code = "ref-return"
kind = "domain"
version = "1.0"
publisher = "TensorQuay"
for_tests = true
requires = [{ code = "ref-sales-country", version = "1.x" }]

[[settings]]
code = "tax.registered"
label = "Registered for tax"
shape = "flag"
from_a_date = true
until_used = true

[[tax_returns]]
code = "ref"
name = "Tax return"
tax_name = "GST"
currency = "SGD"
lines = [{ box = "3", words = "Exempt", side = "sale", take = "value", codes = ["ES"] }]
uncoded = [{ doc_type = "stock_receipt", one = "receipt", many = "receipts", words = "look at them.", without_lines = true }]
"#;
    let installer = Gate::open_as_installer(s._db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let manifest = Manifest::parse(RETURN).unwrap();
    let outcome = install(&installer, &manifest, false, None).await;
    assert!(matches!(outcome, Outcome::Installed { .. }), "{outcome:?}");
    for (code, value) in [
        ("tax.registration_no", "M90312345A"),
        ("tax.registered", "true"),
    ] {
        let given = json!({"code": code, "value": value, "valid_from": "2022-01-01"});
        ok(&s.g, "owner", "setting.set", given, code).await;
    }
}

/// Someone wrote round the kernel: the value of the shoes is 1.00 off for one night, and the comparison finds it.
async fn a_night_with_a_difference(s: &Shop) {
    for off in [100, -100] {
        sqlx::query("update kernel.valuation set amount_minor = amount_minor + $1")
            .bind(off)
            .execute(&s._db.owner)
            .await
            .unwrap();
        if off > 0 {
            s.g.run_job("reconcile", "test").await.unwrap();
        }
    }
}

#[tokio::test]
async fn nobody_without_the_class_is_told_a_cost() {
    let s = shop().await;
    // somebody who may do everything a role can be given, but read costs
    let groups: BTreeSet<&str> = {
        let modules = modules();
        let catalogue = modules.catalogue();
        let registry = catalogue.registry();
        registry
            .commands
            .iter()
            .chain(&registry.reads)
            .map(|info| catalogue.group(&info.name))
            .collect()
    };
    let groups: Vec<&str> = groups.into_iter().collect();
    all_but_costs(&s, &groups).await;
    let report =
        json!({"code": "by-account", "measures": ["amount_total"], "group_by": ["account"]});
    ok(&s.g, "owner", "report.save", report, "report").await;
    let by_item = json!({"code": "tax-by-item", "measures": ["tax_value"], "group_by": ["item"]});
    ok(&s.g, "owner", "report.save", by_item, "by-item").await;
    a_tax_return(&s).await;
    let days: (String, String) = sqlx::query_as(
        "select (now() at time zone 'Asia/Singapore')::date::text, ((now() at time zone 'Asia/Singapore')::date + 7)::text",
    )
    .fetch_one(&s._db.owner)
    .await
    .unwrap();

    // goods at two costs, so an average is neither; a rule of the business on what is lost; and a night that found a difference
    let mut dearer = received(3);
    dearer["lines"][0]["unit_cost"] = json!("31.11");
    ok(&s.g, "owner", "stock.receive", dearer, "dearer").await;
    let taxed = ok(
        &s.g,
        "owner",
        "stock.receive",
        received_with_tax(11),
        "taxed",
    )
    .await;
    assert_eq!(
        (&taxed["document"], &taxed["owed_minor"]),
        (&json!(OWNERS_TAXED), &json!(31618))
    );
    let mut loss = loss_over_10("approval");
    loss["roles"] = json!(["staff", "back-office-agent"]);
    ok(&s.g, "owner", "rule.set", loss, "loss").await;
    // what goods were there before the ledger comes from
    for (code, kind) in [("BND-OPENING", "boundary"), ("OPENING", "money")] {
        let mut account = json!({"code": code, "name": code, "kind": kind, "allow_negative": true});
        if kind == "money" {
            account["currency"] = json!("SGD");
        }
        ok(&s.g, "owner", "account.add", account, code).await;
    }
    // another's request, for the first to decide
    let lost = json!({"location": "LOC-BUGIS", "reason": "lost", "lines": shoes("1")});
    let held = run(&s.g, "sam", "stock.adjust", lost, "first").await;
    assert!(held.error_body().is_some(), "{held:?}");
    a_night_with_a_difference(&s).await;

    let mut told = Told::default();
    for actor in [
        "nocost",
        "sam",
        "sam-assistant for sam",
        "sam-office for sam",
    ] {
        let mut w = Work {
            s: &s,
            actor,
            told: &mut told,
        };
        work(&mut w, &days).await;
    }

    // every command and read is worked above, or stands in the list as one without goods
    let registry = s.g.registry();
    let every: BTreeSet<String> = registry
        .commands
        .iter()
        .chain(&registry.reads)
        .map(|info| info.name.clone())
        .collect();
    let listed: BTreeSet<String> = NO_GOODS.iter().map(|name| name.to_string()).collect();
    let missed: Vec<String> = every
        .iter()
        .filter(|name| !told.done.contains(*name) && !listed.contains(*name))
        .map(|name| format!("{name} ({:?})", told.refused.get(name)))
        .collect();
    let gone: Vec<&String> = listed
        .iter()
        .filter(|name| !every.contains(*name) || told.done.contains(*name))
        .collect();
    let known = amounts_of_goods(&s).await;
    for minor in [2611, 31618, 1661, 20120] {
        assert!(known.contains(&minor), "no paper says {minor}: {known:?}");
    }
    let mut leaks: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
    for (name, actor, answer) in &told.answers {
        let mut found = BTreeSet::new();
        search_for(answer, "", &known, &mut found);
        if !found.is_empty() {
            leaks
                .entry((name.clone(), actor.clone()))
                .or_default()
                .extend(found);
        }
    }
    let leaks: Vec<String> = leaks
        .iter()
        .map(|((name, actor), found)| {
            format!(
                "{name} tells {actor}: {}",
                found.iter().cloned().collect::<Vec<_>>().join(", ")
            )
        })
        .collect();
    assert!(
        leaks.is_empty(),
        "costs told:\n{}\nnot worked: {missed:?}",
        leaks.join("\n")
    );
    assert!(
        missed.is_empty(),
        "neither worked here nor said to be without goods: {missed:?}"
    );
    assert!(
        gone.is_empty(),
        "in the list, yet worked here or no command any more: {gone:?}"
    );
}

/// The tax of what came in tells its cost, and so does what is owed for it: 9% of 26.37 is 2.37. Who may not read costs is told neither.
#[tokio::test]
async fn the_tax_of_goods_received_is_a_cost() {
    let s = shop().await;
    let mut came = received(1);
    came["lines"][0]["tax_code"] = json!("TX");
    for (actor, told) in [
        ("owner", true),
        ("sam", false),
        ("sam-office for sam", false),
    ] {
        let key = format!("tax-{}", who(actor).actor);
        let done = ok(&s.g, actor, "stock.receive", came.clone(), &key).await;
        let line = &done["lines"][0];
        assert_eq!(line["tax_code"], "TX", "{actor}: {done}");
        assert_eq!(
            (line["tax_minor"].as_i64(), done["owed_minor"].as_i64()),
            if told {
                (Some(237), Some(2874))
            } else {
                (None, None)
            },
            "{actor}: {done}"
        );
    }
}

/// Who may read costs is told them as before, and the event keeps them whoever sold.
#[tokio::test]
async fn who_may_read_costs_is_told_them() {
    let s = shop().await;
    let sale = || json!({"location": "LOC-BUGIS", "lines": [line()], "payments": pay("99.99")});
    for actor in ["owner", "mei", "mei-office for mei"] {
        let key = format!("s-{}", who(actor).actor);
        let done = ok(&s.g, actor, "sale.record", sale(), &key).await;
        assert_eq!(done["lines"][0]["cost_minor"], json!(COST), "{actor}");
    }
    let clerk = ok(&s.g, "sam", "sale.record", sale(), "s-sam").await;
    assert!(
        clerk["lines"][0].get("cost_minor").is_none(),
        "left out without a trace: {clerk}"
    );
    let kept: Value =
        sqlx::query_scalar("select result from kernel.event where idempotency_key = 's-sam'")
            .fetch_one(&s._db.owner)
            .await
            .unwrap();
    assert_eq!(
        kept["lines"][0]["cost_minor"],
        json!(COST),
        "the event keeps it"
    );
}

/// An answer sent again is told by what its reader may read now, not by what they might when it was made.
#[tokio::test]
async fn an_answer_sent_again_is_judged_anew() {
    let s = shop().await;
    let sale = || json!({"location": "LOC-BUGIS", "lines": [line()], "payments": pay("99.99")});
    ok(
        &s.g,
        "owner",
        "role.grant",
        json!({"actor": "sam", "role": "accountant", "units": ["ROOT"]}),
        "more",
    )
    .await;
    let first = ok(&s.g, "sam", "sale.record", sale(), "s").await;
    assert_eq!(first["lines"][0]["cost_minor"], json!(COST));
    let grant: String = sqlx::query_scalar(
        "select result ->> 'grant' from kernel.event where idempotency_key = 'more'",
    )
    .fetch_one(&s._db.owner)
    .await
    .unwrap();
    ok(
        &s.g,
        "owner",
        "role.revoke",
        json!({"grant": grant}),
        "less",
    )
    .await;
    let again = run(&s.g, "sam", "sale.record", sale(), "s").await;
    assert!(again.is_ok() && again.is_replayed(), "{again:?}");
    assert_eq!(costs(&again), BTreeSet::new());
}

/// `describe` says that a result holds a cost, and that it is for who may read costs.
#[tokio::test]
async fn describe_says_what_is_left_out() {
    let s = shop().await;
    let said = s.g.describe("sale.record").await.unwrap();
    assert_eq!(
        said["left_out"],
        json!({"cost": ["lines.cost_minor"]}),
        "{said}"
    );
    assert!(
        s.g.describe("payment.record")
            .await
            .unwrap()
            .get("left_out")
            .is_none()
    );
}

struct Answer {
    status: u16,
    head: String,
    text: String,
}

fn http(
    service: &Service,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Answer {
    let address = service.url.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
    stream.write_all(head.as_bytes()).unwrap();
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    let answer = String::from_utf8_lossy(&answer).into_owned();
    let (head, text) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    Answer {
        status,
        head: head.to_string(),
        text: text.to_string(),
    }
}

const FORM: (&str, &str) = ("Content-Type", "application/x-www-form-urlencoded");

fn code_of(seed: &[u8], ahead: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    Totp::DEFAULT.code(seed, Totp::DEFAULT.step(now) + ahead)
}

/// The secret on an enrolment page, as bytes: base32, five bits a character.
fn secret_on(page: &str) -> Vec<u8> {
    let start = page.find("secret=").expect("the secret on the page") + "secret=".len();
    let (mut buffer, mut bits, mut bytes) = (0_u32, 0_u32, Vec::new());
    for c in page[start..].bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'2'..=b'7' => c - b'2' + 26,
            _ => break,
        };
        buffer = (buffer << 5) | u32::from(value);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
        }
    }
    bytes
}

/// Somebody who may do all but read costs: `nocost`, by a role with every group of `groups`.
async fn all_but_costs(s: &Shop, groups: &[&str]) {
    ok(
        &s.g,
        "owner",
        "role.add",
        json!({"code": "all-but-costs", "name": "All but costs"}),
        "role",
    )
    .await;
    for group in groups {
        let asked =
            json!({"role": "all-but-costs", "resource": format!("group:{group}"), "scope": "all"});
        ok(
            &s.g,
            "owner",
            "permission.set",
            asked,
            &format!("may-{group}"),
        )
        .await;
    }
    ok(
        &s.g,
        "owner",
        "actor.add",
        json!({"code": "nocost", "kind": "person"}),
        "nocost",
    )
    .await;
    let grant = json!({"actor": "nocost", "role": "all-but-costs", "units": ["ROOT"]});
    ok(&s.g, "owner", "role.grant", grant, "g-nocost").await;
}

/// The approval page of a clerk's stock loss, read and approved by a person who may not read costs.
#[tokio::test]
async fn the_approval_page_tells_no_cost() {
    let s = shop().await;
    all_but_costs(
        &s,
        &[
            "approval",
            "stock",
            "stock-losses",
            "journal-read",
            "master-data-read",
        ],
    )
    .await;
    let folder = std::env::temp_dir().join(format!("ledger-costs-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let key = folder.join("page.key");
    std::fs::write(
        &key,
        "4f1c2a9d7e3b5c6a8d9e0f1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e\n",
    )
    .unwrap();
    let mut command = service_command(&s._db);
    command.env("LEDGER_PAGE_KEY_FILE", &key);
    let service = Service::start_from(command, Stdio::null());
    std::fs::remove_dir_all(&folder).unwrap();

    let lost = json!({"location": "LOC-BUGIS", "reason": "lost", "lines": shoes("2")});
    let held = run(&s.g, "sam", "stock.adjust", lost, "lost").await;
    let request = held.error_body().unwrap().facts["request"]
        .as_str()
        .unwrap()
        .to_string();

    let bearer = format!("Bearer {}", s._db.credential("owner").await);
    let asked = json!({"inputs": {"actor": "nocost"}}).to_string();
    let enrolled = http(
        &service,
        "POST",
        "/v1/commands/signin.enrol",
        &[
            ("Authorization", &bearer),
            ("Idempotency-Key", "enrol"),
            ("Content-Type", "application/json"),
        ],
        &asked,
    );
    let reply: Value =
        serde_json::from_str(&enrolled.text).unwrap_or_else(|_| panic!("{}", enrolled.text));
    let link = reply["result"]["link"]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"));
    let link = &link[link.find("/approve/").unwrap()..];
    let seed = secret_on(&http(&service, "GET", link, &[], "").text);
    let done = http(
        &service,
        "POST",
        link,
        &[FORM],
        &format!("code={}", code_of(&seed, 0)),
    );
    assert_eq!(done.status, 200, "{}", done.text);

    let page = format!("/approve/{request}");
    let signed = http(
        &service,
        "POST",
        &page,
        &[FORM],
        &format!("actor=nocost&code={}", code_of(&seed, 1)),
    );
    assert_eq!(signed.status, 303, "{}", signed.text);
    let cookie = signed
        .head
        .lines()
        .find_map(|line| {
            line.split_once(':')
                .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
        })
        .map(|(_, set)| set.trim().split(';').next().unwrap().to_string())
        .unwrap();
    let shown = http(&service, "GET", &page, &[("Cookie", &cookie)], "");
    assert!(
        shown.text.contains("SHOE-38"),
        "the request is shown: {}",
        shown.text
    );
    let at = shown.text.find("name=\"form\" value=\"").unwrap() + 19;
    let form: String = shown.text[at..]
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    let decided = http(
        &service,
        "POST",
        &format!("{page}/decision"),
        &[("Cookie", &cookie), FORM],
        &format!("form={form}&decision=approve"),
    );
    let after = http(&service, "GET", &page, &[("Cookie", &cookie)], "");
    let status: String =
        sqlx::query_scalar("select status from control.pending_command where number = $1")
            .bind(&request)
            .fetch_one(&s._db.owner)
            .await
            .unwrap();
    assert_eq!(status, "committed", "{}", decided.text);
    let known = amounts_of_goods(&s).await;
    for (what, answer) in [
        ("the request", &shown),
        ("the decision", &decided),
        ("after it", &after),
    ] {
        assert_eq!(
            written(&answer.text, &known),
            None,
            "{what}: {}",
            answer.text
        );
    }
}

/// An agent of a clerk over MCP: the sale tried, made and sent again, and what `describe` and the tools say.
#[tokio::test]
async fn an_agent_over_mcp_is_told_no_cost() {
    let s = shop().await;
    let service = Service::start(&s._db);
    let sale = || json!({"location": "LOC-BUGIS", "lines": [line()], "payments": pay("99.99")});
    for agent in ["sam-assistant", "sam-office"] {
        let bearer = format!("Bearer {}", s._db.credential(agent).await);
        for dry_run in [true, false, false] {
            let mut arguments = sale();
            if dry_run {
                arguments["dry_run"] = json!(true);
            } else {
                arguments["key"] = json!(format!("mcp-{agent}"));
            }
            let message = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                                 "params": {"name": "sale_record", "arguments": arguments}});
            let answer = http(
                &service,
                "POST",
                "/mcp",
                &[
                    ("Authorization", &bearer),
                    ("Content-Type", "application/json"),
                    ("Accept", "application/json, text/event-stream"),
                ],
                &message.to_string(),
            );
            let said: Value =
                serde_json::from_str(&answer.text).unwrap_or_else(|_| panic!("{}", answer.text));
            assert!(
                !said["result"]["isError"].as_bool().unwrap_or(false),
                "{said}"
            );
            let mut found = BTreeSet::new();
            search(&said, "", &mut found);
            assert!(
                found.is_empty() && !answer.text.contains("cost_minor"),
                "{agent}: {found:?}"
            );
        }
    }
}

/// A limit on an amount is kept on what a loss, a void or a reversal wrote, the goods' cost in it: its refusal says that it
/// is over, and to who may read costs by how much. So too under its key, and in the list of requests.
#[tokio::test]
async fn a_refusal_over_a_limit_tells_no_cost() {
    let s = shop().await;
    // the journal too: who may not read an invoice is told there is none
    all_but_costs(&s, &["stock", "approval", "journal-read"]).await;
    let small = json!({"role": "all-but-costs", "resource": "group:stock-losses", "scope": "all",
                       "limits": {"amount_minor": "1000", "currency": "SGD"}});
    ok(&s.g, "owner", "permission.set", small, "small").await;
    let lost = || json!({"location": "LOC-BUGIS", "reason": "lost", "lines": shoes("1")});
    for key in ["l1", "l1"] {
        let reply = run(&s.g, "nocost", "stock.adjust", lost(), key).await;
        let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
        assert_eq!(error.rule.as_ref().unwrap().id, "access.limit-amount");
        assert!(
            error.message.contains("1000 SGD") || error.message.contains("1000"),
            "{error:?}"
        );
        assert_eq!(costs(&reply), BTreeSet::new());
        assert!(!stands(&reply.to_json(), "2637"), "{reply:?}");
    }
    // a void moves the price and the cost: 99.99 and 26.37 are 126.36, and whoever knows the price knows the rest
    let voids = json!({"role": "all-but-costs", "resource": "command:invoice.void", "scope": "all",
                       "limits": {"amount_minor": "1000", "currency": "SGD"}});
    ok(&s.g, "owner", "permission.set", voids, "voids").await;
    let bill = json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [line()]});
    let billed = ok(&s.g, "owner", "invoice.issue", bill, "bill").await;
    let gone = json!({"invoice": billed["document"]});
    let reply = run(&s.g, "nocost", "invoice.void", gone, "void").await;
    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(
        error.rule.as_ref().map(|rule| rule.id.as_str()),
        Some("access.limit-amount"),
        "{error:?}"
    );
    assert_eq!(costs(&reply), BTreeSet::new());
    // the same limit for who may read costs says the amount
    let cost = json!({"role": "all-but-costs", "resource": "class:cost", "scope": "all"});
    ok(&s.g, "owner", "permission.set", cost, "cost").await;
    let told = run(&s.g, "nocost", "stock.adjust", lost(), "l2").await;
    assert!(told.to_json().contains("2637"), "{told:?}");
}

/// The papers a customer gets, drawn by the service as PDF and as text for who reads documents and not costs. (The page of goods
/// received is none: it shows its entries, and is the books'.)
#[tokio::test]
async fn a_paper_tells_no_cost() {
    let s = shop().await;
    all_but_costs(&s, &["journal-read", "self"]).await;
    let mut command = service_command(&s._db);
    command.env(
        "LEDGER_FONTS_DIR",
        format!(
            "{}/../ledger-services/tests/fixtures/fonts",
            env!("CARGO_MANIFEST_DIR")
        ),
    );
    let service = Service::start_from(command, Stdio::null());
    let sale = json!({"location": "LOC-BUGIS", "lines": [line()], "payments": pay("99.99")});
    let sold = ok(&s.g, "owner", "sale.record", sale, "s").await["document"].clone();
    let bill = json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [line()]});
    let billed = ok(&s.g, "owner", "invoice.issue", bill, "i").await["document"].clone();
    let back = json!({"of": sold, "lines": shoes("1"), "restock": true, "payments": pay("99.99")});
    let refunded = ok(&s.g, "owner", "refund.record", back, "r").await["document"].clone();
    let bearer = format!("Bearer {}", s._db.credential("nocost").await);
    for number in [sold, billed, refunded] {
        let number = number.as_str().unwrap();
        for format in ["pdf", "text"] {
            let path = format!("/v1/reads/document.render?number={number}&format={format}");
            let answer = http(&service, "GET", &path, &[("Authorization", &bearer)], "");
            let said: Value =
                serde_json::from_str(&answer.text).unwrap_or_else(|_| panic!("{}", answer.text));
            assert_eq!(said["ok"], true, "{number} as {format}: {said}");
            let mut found = BTreeSet::new();
            search(&said, "", &mut found);
            assert!(found.is_empty(), "{number} as {format}: {found:?}");
        }
    }
}

/// An agent reads a cost only if it and its person both may: in its own answers, and in the events it reads.
#[tokio::test]
async fn an_agent_and_its_person_must_both_read_costs() {
    let s = shop().await;
    // an assistant of a manager who may, and a back-office agent, which may, of a clerk who may not
    let sale = || json!({"location": "LOC-BUGIS", "lines": [line()], "payments": pay("99.99")});
    for (actor, told) in [
        ("mei-assistant for mei", false),
        ("sam-office for sam", false),
        ("mei-office for mei", true),
    ] {
        let key = format!("s-{}", who(actor).actor);
        let reply = run(&s.g, actor, "sale.record", sale(), &key).await;
        assert!(reply.is_ok(), "{actor}: {reply:?}");
        assert_eq!(!costs(&reply).is_empty(), told, "{actor}: {reply:?}");
    }
    let role = json!({"code": "events", "name": "Reads events"});
    ok(&s.g, "owner", "role.add", role, "events").await;
    let audit = json!({"role": "events", "resource": "group:audit", "scope": "all"});
    ok(&s.g, "owner", "permission.set", audit, "audit").await;
    for actor in ["mei", "mei-assistant", "mei-office"] {
        let grant = json!({"actor": actor, "role": "events", "units": ["ROOT"]});
        ok(&s.g, "owner", "role.grant", grant, &format!("e-{actor}")).await;
    }
    for (actor, told) in [
        ("mei", true),
        ("mei-office for mei", true),
        ("mei-assistant for mei", false),
    ] {
        let asked = json!({"limit": 1000});
        let page =
            s.g.read_as(&who(actor), "event.list", asked.as_object().unwrap())
                .await;
        let events = page.result_value().unwrap()["events"].to_string();
        assert!(events.contains("\"stock.receive\"") && events.contains("\"sale.record\""));
        assert_eq!(!costs(&page).is_empty(), told, "{actor}: {events}");
    }
    let stored: Value =
        sqlx::query_scalar("select inputs from kernel.event where idempotency_key = 'r0'")
            .fetch_one(&s._db.owner)
            .await
            .unwrap();
    assert_eq!(
        stored["lines"][0]["unit_cost"],
        json!("26.37"),
        "the event keeps it"
    );
}

/// A file of commands by a clerk's key: each line's answer is the service's own.
#[tokio::test]
async fn a_file_of_commands_tells_no_cost() {
    let s = shop().await;
    let service = Service::start(&s._db);
    let tql = std::path::PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name("tql");
    assert!(tql.exists(), "tql is not built: run the whole check first");
    let file = std::env::temp_dir().join(format!("ledger-costs-{}.txt", std::process::id()));
    let sale = "sale record --location LOC-BUGIS --line sku=SHOE-38,quantity=1,unit_price=99.99,tax_code=ES \
                --payment method=cash,amount=99.99";
    std::fs::write(&file, format!("{sale} --dry-run\n{sale}\n")).unwrap();
    let credential = s._db.credential("sam").await;
    let mut said = Vec::new();
    // the second time every line is sent again
    for _ in 0..2 {
        let out = Command::new(&tql)
            .args(["apply", "-f", file.to_str().unwrap()])
            .env_clear()
            .env("LEDGER_URL", &service.url)
            .env("LEDGER_CREDENTIAL", &credential)
            .output()
            .unwrap();
        said.push((
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        ));
    }
    std::fs::remove_file(&file).unwrap();
    for (code, text) in said {
        assert_eq!(code, Some(0), "{text}");
        assert!(
            text.contains("S-0000"),
            "the sale's answer is there: {text}"
        );
        let mut found = BTreeSet::new();
        search(&serde_json::from_str(&text).unwrap(), "", &mut found);
        assert!(found.is_empty(), "{found:?}");
    }
}

/// A request refused when it is approved keeps why, for whoever finds it: over a limit, without the amount.
#[tokio::test]
async fn a_request_s_reason_tells_no_cost() {
    let s = shop().await;
    all_but_costs(&s, &["approval", "stock-losses"]).await;
    let lost = json!({"location": "LOC-BUGIS", "reason": "lost", "lines": shoes("1")});
    let held = run(&s.g, "sam", "stock.adjust", lost, "lost").await;
    let request = held.error_body().unwrap().facts["request"].clone();
    // staff get a limit while it waits
    let small = json!({"role": "staff", "resource": "group:stock-losses", "scope": "unit",
                       "limits": {"amount_minor": "1000", "currency": "SGD"}});
    ok(&s.g, "owner", "permission.set", small, "small").await;
    let refused = run(
        &s.g,
        "nocost",
        "approval.approve",
        json!({"request": request}),
        "a",
    )
    .await;
    let error = refused.error_body().unwrap();
    assert_eq!(
        error.rule.as_ref().unwrap().id,
        "access.limit-amount",
        "{error:?}"
    );
    assert!(!stands(&refused.to_json(), "2637"), "{refused:?}");
    let reason: String =
        sqlx::query_scalar("select reason from control.pending_command where number = $1")
            .bind(request.as_str())
            .fetch_one(&s._db.owner)
            .await
            .unwrap();
    assert!(
        reason.contains("over the limit") && !stands(&reason, "2637"),
        "{reason}"
    );
}

/// A rule of the business on an amount holds or refuses what is lost, and says its bound and not what it read: tried, asked, and
/// where another rule comes first. Of a void too, whose sum has the cost in it. Who may read costs reads the figure.
#[tokio::test]
async fn a_rule_on_an_amount_tells_no_cost() {
    let s = shop().await;
    let lost = || json!({"location": "LOC-BUGIS", "reason": "lost", "lines": shoes("1")});
    let bill = json!({"party": "P-AMY", "location": "LOC-BUGIS", "lines": [line()]});
    let billed = ok(&s.g, "owner", "invoice.issue", bill, "bill").await;
    let gone = json!({"invoice": billed["document"]});
    let mut voids = loss_over_10("approval");
    voids["code"] = json!("void-over-10");
    voids["applies_to"] = json!("command:invoice.void");
    ok(&s.g, "owner", "rule.set", voids, "voids").await;
    for effect in ["approval", "refuse"] {
        ok(&s.g, "owner", "rule.set", loss_over_10(effect), effect).await;
        for actor in ["sam", "sam-assistant for sam", "sam-office for sam", "mei"] {
            for (command, inputs) in [("stock.adjust", lost()), ("invoice.void", gone.clone())] {
                for dry_run in [true, false] {
                    let request = CommandRequest {
                        inputs: inputs.as_object().cloned().unwrap(),
                        reason: None,
                        source: None,
                        state_token: None,
                    };
                    let key = format!("{effect}-{command}-{}", who(actor).actor);
                    let given = (!dry_run).then_some(key.as_str());
                    let reply =
                        s.g.run_as(&who(actor), command, &request, given, dry_run)
                            .await;
                    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
                    if error.code == ledger_api::ErrorCode::Forbidden {
                        assert!(actor.contains(" for "), "{actor} {command}: {error:?}");
                        continue;
                    }
                    let rules = error.facts["rules"].to_string();
                    assert!(
                        rules.contains("-over-10") && rules.contains("1000"),
                        "{rules}"
                    );
                    assert_eq!(
                        costs(&reply).is_empty(),
                        actor != "mei",
                        "{actor} {command} {effect}, tried {dry_run}: {error:?}"
                    );
                }
            }
        }
    }
}

/// The nightly comparison opens a task that every role reads. Staff read where a difference is, and not the value of the goods;
/// a manager reads both figures. So in the event of it.
#[tokio::test]
async fn the_night_tells_staff_no_cost() {
    let s = shop().await;
    all_but_costs(&s, &["audit"]).await;
    a_night_with_a_difference(&s).await;
    let empty = serde_json::Map::new();
    for (actor, told) in [
        ("sam", false),
        ("sam-assistant for sam", false),
        ("mei", true),
    ] {
        let reply = s.g.read_as(&who(actor), "task.list", &empty).await;
        let tasks = reply.result_value().unwrap()["tasks"].to_string();
        assert!(
            tasks.contains("INVENTORY") && tasks.contains("SHOE-38"),
            "{actor}: {tasks}"
        );
        // forty at 26.37, and 1.00 off
        assert_eq!(
            stands(&tasks, "1055.80") || stands(&tasks, "105580"),
            told,
            "{actor}: {tasks}"
        );
        assert_eq!(!costs(&reply).is_empty(), told, "{actor}: {tasks}");
    }
    let page = json!({"limit": 1000});
    let events =
        s.g.read_as(&who("nocost"), "event.list", page.as_object().unwrap())
            .await;
    let listed = events.result_value().unwrap()["events"].to_string();
    assert!(listed.contains("reconcile.report"), "{listed}");
    assert!(
        !stands(&listed, "105580") && !stands(&listed, "1055.80"),
        "{listed}"
    );
    assert_eq!(costs(&events), BTreeSet::new());
}

/// Goods received that wait for a yes stand in the events as a request, with what was typed. Who decides reads the cost, as they
/// must see what they decide; who reads events decides nothing.
#[tokio::test]
async fn a_held_receipt_in_the_events_tells_no_cost() {
    let s = shop().await;
    all_but_costs(&s, &["audit"]).await;
    let mut rule = loss_over_10("approval");
    rule["code"] = json!("in-over-10");
    rule["applies_to"] = json!("command:stock.receive");
    ok(&s.g, "owner", "rule.set", rule, "rule").await;
    let reply = run(&s.g, "mei", "stock.receive", received(2), "in").await;
    assert_eq!(
        reply.error_body().unwrap().rule.as_ref().unwrap().id,
        "in-over-10"
    );
    let page = json!({"limit": 1000});
    for (actor, told) in [("nocost", false), ("owner", true)] {
        let events =
            s.g.read_as(&who(actor), "event.list", page.as_object().unwrap())
                .await;
        let request = events.result_value().unwrap()["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|event| event["command"] == "approval.request")
            .unwrap()
            .to_string();
        assert!(request.contains("P-SUPPLY"), "{request}");
        assert_eq!(request.contains("26.37"), told, "{actor}: {request}");
    }
}
