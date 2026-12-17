# Verification report: M6, task 4: operations at start and at rest

| | |
|---|---|
| Milestone | M6 Foundation exit |
| Task | T4 of `docs/design/m6-foundation-exit.md` ("Task 4 in detail"; section 10.1; decision 0010) |
| Cases | OPS-003, OPS-004, OPS-005, OPS-007 |
| Date | 5 December 2026 |
| Verdict | **Verified.** The service, and a job run by hand, start only on the schema version they carry: newer or older stops them with words that say what to do. `ledgerd migrate` moves an older database forward once and refuses a newer one in words. Health answers without a credential. `tql status` shows the last checkpoint of the chain and the last run of each job. A wrong database address stops the service within 15 s, naming the address and never the password. Both worlds run in full leave no personal value and no credential in the service's log. Found and fixed: the registry's version had not changed with task 2's two new commands |

## What was built

- **`ledger-kernel`:**
  - `schema_fits(applied)`: only the version the program carries is served, with the words for newer and older;
  - `migrate` refuses a database newer than it knows, naming both versions.
- **`ledgerd`:** `serve` and `job run` check the schema after signing in and before anything else (`schema_check`).
- **The gate, `status.get`:**
  - `last_verification` is the latest `audit.checkpoint` in the chain (when, ok, how many events), so it survives a
    restart. Before any checkpoint, it is the last `audit.verify` this gate answered, as before.
  - `jobs`: the last run of each kind.
- **The registry's version is now `m6.4`.** A new test, `registry_version.rs`, pairs the version with a digest of every
  command and read.
- **The test service can keep its log** (`Service::start_logged`).

## What it must do

| Case | Test | Result |
|---|---|---|
| OPS-003: a newer schema (version 9999 recorded): `serve` and `job run` exit 1, naming 9999 and 32 | `ops_003_a_newer_schema_stops_the_service` | Passed |
| OPS-003: a database migrated to 30 only: `serve` exits 1, saying to run `ledgerd migrate`. After `migrate`, it serves; a second `migrate` applies nothing | `ops_003_an_older_schema_stops_the_service_until_it_is_migrated` | Passed |
| OPS-003: `ledgerd migrate` on a newer schema exits 1, saying "newer" and naming both versions | `ops_003_migrate_refuses_a_newer_schema_in_words` | Passed |
| OPS-005: health without a credential is up, service and database. After `job run verify` and `reconcile`, `tql status` shows the checkpoint (ok, its time, its count) and every kind's last run, done | `ops_005_health_and_status_say_how_the_service_stands` | Passed |
| OPS-007: a closed port and an unknown host: exit 1 within 15 s, the address named, no password | `ops_007_a_wrong_address_stops_with_a_clear_error` | Passed |
| OPS-004: the shop's 28 days and the office's 28 days through `tql`, with the service's log kept. Every name, phone, e-mail and personal custom value in the record, and the owner's credentials, are searched for: none found | `ops_004_the_logs_of_both_worlds_hold_no_personal_data_or_credential` | Passed |
| The registry's version changes with its commands | `the_registry_s_version_changes_with_its_commands` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p tql -p ledger-sim -p ledgerd
scripts/capped cargo test -p ledgerd --test operations
scripts/capped cargo test -p ledger-gate --test registry_version
CARGO_INCREMENTAL=0 timeout 3500 verification/M6/T4-operations-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T4-operations.red.log` | Before the code: four of six fail. Newer and older schemas are served; `migrate` answers with sqlx's words; status has neither the checkpoint nor the jobs. OPS-004 and OPS-007 already passed: what M1 to M5 built holds |
| `evidence/T4-registry-version.red.log` | The guard with the version as it was (`m5.9`) against the registry as it is: it fails |
| `evidence/T4-operations.green.log` | After: the six operations tests and the guard |
| `evidence/T4-operations-mutations.red.log` | Five breaks, five caught |

## The tests were tested

Five breaks in `T4-operations-mutations.sh`, each caught:
- a newer schema is served;
- an older schema is served;
- `migrate` goes on over a newer schema;
- status does not read the checkpoint;
- status shows no jobs.

## What self-verification found

- **The registry's version did not change in task 2,** although that task added `reconcile.report` and `audit.checkpoint`.
  The constant's own comment says it changes whenever a command or an input does, and no test held it. It is now `m6.4`,
  and a test pairs the version with a digest of the registry: a change to any command or input fails it until both
  are written anew.
- **OPS-004 and OPS-007 already held:**
  - the service logs codes, ids, command names and errors without personal values;
  - its connection gives up after ten seconds with the address and the reason, without the password.

  This task adds the tests that hold them.
- **The status test first expected events in the checkpoint.** A business made by SQL has none before the job's own
  event, so the count is 0. It checks that the count is a number.

## Not covered

- **`job run` and `serve` share one check,** so a break that removed it from one of them only would go unnoticed by the
  breaks above; each has its own test.
- **The last backup in `status` stays null** until task 5.
