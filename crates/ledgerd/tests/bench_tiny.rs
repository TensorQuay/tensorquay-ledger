//! The load generator through the real service, on a tiny shop (milestone M6, task 8: OPS-002). Written before the
//! code. The busy shop is measured by `scripts/bench` on a capped machine; here every figure must be named, and
//! nothing refused or failed.

mod support;

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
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

fn bench(service: &Service, step: &[&str]) -> Value {
    let out = Command::new(program("ledger-sim"))
        .args(["bench", "--url", &service.url])
        .args(step)
        .env_clear()
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{step:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stdout)))
}

#[tokio::test]
async fn the_load_generator_measures_a_tiny_shop_with_nothing_refused() {
    let db = TestDb::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Busy Shoes",
            "--time-zone",
            "Asia/Singapore",
        ])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(init.status.success());
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    // before the set-up every sale names accounts that do not exist: each is counted as refused or failed, none as
    // recorded, or the figures would hide what went wrong
    let early = bench(
        &service,
        &[
            "latency",
            "--commands",
            "4",
            "--variants",
            "100",
            "--customers",
            "10",
        ],
    );
    assert_eq!(
        early["refused"].as_u64().unwrap() + early["failed"].as_u64().unwrap(),
        4,
        "{early}"
    );
    let setup = bench(
        &service,
        &["setup", "--variants", "100", "--customers", "10"],
    );
    assert_eq!(setup["failed"], 0, "{setup}");
    let latency = bench(
        &service,
        &[
            "latency",
            "--commands",
            "50",
            "--variants",
            "100",
            "--customers",
            "10",
        ],
    );
    for figure in ["p50_ms", "p95_ms", "p99_ms", "max_ms"] {
        assert!(
            latency[figure].as_f64().is_some_and(|ms| ms > 0.0),
            "{figure}: {latency}"
        );
    }
    assert_eq!(latency["refused"], 0, "{latency}");
    assert_eq!(latency["failed"], 0, "{latency}");
    let throughput = bench(
        &service,
        &[
            "throughput",
            "--clients",
            "4",
            "--seconds",
            "2",
            "--variants",
            "100",
            "--customers",
            "10",
        ],
    );
    assert!(
        throughput["per_second"].as_f64().is_some_and(|n| n > 0.0),
        "{throughput}"
    );
    assert_eq!(throughput["failed"], 0, "{throughput}");
    let reads = bench(&service, &["reads", "--count", "20", "--customers", "10"]);
    assert!(
        reads["as_of_p95_ms"].as_f64().is_some_and(|ms| ms > 0.0),
        "{reads}"
    );
    assert!(
        reads["balance_p95_ms"].as_f64().is_some_and(|ms| ms > 0.0),
        "{reads}"
    );
    assert_eq!(reads["failed"], 0, "{reads}");
}
