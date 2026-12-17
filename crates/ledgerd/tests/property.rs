//! Case KER-017 (milestone M2, task 9): thousands of random commands, valid and invalid, through `tql` and the real
//! service; after each, the outcome and the whole record (posted and reserved) equal the simulator's answer key. And
//! after them all: the chain verifies, the numbers of events and documents have no gap, and every balance is the sum of
//! its lines (KER-029).
//!
//! The commands come from `ledger-sim property`, run as a program, as W1-001 runs `ledger-sim replay`.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use std::path::PathBuf;
use std::process::Command;

mod support;
use support::Service;

fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{} is not built: run the whole check (or cargo build -p tql -p ledger-sim) first",
        path.display()
    );
    path
}

#[tokio::test]
async fn ker_017_two_thousand_random_commands_agree_with_the_answer_key_after_each() {
    let db = TestDb::fresh().await;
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
    assert_eq!(init.status.code(), Some(0));
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;

    let run = Command::new(program("ledger-sim"))
        .args(["property", "--program"])
        .arg(program("tql"))
        .args(["--seed", "7", "--commands", "2000"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&run.stdout);
    println!("{report}");
    assert_eq!(run.status.code(), Some(0), "{report}");
    assert!(
        report.contains("2000 commands run") && report.contains("property: PASSED"),
        "{report}"
    );

    // after them all: the chain verifies
    let verify = Command::new(program("tql"))
        .args(["audit", "verify"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap();
    let verified = String::from_utf8_lossy(&verify.stdout);
    assert!(verified.contains("\"ok\":true"), "{verified}");

    // numbers without a gap: events and documents
    let gaps: i64 = sqlx::query_scalar(
        "select (select count(*) from kernel.event) - (select max(seq) from kernel.event) \
              + (select count(*) from kernel.document) - (select max(substr(number, 3)::bigint) from kernel.document)",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        gaps, 0,
        "the events and the documents are numbered without a gap"
    );

    // KER-029: every balance is the sum of its posted lines, and what it reserves the sum of its open holds' lines
    let off: i64 = sqlx::query_scalar(
        "with posted as (
           select l.account_id, l.variant_id, l.currency, l.party_id, sum(l.quantity) q, sum(l.amount_minor) m
             from kernel.entry_line l join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
            where e.phase = 'posted' group by 1, 2, 3, 4),
         open as (
           select l.account_id, l.variant_id, l.currency, l.party_id,
                  sum(case when l.quantity < 0 then -l.quantity end) q, sum(case when l.amount_minor < 0 then -l.amount_minor end) m
             from kernel.entry_line l join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id
            where e.phase = 'pending'
              and not exists (select 1 from kernel.entry r where r.business_id = e.business_id and r.resolves_entry_id = e.id)
            group by 1, 2, 3, 4)
         select count(*) from kernel.balance b
           left join posted p on p.account_id = b.account_id and p.variant_id is not distinct from b.variant_id
            and p.currency is not distinct from b.currency and p.party_id is not distinct from b.party_id
           left join open o on o.account_id = b.account_id and o.variant_id is not distinct from b.variant_id
            and o.currency is not distinct from b.currency and o.party_id is not distinct from b.party_id
          where coalesce(p.q, 0) <> b.quantity_posted or coalesce(p.m, 0) <> b.amount_posted_minor
             or coalesce(o.q, 0) <> b.quantity_pending_out or coalesce(o.m, 0) <> b.amount_pending_out_minor",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        off, 0,
        "every balance is the sum of its lines, posted and reserved"
    );
}
