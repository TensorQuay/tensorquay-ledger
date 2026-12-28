//! M5's exit test, the parts not yet shown through `tql` and the real service (milestone M5, task 11;
//! `m5-dictionary-rules-calculations.md`, section 1): the dictionary's cases DIC-005 to DIC-010 by commands, and the
//! rules' RUL-002, 004, 006 and 009, with an expression checked and said in words by `tql rule check`. DIC-001 and
//! DIC-002 are task 4's proof (`T4-proof.sh`); CAL-003, 004 and 014 task 9's (`recheck.rs`); ACC-005 and ACC-011 the
//! access table's (`access_table.rs`). Written before the run it checks.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Command;

mod support;
use support::Service;

fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{} is not built: run the whole check first",
        path.display()
    );
    path
}

fn tql(url: &str, credential: &str, arguments: &[&str]) -> (i32, Value) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", url)
        .env("LEDGER_CREDENTIAL", credential)
        .arg("--output")
        .arg("json")
        .output()
        .unwrap();
    let reply = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    (out.status.code().unwrap_or(-1), reply)
}

fn message(reply: &Value) -> String {
    reply["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

/// A rule of the module layer, written by the installer at set-up: the database's owner.
async fn install(db: &TestDb, rule: Value) {
    let business: String = sqlx::query_scalar("select id::text from foundation.business limit 1")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let mut tx = db.owner.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(&business)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("select control.install_rule($1)")
        .bind(&rule)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn m5_exit_the_dictionary_and_the_rules_through_tql() {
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
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let owner = db.credential("owner").await;
    let service = Service::start(&db);
    let url = service.url.clone();
    let as_owner = |args: &[&str]| tql(&url, &owner, args);
    let done = |args: &[&str]| {
        let (code, reply) = as_owner(args);
        assert_eq!(code, 0, "{args:?}: {reply}");
        reply
    };
    for (code, key) in [("CASH", "a1"), ("SALES", "a2")] {
        done(&[
            "account",
            "add",
            "--code",
            code,
            "--name",
            code,
            "--kind",
            "money",
            "--currency",
            "SGD",
            "--allow-negative",
            "true",
            "--key",
            key,
        ]);
    }

    // DIC-005: a required field missing on add is named
    done(&[
        "field",
        "add",
        "--record-type",
        "party",
        "--name",
        "tax_ref",
        "--data-type",
        "text",
        "--required",
        "true",
        "--key",
        "f1",
    ]);
    let (code, reply) = as_owner(&[
        "party",
        "add",
        "--code",
        "P-NOREF",
        "--kind",
        "organisation",
        "--name",
        "No Ref",
        "--roles",
        "supplier",
        "--key",
        "p1",
    ]);
    assert_eq!(code, 4, "{reply}");
    // named as the field, or as tql's flag for it
    assert!(
        message(&reply).contains("tax_ref") || message(&reply).contains("--tax-ref"),
        "{reply}"
    );
    done(&[
        "party",
        "add",
        "--code",
        "P-REF",
        "--kind",
        "organisation",
        "--name",
        "With Ref",
        "--roles",
        "supplier",
        "--tax-ref",
        "T-001",
        "--key",
        "p2",
    ]);

    // DIC-006: a value outside the allowed ones is refused; no value takes the default
    done(&[
        "field",
        "add",
        "--record-type",
        "item",
        "--name",
        "season",
        "--data-type",
        "choice",
        "--allowed-values",
        "SS26,AW26",
        "--default",
        "SS26",
        "--key",
        "f2",
    ]);
    let (code, reply) = as_owner(&[
        "item",
        "add",
        "--code",
        "BAG",
        "--name",
        "Bag",
        "--variant",
        "sku=BAG-1",
        "--season",
        "XX99",
        "--key",
        "i1",
    ]);
    assert_eq!(code, 4, "{reply}");
    done(&[
        "item",
        "add",
        "--code",
        "BAG",
        "--name",
        "Bag",
        "--variant",
        "sku=BAG-1",
        "--key",
        "i2",
    ]);
    let bag = done(&["record", "get", "--type", "item", "--code", "BAG"]);
    assert_eq!(bag["result"]["record"]["fields"]["season"], "SS26", "{bag}");

    // DIC-007: text in a number, a day that is not one
    done(&[
        "field",
        "add",
        "--record-type",
        "item",
        "--name",
        "warranty_months",
        "--data-type",
        "whole",
        "--key",
        "f3",
    ]);
    done(&[
        "field",
        "add",
        "--record-type",
        "item",
        "--name",
        "launch",
        "--data-type",
        "date",
        "--key",
        "f4",
    ]);
    for (flag, value, key) in [
        ("--warranty-months", "many", "i3"),
        ("--launch", "2026-13-40", "i4"),
    ] {
        let (code, reply) = as_owner(&[
            "item",
            "add",
            "--code",
            "BELT",
            "--name",
            "Belt",
            "--variant",
            "sku=BELT-1",
            flag,
            value,
            "--key",
            key,
        ]);
        assert_eq!(code, 4, "{flag} {value}: {reply}");
    }

    // DIC-008: a field only a manager may edit, set by a clerk who may change items: exit 5
    done(&[
        "field",
        "add",
        "--record-type",
        "item",
        "--name",
        "price_note",
        "--data-type",
        "text",
        "--editable-by",
        "manager",
        "--key",
        "f5",
    ]);
    done(&[
        "role", "add", "--code", "clerk", "--name", "Clerk", "--key", "r1",
    ]);
    done(&[
        "permission",
        "set",
        "--role",
        "clerk",
        "--resource",
        "group:master-data",
        "--key",
        "r2",
    ]);
    done(&[
        "actor", "add", "--code", "clerk1", "--kind", "person", "--key", "r3",
    ]);
    done(&[
        "role", "grant", "--actor", "clerk1", "--role", "clerk", "--key", "r4",
    ]);
    // and one who may approve: an owner alone would not be held (RUL-002, below)
    done(&[
        "actor", "add", "--code", "mei", "--kind", "person", "--key", "r5",
    ]);
    done(&[
        "role", "grant", "--actor", "mei", "--role", "manager", "--units", "ROOT", "--key", "r6",
    ]);
    let clerk = db.credential("clerk1").await;
    let (code, reply) = tql(
        &url,
        &clerk,
        &[
            "item",
            "update",
            "--code",
            "BAG",
            "--price-note",
            "cheaper soon",
            "--key",
            "c1",
        ],
    );
    assert_eq!(code, 5, "{reply}");
    let (code, reply) = tql(
        &url,
        &clerk,
        &[
            "item",
            "update",
            "--code",
            "BAG",
            "--warranty-months",
            "12",
            "--key",
            "c2",
        ],
    );
    assert_eq!(
        code, 0,
        "the clerk may change items, just not that field: {reply}"
    );

    // DIC-009: the old name is refused, pointing to the new
    done(&[
        "field",
        "rename",
        "--record-type",
        "item",
        "--name",
        "season",
        "--new-name",
        "collection",
        "--key",
        "f6",
    ]);
    let (code, reply) = as_owner(&[
        "item",
        "add",
        "--code",
        "CAP",
        "--name",
        "Cap",
        "--variant",
        "sku=CAP-1",
        "--season",
        "AW26",
        "--key",
        "i5",
    ]);
    assert_eq!(code, 4, "{reply}");
    // pointing to the new name, not merely listing it among the inputs
    assert!(
        message(&reply).contains("now called --collection"),
        "{reply}"
    );

    // DIC-010: a field on journal lines; one good line and one bad, the bad one named and nothing written
    done(&[
        "field",
        "add",
        "--record-type",
        "line",
        "--name",
        "batch",
        "--data-type",
        "choice",
        "--allowed-values",
        "A,B",
        "--key",
        "f7",
    ]);
    let (code, reply) = as_owner(&[
        "journal",
        "post",
        "--kind",
        "money",
        "--line",
        "account=CASH,currency=SGD,amount_minor=100,batch=A",
        "--line",
        "account=SALES,currency=SGD,amount_minor=-100,batch=Z",
        "--key",
        "j1",
    ]);
    assert_eq!(code, 4, "{reply}");
    // the second line named, as the gate names a line: lines[2]
    assert!(
        message(&reply).contains("lines[2]") || message(&reply).contains("line 2"),
        "{reply}"
    );

    // RUL-002: the limit changes on 1 December
    done(&[
        "rule",
        "set",
        "--code",
        "journal.limit.nov",
        "--applies-to",
        "group:journal",
        "--effect",
        "approval",
        "--condition",
        "amount > 500.00",
        "--currency",
        "SGD",
        "--valid-to",
        "2026-11-30",
        "--key",
        "l1",
    ]);
    done(&[
        "rule",
        "set",
        "--code",
        "journal.limit.dec",
        "--applies-to",
        "group:journal",
        "--effect",
        "approval",
        "--condition",
        "amount > 300.00",
        "--currency",
        "SGD",
        "--valid-from",
        "2026-12-01",
        "--key",
        "l2",
    ]);
    for (day, exit, key) in [("2026-11-30", 0, "j2"), ("2026-12-01", 3, "j3")] {
        let at = format!("{day}T12:00:00+08:00");
        let (code, reply) = as_owner(&[
            "journal",
            "post",
            "--kind",
            "money",
            "--effective-at",
            &at,
            "--line",
            "account=CASH,currency=SGD,amount_minor=40000",
            "--line",
            "account=SALES,currency=SGD,amount_minor=-40000",
            "--key",
            key,
        ]);
        assert_eq!(code, exit, "400.00 on {day}: {reply}");
    }

    // RUL-004, 009, 006: the module refuses over 100 lines; the business warns over 50 (it cannot loosen) and refuses
    // over 110; a journal of 120 lines is refused, both refusing rules named, the module first, each saying what
    // would satisfy it
    install(&db, json!({"code": "journal.lines", "layer": "module", "applies_to": "group:journal", "effect": "refuse",
                        "condition": "lines.count() > 100"})).await;
    done(&[
        "rule",
        "set",
        "--code",
        "journal.many-lines",
        "--applies-to",
        "group:journal",
        "--effect",
        "warn",
        "--condition",
        "lines.count() > 50",
        "--key",
        "l3",
    ]);
    done(&[
        "rule",
        "set",
        "--code",
        "journal.too-many",
        "--applies-to",
        "group:journal",
        "--effect",
        "refuse",
        "--condition",
        "lines.count() > 110",
        "--key",
        "l4",
    ]);
    let mut args: Vec<String> = ["journal", "post", "--kind", "money"]
        .map(String::from)
        .to_vec();
    for _ in 0..60 {
        args.extend([
            "--line".into(),
            "account=CASH,currency=SGD,amount_minor=100".into(),
        ]);
        args.extend([
            "--line".into(),
            "account=SALES,currency=SGD,amount_minor=-100".into(),
        ]);
    }
    args.extend(["--key".into(), "j4".into()]);
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let (code, reply) = as_owner(&words);
    assert_eq!(code, 2, "{reply}");
    let error = &reply["error"];
    assert_eq!(error["rule"]["id"], "journal.lines", "{reply}");
    assert_eq!(error["rule"]["layer"], "module", "{reply}");
    assert!(!message(&reply).is_empty());
    let named: Vec<(&str, &str)> = error["facts"]["rules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["code"].as_str().unwrap_or_default(),
                r["layer"].as_str().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        named,
        [
            ("journal.lines", "module"),
            ("journal.too-many", "business")
        ],
        "{reply}"
    );
    for rule in error["facts"]["rules"].as_array().unwrap() {
        assert!(
            rule["words"].as_str().is_some_and(|w| !w.is_empty()),
            "{rule}"
        );
        assert!(
            rule["satisfy"].as_str().is_some_and(|s| !s.is_empty()),
            "what would satisfy it: {rule}"
        );
    }

    // an expression checked and said in words without saving it
    let (code, reply) = as_owner(&[
        "rule",
        "check",
        "--applies-to",
        "group:journal",
        "--condition",
        "amount > 300.00",
        "--currency",
        "SGD",
    ]);
    assert_eq!(code, 0, "{reply}");
    assert!(
        reply["result"]["words"]
            .as_str()
            .is_some_and(|w| !w.is_empty()),
        "{reply}"
    );
    drop(service);
    db.drop().await;
}
