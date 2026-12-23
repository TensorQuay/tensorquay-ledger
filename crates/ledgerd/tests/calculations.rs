//! The proof end to end of calculations (milestone M5, task 8: CAL-003 through `tql` and the real service): the office
//! set-up's fields, the table of leave days and the calculation of the entitlement, then `calculation post` crediting
//! P-MEI 15.0 days for 2027, with its derivation in the reply. Written from "Task 8 in detail".

use ledger_kernel::Role;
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

fn tql(service: &Service, credential: &str, arguments: &[&str]) -> (i32, Value) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .arg("--output")
        .arg("json")
        .output()
        .unwrap();
    let reply = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    (out.status.code().unwrap_or(-1), reply)
}

#[tokio::test]
async fn cal_003_the_entitlement_is_credited_through_tql_with_its_derivation() {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Office Tiny",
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

    let steps: Vec<(Vec<&str>, &str)> = vec![
        (
            vec![
                "account",
                "add",
                "--code",
                "LEAVE-ANNUAL",
                "--name",
                "Annual leave",
                "--kind",
                "quantity",
            ],
            "o1",
        ),
        (
            vec![
                "account",
                "add",
                "--code",
                "BND-ENTITLEMENT",
                "--name",
                "Entitlement",
                "--kind",
                "boundary",
            ],
            "o2",
        ),
        (
            vec![
                "item",
                "add",
                "--code",
                "LEAVE",
                "--name",
                "Leave",
                "--kind",
                "day",
                "--unit",
                "day",
                "--variant",
                "sku=LEAVE-DAY",
            ],
            "o3",
        ),
        (
            vec![
                "field",
                "add",
                "--record-type",
                "party",
                "--name",
                "grade",
                "--data-type",
                "choice",
                "--allowed-values",
                "G1,G2,G3",
            ],
            "o4",
        ),
        (
            vec![
                "field",
                "add",
                "--record-type",
                "party",
                "--name",
                "joined",
                "--data-type",
                "date",
                "--time-kind",
                "fact",
            ],
            "o5",
        ),
        (
            vec![
                "party",
                "add",
                "--code",
                "P-MEI",
                "--kind",
                "person",
                "--name",
                "Mei Lin",
                "--roles",
                "employee",
                "--grade",
                "G2",
                "--joined",
                "2025-03-15",
                "--effective-at",
                "2026-01-01T00:00:00+08:00",
            ],
            "o6",
        ),
        (
            vec![
                "ratetable",
                "define",
                "--code",
                "leave_days",
                "--name",
                "Days of annual leave by grade",
                "--keys",
                "grade:text",
                "--values",
                "days:number",
            ],
            "o7",
        ),
        (
            vec![
                "raterow",
                "set",
                "--table",
                "leave_days",
                "--keys",
                "grade:G2",
                "--values",
                "days:14",
                "--valid-from",
                "2026-01-01",
            ],
            "o8",
        ),
        (
            vec![
                "calculation",
                "define",
                "--code",
                "leave_entitlement",
                "--formula",
                "min(lookup(leave_days, record.grade).days + years_between(record.joined, period.start), 18)",
                "--record-type",
                "party",
                "--fields",
                "grade,joined",
                "--tables",
                "leave_days",
                "--period",
                "year",
                "--output-scale",
                "1",
                "--on-input-change",
                "adjust",
                "--valid-from",
                "2026-01-01",
            ],
            "o9",
        ),
    ];
    for (args, key) in steps {
        let mut args = args.clone();
        args.extend(["--key", key]);
        let (code, reply) = tql(&service, &owner, &args);
        assert_eq!(code, 0, "{args:?}: {reply}");
    }

    // a formula that reads a field it does not declare: exit 4 (CAL-010)
    let (code, reply) = tql(
        &service,
        &owner,
        &[
            "calculation",
            "define",
            "--code",
            "leave_x",
            "--formula",
            "lookup(leave_days, record.grade).days",
            "--record-type",
            "party",
            "--fields",
            "joined",
            "--tables",
            "leave_days",
            "--period",
            "year",
            "--output-scale",
            "1",
            "--on-input-change",
            "adjust",
            "--valid-from",
            "2026-01-01",
            "--key",
            "o10",
        ],
    );
    assert_eq!(code, 4, "{reply}");

    // an overlapping row: exit 2 (CAL-009)
    let (code, reply) = tql(
        &service,
        &owner,
        &[
            "raterow",
            "set",
            "--table",
            "leave_days",
            "--keys",
            "grade:G2",
            "--values",
            "days:15",
            "--valid-from",
            "2026-01-01",
            "--key",
            "o11",
        ],
    );
    assert_eq!(code, 2, "{reply}");

    // CAL-003: the 2027 entitlement credited, and where it came from
    let (code, reply) = tql(
        &service,
        &owner,
        &[
            "calculation",
            "post",
            "--calculation",
            "leave_entitlement",
            "--for",
            "P-MEI",
            "--as-of",
            // later than today: the practice office's own year
            "2027-01-01",
            "--to",
            "LEAVE-ANNUAL",
            "--from",
            "BND-ENTITLEMENT",
            "--sku",
            "LEAVE-DAY",
            "--key",
            "p1",
        ],
    );
    assert_eq!(code, 0, "{reply}");
    let result = &reply["result"];
    assert_eq!(result["value"], "15.0", "{reply}");
    assert_eq!(result["derivation"]["calculation"], "leave_entitlement");
    assert_eq!(result["derivation"]["version"], 1);
    assert_eq!(result["derivation"]["party"], "P-MEI");
    assert_eq!(result["derivation"]["party_version"], 1);
    assert_eq!(
        result["derivation"]["rows"],
        json!([{"table": "leave_days", "keys": ["G2"], "valid_from": "2026-01-01"}]),
        "{reply}"
    );

    // the balance: 15.0 days of annual leave under P-MEI
    let (code, reply) = tql(
        &service,
        &owner,
        &[
            "balance",
            "list",
            "--account",
            "LEAVE-ANNUAL",
            "--party",
            "P-MEI",
        ],
    );
    assert_eq!(code, 0, "{reply}");
    assert!(reply.to_string().contains("15.0"), "{reply}");
    println!("calculation post -> {result}");
    drop(service);
    db.drop().await;
}
