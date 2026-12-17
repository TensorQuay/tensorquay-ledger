# Verification report: M1, task 3: schema, roles and migrations

| | |
|---|---|
| Milestone | M1 Walking skeleton |
| Task | T3 of `docs/design/m1-walking-skeleton.md` |
| Date | 27 November 2026 (begun 24 November; paused 24-27 November by the owner) |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

- `migrations/0001_foundation.sql`: refuses to run unless the current role is `ledger_owner` and `ledger_app` exists;
  takes execute on functions away from everyone by default; the schemas `foundation` and `kernel`, which the service
  role may use and read but not write; `foundation.current_business()`, which reads the business of the session and
  fails with `LG001` when none is set; the tables `foundation.business` and `foundation.actor`.
- `migrations/0002_kernel.sql`: `kernel.event` (hash chain: the first event alone has no previous hash), `account`
  (codes unique per business whatever their case), `item`, `item_variant`, `entry`, `entry_line` (a quantity or an
  amount, never zero), `balance` (one row per account, variant and currency, empty parts counted as equal). Every key
  begins with the business.
- `ledger-kernel`: settings from the environment (the password never shown), connections per role, `migrate()` that
  refuses any role but the owner, and a test helper that gives each test a database of its own.
- `ledgerd migrate`: exit 0 when done, 1 when it fails, 64 on unknown words, 78 on a missing or wrong setting.

## What it must do

| Case or part | Test | Result |
|---|---|---|
| Migrations apply once and are idempotent | `migrations_apply_to_an_empty_database_and_again_without_change` | Passed |
| Only the owner migrates | `migrations_are_applied_by_the_owner_and_by_no_one_else` | Passed |
| BYP-001: the service role makes nothing and becomes no one | `byp_001_the_service_role_can_make_nothing_and_become_no_one` | Passed |
| KER-004: a direct write as the service role is refused | `ker_004_a_direct_write_as_the_service_role_is_refused_by_the_database` | Passed |
| Functions are closed to everyone | `no_function_of_ours_is_open_to_everyone` | Passed |
| The business of a session must be set | `the_business_of_a_session_must_be_set` | Passed |
| Rows that make no sense are refused | `the_tables_refuse_rows_that_make_no_sense` | Passed |
| Every key begins with the business | `every_table_carries_its_business_and_every_key_begins_with_it` | Passed |
| Test isolation | `each_test_has_a_database_of_its_own` | Passed |
| Settings | `the_name_of_the_database_has_a_default_and_nothing_else_has`, `a_password_is_never_shown`, `a_port_that_is_not_a_port_is_refused_by_name`, `each_role_reads_its_own_name_and_the_shared_address` | Passed |
| `ledgerd migrate` | `ledgerd_refuses_what_it_does_not_know`, `ledgerd_migrate_brings_an_empty_database_up_to_date_and_says_what_it_did`, `ledgerd_migrate_fails_plainly_and_keeps_its_secrets` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-kernel -p ledgerd
verification/M1/T3-schema-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T3-schema.red.log` (24 Nov, 03:34 UTC) | The tests before the code: they do not pass |
| `evidence/T3-schema.green.log` (27 Nov, 07:35 UTC) | 16 tests pass: schema 9, settings 4, `ledgerd` 3 |
| `evidence/T3-check.green.log` | The whole check: 113 Rust tests of the four crates, the crate graph (4 crates, 1 edge, all allowed), 43 guardrail tests, 32 tool tests, the secret scan, the evidence audit. A first run of the check failed on formatting only (`cargo fmt`); it was fixed and the check run again |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T3-schema-mutation.red.log` (27 Nov, 07:35 UTC) | Nine breaks, nine caught: the hash-chain check removed; account codes compared with case; a zero quantity allowed; a balance kept twice when part of its key is empty; a function's search path not fixed; the service role allowed to write the kernel tables; every function open to everyone; migrations allowed as any role; the password shown when the settings are printed |

## What self-verification found

- **PostgreSQL does not refuse what it cannot do.** BYP-001 first expected an error when the service role grants
  itself a right on a table it does not own. PostgreSQL only warns ("no privileges were granted") and grants nothing.
  The test now proves the effect: after the attempt the service role still has no insert right. The same for default
  privileges: a role may set them for tables it would create, and the service role can create none; the test proves
  the owner's defaults are untouched.
- **A rule that was true and a test that said otherwise.** The test allows the service role one temporary table, then
  checked that it owns nothing. It now checks that it owns nothing that outlives its session.
- **Earlier (24 Nov):** migrating as the service role failed with a confusing "permission denied for schema public";
  `migrate()` now checks the role first and says so plainly. Temporary tables cannot be denied reliably (database
  privileges are not copied from a template database), so every function's search path names the temporary schema
  last instead, and a test checks that.

## Not covered

- The kernel functions that write (`append_event`, `add_record`, `post_entry`): task 4.
- Row-level security per business: one business per database in v1; the business column and keys keep the seam.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T3-schema.red.png`, `evidence/T3-schema.green.png` | The tests before the code, then passing |
| `evidence/T3-check.green.png` | The whole check, all passed |
| `evidence/T3-schema-mutation.red.png` | The nine breaks, each caught by name |
